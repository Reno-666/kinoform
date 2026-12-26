use kinoform::mcp;
use kinoform::media;
use kinoform::model::*;
use kinoform::server::state::AppState;
use serde_json::json;
use std::path::PathBuf;
use tokio::process::Command;
use uuid::Uuid;

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kinoform_test_{tag}_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn timeline_operations_keyframes_and_undo_redo() {
    let mut sess = ProjectSession::default();
    let asset = MediaAsset {
        id: "m1".into(),
        name: "clip.mp4".into(),
        path: "/tmp/fake.mp4".into(),
        kind: MediaKind::Video,
        duration: 10.0,
        width: 1920,
        height: 1080,
        fps: 30.0,
        has_audio: true,
        audio_channels: 2,
        sample_rate: 48000,
        size_bytes: 1024,
        codec: "h264".into(),
        waveform: vec![0.2, 0.8, 0.5],
        thumbnail_url: None,
    };
    sess.project.media.push(asset.clone());
    let clip = sess
        .add_clip_to_track(None, Clip::from_media(&asset, 0.0))
        .unwrap();
    assert!((sess.project.duration() - 10.0).abs() < 1e-4);

    // Split at 4.0s
    let (left, right) = sess.split_clip(&clip.id, 4.0).unwrap();
    assert!((left.duration - 4.0).abs() < 1e-4);
    assert!((right.start - 4.0).abs() < 1e-4);
    assert!((right.duration - 6.0).abs() < 1e-4);

    // Keyframes interpolation
    sess.add_keyframe(&left.id, 0.0, KeyframeProp::Opacity, 0.0, Easing::Linear)
        .unwrap();
    sess.add_keyframe(&left.id, 4.0, KeyframeProp::Opacity, 1.0, Easing::Linear)
        .unwrap();
    let (_, updated_left) = sess.project.find_clip(&left.id).unwrap();
    let mid = eval_keyframe(updated_left, KeyframeProp::Opacity, 2.0, 1.0);
    assert!((mid - 0.5).abs() < 1e-4);

    // Detach audio
    let detached = sess.detach_audio(&left.id).unwrap();
    assert_eq!(detached.kind, ClipKind::Audio);
    assert!(sess.project.find_clip(&left.id).unwrap().1.audio.muted);

    // Ripple delete left clip -> right shifts to 0.0
    sess.delete_clip(&left.id, true).unwrap();
    let (_, shifted_right) = sess.project.find_clip(&right.id).unwrap();
    assert!(shifted_right.start.abs() < 1e-4);

    // Undo restores left clip
    assert!(sess.undo());
    assert!(sess.project.find_clip(&left.id).is_some());
    assert!(sess.redo());
    assert!(sess.project.find_clip(&left.id).is_none());
}

#[test]
fn srt_subtitle_import_export_roundtrip() {
    let srt = "\
1
00:00:00,500 --> 00:00:02,250
Opening shot of Hanoi

2
00:00:03,000 --> 00:00:05,500
Cut cleanly with Kinoform
";
    let mut sess = ProjectSession::default();
    let clips = sess.import_srt(srt, None).unwrap();
    assert_eq!(clips.len(), 2);
    assert!((clips[0].start - 0.5).abs() < 1e-3);
    assert!((clips[0].duration - 1.75).abs() < 1e-3);

    let exported = export_srt(&sess.project);
    assert!(exported.contains("Opening shot of Hanoi"));
    assert!(exported.contains("00:00:03,000 --> 00:00:05,500"));
}

#[tokio::test]
async fn ffmpeg_probe_silence_beat_and_real_mcp_export() {
    let dir = temp_test_dir("e2e");
    let sample_mp4 = dir.join("sample.mp4");
    let out_mp4 = dir.join("rendered.mp4");

    // Generate a real 3s synthetic video with alternating beep/silence audio via FFmpeg
    let gen_status = Command::new("ffmpeg")
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=30:duration=3",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=3,volume='if(between(t,0.9,1.8),0,0.8)':eval=frame",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ])
        .arg(&sample_mp4)
        .status()
        .await
        .expect("ffmpeg must be installed");
    assert!(gen_status.success(), "Failed to synthesize sample test video");

    let state = AppState::new(Project::default(), dir.join("cache"));

    // 1. MCP Initialize & Tools List
    let init_resp = mcp::handle_rpc(
        &state,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
    )
    .await
    .unwrap();
    assert_eq!(init_resp["result"]["serverInfo"]["name"], "kinoform");

    let tools_resp = mcp::handle_rpc(
        &state,
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
    )
    .await
    .unwrap();
    let tools = tools_resp["result"]["tools"].as_array().unwrap();
    assert!(tools.len() >= 30, "Expected 30+ MCP tools, got {}", tools.len());

    // 2. Import media via MCP
    let imp = mcp::handle_rpc(
        &state,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "import_media",
                "arguments": {
                    "path": sample_mp4.to_string_lossy(),
                    "add_to_timeline": true,
                    "start": 0.0
                }
            }
        }),
    )
    .await
    .unwrap();
    assert!(imp["result"]["isError"].is_null(), "import_media failed: {imp}");

    let (media_id, clip_id) = {
        let s = state.session.read().await;
        assert_eq!(s.project.media.len(), 1);
        assert!(!s.project.media[0].waveform.is_empty());
        let cid = s.project.tracks.iter().flat_map(|t| t.clips.iter()).next().unwrap().id.clone();
        (s.project.media[0].id.clone(), cid)
    };

    // 3. Detect silence via FFmpeg silencedetect
    let silences = media::detect_silences(&sample_mp4, -30.0, 0.4).await.unwrap();
    assert!(!silences.is_empty(), "Expected silence segment around 0.9s..1.8s");

    // 4. Visual frame extraction for AI vision via MCP
    let frame_resp = mcp::handle_rpc(
        &state,
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "extract_frame_preview",
                "arguments": { "media_id": media_id, "time": 0.5, "width": 320 }
            }
        }),
    )
    .await
    .unwrap();
    assert_eq!(frame_resp["result"]["content"][0]["type"], "image");
    assert_eq!(frame_resp["result"]["content"][0]["mimeType"], "image/png");

    // 5. Color grade + Text title + Sticker + Export real MP4 via MCP
    let _ = mcp::handle_rpc(
        &state,
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "set_clip_color",
                "arguments": { "clip_id": clip_id, "lut_preset": "kodak_2383" }
            }
        }),
    )
    .await
    .unwrap();

    let _ = mcp::handle_rpc(
        &state,
        json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": {
                "name": "add_text_clip",
                "arguments": { "content": "Kinoform Verified", "start": 0.2, "duration": 2.0 }
            }
        }),
    )
    .await
    .unwrap();

    let exp = mcp::handle_rpc(
        &state,
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": {
                "name": "export_video",
                "arguments": {
                    "output_path": out_mp4.to_string_lossy(),
                    "width": 640,
                    "height": 360,
                    "fps": 30
                }
            }
        }),
    )
    .await
    .unwrap();
    assert!(exp["result"]["isError"].is_null(), "export_video failed: {exp}");
    assert!(out_mp4.exists(), "Rendered MP4 must exist");

    // Probe rendered MP4 to verify valid video+audio output
    let probed = media::probe_media(&out_mp4, &dir.join("cache")).await.unwrap();
    assert_eq!(probed.kind, MediaKind::Video);
    assert_eq!(probed.width, 640);
    assert_eq!(probed.height, 360);
    assert!(probed.has_audio);
    assert!(probed.duration >= 2.5);

    std::fs::remove_dir_all(&dir).ok();
}
