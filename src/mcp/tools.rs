use crate::media::{self, ExportProgress};
use crate::model::*;
use crate::server::state::{AppState, ServerEvent};
use anyhow::{Result, bail};
use base64::Engine;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use uuid::Uuid;

pub fn tool_definitions() -> Value {
    json!([
        {
            "name": "get_project_state",
            "description": "Return the full current Kinoform project state including canvas resolution, FPS, media bin assets, all tracks, clips, keyframes, markers, and timeline duration.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "create_project",
            "description": "Create a new blank video editing project. Supports aspect presets (16:9, 9:16, 1:1, 4:5, 2.39:1) or custom width/height.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Project title" },
                    "width": { "type": "integer", "default": 1920 },
                    "height": { "type": "integer", "default": 1080 },
                    "fps": { "type": "number", "default": 30 },
                    "aspect_preset": { "type": "string", "enum": ["16:9", "9:16", "1:1", "4:5", "2.39:1"] }
                }
            }
        },
        {
            "name": "open_project",
            "description": "Load a .kform project file from disk.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }
        },
        {
            "name": "save_project",
            "description": "Save the current project as a .kform JSON file on disk.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string", "description": "Destination .kform file path" } },
                "required": ["path"]
            }
        },
        {
            "name": "set_canvas",
            "description": "Change project resolution, FPS, or canvas background hex color.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "width": { "type": "integer" },
                    "height": { "type": "integer" },
                    "fps": { "type": "number" },
                    "background": { "type": "string", "description": "Hex color e.g. #0b0a09" }
                }
            }
        },
        {
            "name": "import_media",
            "description": "Import a local video, audio, or image file into the Media Bin. Runs ffprobe for metadata, generates a thumbnail, and extracts audio waveform peaks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Absolute path to media file" },
                    "add_to_timeline": { "type": "boolean", "default": false, "description": "Also place the clip onto the matching track immediately" },
                    "start": { "type": "number", "description": "Optional start time in seconds when add_to_timeline is true" }
                },
                "required": ["path"]
            }
        },
        {
            "name": "list_media",
            "description": "List all imported media assets with their IDs, paths, durations, resolutions, and codecs.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "add_track",
            "description": "Add a new timeline track (video, overlay, text, effect, or audio).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "kind": { "type": "string", "enum": ["video", "overlay", "text", "effect", "audio"] }
                },
                "required": ["name", "kind"]
            }
        },
        {
            "name": "remove_track",
            "description": "Remove a timeline track by ID.",
            "inputSchema": {
                "type": "object",
                "properties": { "track_id": { "type": "string" } },
                "required": ["track_id"]
            }
        },
        {
            "name": "add_clip",
            "description": "Place a media asset from the Media Bin onto a timeline track.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "media_id": { "type": "string" },
                    "track_id": { "type": "string", "description": "Optional track ID; defaults to the matching track kind" },
                    "start": { "type": "number", "default": 0 },
                    "source_in": { "type": "number", "default": 0 },
                    "duration": { "type": "number", "description": "Optional duration override in seconds" }
                },
                "required": ["media_id"]
            }
        },
        {
            "name": "split_clip",
            "description": "Split an existing clip into two clips at the given timeline timestamp (seconds).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "clip_id": { "type": "string" },
                    "at_time": { "type": "number", "description": "Timeline timestamp in seconds inside the clip" }
                },
                "required": ["clip_id", "at_time"]
            }
        },
        {
            "name": "trim_clip",
            "description": "Trim a clip's timeline start, duration, or source in-point.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "clip_id": { "type": "string" },
                    "start": { "type": "number" },
                    "duration": { "type": "number" },
                    "source_in": { "type": "number" }
                },
                "required": ["clip_id"]
            }
        },
        {
            "name": "move_clip",
            "description": "Move a clip to a new timeline start time and/or another track.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "clip_id": { "type": "string" },
                    "start": { "type": "number" },
                    "track_id": { "type": "string" }
                },
                "required": ["clip_id", "start"]
            }
        },
        {
            "name": "delete_clip",
            "description": "Delete a clip from the timeline. Set ripple=true to close the resulting gap.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "clip_id": { "type": "string" },
                    "ripple": { "type": "boolean", "default": false }
                },
                "required": ["clip_id"]
            }
        },
        {
            "name": "detach_audio",
            "description": "Detach the audio track from a video clip onto an independent audio track and mute the video clip's embedded audio.",
            "inputSchema": {
                "type": "object",
                "properties": { "clip_id": { "type": "string" } },
                "required": ["clip_id"]
            }
        },
        {
            "name": "set_clip_transform",
            "description": "Update clip spatial transform (normalized x/y offsets -1..1, scale, rotation degrees, opacity 0..1, flips, crop 0..0.45, blend_mode, mask).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "clip_id": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "scale_x": { "type": "number" },
                    "scale_y": { "type": "number" },
                    "rotation": { "type": "number" },
                    "opacity": { "type": "number" },
                    "flip_h": { "type": "boolean" },
                    "flip_v": { "type": "boolean" },
                    "crop_top": { "type": "number" },
                    "crop_bottom": { "type": "number" },
                    "crop_left": { "type": "number" },
                    "crop_right": { "type": "number" },
                    "blend_mode": { "type": "string", "enum": ["normal", "screen", "multiply", "overlay", "soft_light", "lighten", "darken"] },
                    "mask_kind": { "type": "string", "enum": ["none", "rectangle", "circle", "linear", "vignette"] }
                },
                "required": ["clip_id"]
            }
        },
        {
            "name": "set_clip_speed",
            "description": "Set clip playback speed (0.1..16.0), reverse flag, or speed curve preset.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "clip_id": { "type": "string" },
                    "speed": { "type": "number" },
                    "reversed": { "type": "boolean" },
                    "curve": { "type": "string", "enum": ["uniform", "montage", "hero", "bullet", "jump_cut", "flash_in", "flash_out"] }
                },
                "required": ["clip_id"]
            }
        },
        {
            "name": "set_clip_color",
            "description": "Apply a cinematic color LUT preset, external .cube 3D LUT file, or fine-grained color grading adjustments.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "clip_id": { "type": "string" },
                    "lut_preset": { "type": "string", "enum": ["none", "kodak_2383", "fuji_eterna", "nocturne_teal_orange", "bleach_bypass", "warm_16mm", "monochrome_trix", "pastel_kyoto", "cyber_dusk"] },
                    "lut_path": { "type": "string", "description": "Optional path to a .cube 3D LUT file" },
                    "exposure": { "type": "number" },
                    "brightness": { "type": "number" },
                    "contrast": { "type": "number" },
                    "saturation": { "type": "number" },
                    "vibrance": { "type": "number" },
                    "temperature": { "type": "number" },
                    "tint": { "type": "number" },
                    "highlights": { "type": "number" },
                    "shadows": { "type": "number" },
                    "gamma": { "type": "number" },
                    "sharpen": { "type": "number" },
                    "vignette": { "type": "number" },
                    "grain": { "type": "number" }
                },
                "required": ["clip_id"]
            }
        },
        {
            "name": "set_clip_chroma_key",
            "description": "Enable or configure green-screen / chroma key background removal on a clip.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "clip_id": { "type": "string" },
                    "enabled": { "type": "boolean" },
                    "color": { "type": "string", "description": "Key hex color e.g. #00b140" },
                    "similarity": { "type": "number" },
                    "smoothness": { "type": "number" },
                    "spill": { "type": "number" }
                },
                "required": ["clip_id"]
            }
        },
        {
            "name": "add_effect",
            "description": "Attach a visual effect to a clip (blur, motion_blur, chromatic_aberration, glitch, vhs, film_gate, halation, zoom_pulse, camera_shake, pixelate, mirror, glow).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "clip_id": { "type": "string" },
                    "kind": { "type": "string", "enum": ["blur", "motion_blur", "chromatic_aberration", "glitch", "vhs", "film_gate", "halation", "zoom_pulse", "camera_shake", "pixelate", "mirror", "glow"] },
                    "intensity": { "type": "number", "default": 0.5 }
                },
                "required": ["clip_id", "kind"]
            }
        },
        {
            "name": "set_transition",
            "description": "Set an in or out transition on a clip.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "clip_id": { "type": "string" },
                    "edge": { "type": "string", "enum": ["in", "out"] },
                    "kind": { "type": "string", "enum": ["fade", "dissolve", "dip_black", "dip_white", "wipe_left", "wipe_right", "wipe_up", "wipe_down", "slide_left", "slide_right", "zoom_in", "circle_open", "glitch_cut", "none"] },
                    "duration": { "type": "number", "default": 0.5 }
                },
                "required": ["clip_id", "edge", "kind"]
            }
        },
        {
            "name": "add_keyframe",
            "description": "Add an animation keyframe at local clip time (seconds) for x, y, scale_x, scale_y, rotation, opacity, volume, or blur.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "clip_id": { "type": "string" },
                    "time": { "type": "number", "description": "Time in seconds relative to clip start" },
                    "property": { "type": "string", "enum": ["x", "y", "scale_x", "scale_y", "rotation", "opacity", "volume", "blur"] },
                    "value": { "type": "number" },
                    "easing": { "type": "string", "enum": ["linear", "ease_in", "ease_out", "ease_in_out", "cinematic"], "default": "cinematic" }
                },
                "required": ["clip_id", "time", "property", "value"]
            }
        },
        {
            "name": "add_text_clip",
            "description": "Add a styled title, lower-third, or animated caption clip to the text track.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "content": { "type": "string" },
                    "start": { "type": "number", "default": 0 },
                    "duration": { "type": "number", "default": 3.0 },
                    "track_id": { "type": "string" },
                    "font_family": { "type": "string", "default": "Liberation Serif" },
                    "font_size": { "type": "number", "default": 64 },
                    "color": { "type": "string", "default": "#f2ece3" },
                    "bg_color": { "type": "string", "default": "" },
                    "y": { "type": "number", "default": 0, "description": "Normalized vertical offset (-0.5 top to 0.5 bottom; 0.36 for subtitles)" },
                    "x": { "type": "number", "default": 0 },
                    "animation_in": { "type": "string", "enum": ["none", "fade", "slide_up", "slide_down", "pop_spring", "typewriter", "blur_reveal", "tracking_expand"], "default": "fade" },
                    "animation_out": { "type": "string", "enum": ["none", "fade", "slide_up", "slide_down", "pop_spring", "typewriter", "blur_reveal", "tracking_expand"], "default": "fade" }
                },
                "required": ["content"]
            }
        },
        {
            "name": "add_sticker_clip",
            "description": "Add a vector motion-graphic overlay/sticker (35mm frame, REC badge, lower-third bar, progress bar, callout, arrow, circle focus, film date stamp).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "enum": ["arrow", "callout", "frame35mm", "rec_badge", "progress_bar", "lower_third_bar", "circle_focus", "film_date_stamp"] },
                    "start": { "type": "number", "default": 0 },
                    "duration": { "type": "number", "default": 4.0 },
                    "label": { "type": "string", "default": "" },
                    "primary_color": { "type": "string", "default": "#e08a3c" }
                },
                "required": ["kind"]
            }
        },
        {
            "name": "import_subtitles_srt",
            "description": "Batch-import SRT subtitle cues (raw SRT text or path to a .srt file) onto a text track.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "srt_text": { "type": "string", "description": "Raw SRT subtitle content" },
                    "srt_path": { "type": "string", "description": "Alternative path to a .srt file on disk" },
                    "track_id": { "type": "string" }
                }
            }
        },
        {
            "name": "set_audio_settings",
            "description": "Adjust clip audio mixing: volume, mute, pan, fades, 3-band EQ, denoise, -14 LUFS normalization, and voice FX.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "clip_id": { "type": "string" },
                    "volume": { "type": "number" },
                    "muted": { "type": "boolean" },
                    "pan": { "type": "number" },
                    "fade_in": { "type": "number" },
                    "fade_out": { "type": "number" },
                    "eq_low": { "type": "number" },
                    "eq_mid": { "type": "number" },
                    "eq_high": { "type": "number" },
                    "denoise": { "type": "number" },
                    "normalize_lufs": { "type": "boolean" },
                    "voice_fx": { "type": "string", "enum": ["none", "studio_warm", "radio", "echo", "deep", "high"] }
                },
                "required": ["clip_id"]
            }
        },
        {
            "name": "detect_silences",
            "description": "Analyze a media asset or clip for silent pauses using FFmpeg silencedetect.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "media_id": { "type": "string" },
                    "noise_db": { "type": "number", "default": -35 },
                    "min_duration": { "type": "number", "default": 0.45 }
                },
                "required": ["media_id"]
            }
        },
        {
            "name": "auto_cut_silences",
            "description": "Automatically detect and cut out silent pauses from a timeline clip (great for vlog / talking-head jump cuts).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "clip_id": { "type": "string" },
                    "noise_db": { "type": "number", "default": -35 },
                    "min_duration": { "type": "number", "default": 0.45 },
                    "padding": { "type": "number", "default": 0.08, "description": "Keep small breathing margin around speech" },
                    "ripple": { "type": "boolean", "default": true }
                },
                "required": ["clip_id"]
            }
        },
        {
            "name": "detect_beats",
            "description": "Analyze an audio/video asset for musical beats and optionally place beat markers on the timeline for beat-synced editing.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "media_id": { "type": "string" },
                    "sensitivity": { "type": "number", "default": 0.6 },
                    "add_markers": { "type": "boolean", "default": true },
                    "offset": { "type": "number", "default": 0.0 }
                },
                "required": ["media_id"]
            }
        },
        {
            "name": "add_marker",
            "description": "Place a timeline marker at a specific timestamp.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "time": { "type": "number" },
                    "label": { "type": "string" },
                    "color": { "type": "string", "default": "#e08a3c" },
                    "kind": { "type": "string", "enum": ["manual", "beat", "chapter", "ai_note"], "default": "ai_note" }
                },
                "required": ["time", "label"]
            }
        },
        {
            "name": "extract_frame_preview",
            "description": "Extract a PNG preview frame from a media asset at a given timestamp so the AI model can visually inspect framing, exposure, or subjects.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "media_id": { "type": "string" },
                    "time": { "type": "number", "default": 0.0 },
                    "width": { "type": "integer", "default": 640 }
                },
                "required": ["media_id"]
            }
        },
        {
            "name": "undo",
            "description": "Undo the last timeline operation.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "redo",
            "description": "Redo a previously undone timeline operation.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "export_video",
            "description": "Render and export the full timeline to a video/GIF/audio file via FFmpeg.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "output_path": { "type": "string" },
                    "format": { "type": "string", "enum": ["mp4", "mov", "webm", "gif", "mp3", "wav", "flac"], "default": "mp4" },
                    "codec": { "type": "string", "enum": ["libx264", "libx265", "libvpx-vp9", "libsvtav1", "prores", "gif"], "default": "libx264" },
                    "width": { "type": "integer" },
                    "height": { "type": "integer" },
                    "fps": { "type": "number" },
                    "crf": { "type": "integer", "default": 18 },
                    "hw_accel": { "type": "string", "enum": ["none", "vaapi", "nvenc"], "default": "none" }
                },
                "required": ["output_path"]
            }
        }
    ])
}

pub async fn execute_tool(state: &Arc<AppState>, name: &str, args: &Value) -> Result<Value> {
    let outcome = execute_tool_inner(state, name, args).await;
    match &outcome {
        Ok((_, summary)) => {
            state.record_mcp_action(name, summary.clone(), true).await;
        }
        Err(err) => {
            state
                .record_mcp_action(name, format!("Error: {err}"), false)
                .await;
        }
    }
    outcome.map(|(val, _)| val)
}

async fn execute_tool_inner(
    state: &Arc<AppState>,
    name: &str,
    args: &Value,
) -> Result<(Value, String)> {
    match name {
        "get_project_state" => {
            let snap = state.snapshot().await;
            Ok((
                text_result(&serde_json::to_string_pretty(&snap)?),
                "Read project state".into(),
            ))
        }
        "create_project" => {
            let pname = args
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Untitled Film");
            let (mut w, mut h) = (
                args.get("width").and_then(Value::as_u64).unwrap_or(1920) as u32,
                args.get("height").and_then(Value::as_u64).unwrap_or(1080) as u32,
            );
            if let Some(preset) = args.get("aspect_preset").and_then(Value::as_str) {
                (w, h) = match preset {
                    "9:16" => (1080, 1920),
                    "1:1" => (1080, 1080),
                    "4:5" => (1080, 1350),
                    "2.39:1" => (2560, 1072),
                    _ => (1920, 1080),
                };
            }
            let fps = args.get("fps").and_then(Value::as_f64).unwrap_or(30.0);
            let proj = Project::new(pname, w, h, fps);
            {
                let mut sess = state.session.write().await;
                *sess = ProjectSession::new(proj.clone());
            }
            state.notify_project_updated("mcp", format!("Created project {pname}"));
            Ok((
                text_result(&serde_json::to_string_pretty(&proj)?),
                format!("Created project '{pname}' ({w}x{h} @ {fps}fps)"),
            ))
        }
        "open_project" => {
            let path = req_str(args, "path")?;
            let raw = tokio::fs::read_to_string(path).await?;
            let mut proj: Project = serde_json::from_str(&raw)?;
            proj.project_path = Some(path.to_string());
            let name = proj.name.clone();
            {
                let mut sess = state.session.write().await;
                *sess = ProjectSession::new(proj.clone());
            }
            state.notify_project_updated("mcp", format!("Opened {name}"));
            Ok((
                text_result(&serde_json::to_string_pretty(&proj)?),
                format!("Opened project '{name}'"),
            ))
        }
        "save_project" => {
            let path = req_str(args, "path")?;
            let mut sess = state.session.write().await;
            sess.project.project_path = Some(path.to_string());
            sess.project.touch();
            let raw = serde_json::to_string_pretty(&sess.project)?;
            if let Some(parent) = Path::new(path).parent()
                && !parent.as_os_str().is_empty() {
                    tokio::fs::create_dir_all(parent).await.ok();
                }
            tokio::fs::write(path, raw).await?;
            sess.dirty = false;
            Ok((
                text_result(&json!({ "saved": path }).to_string()),
                format!("Saved project to {path}"),
            ))
        }
        "set_canvas" => {
            let mut sess = state.session.write().await;
            let w = args
                .get("width")
                .and_then(Value::as_u64)
                .map(|v| v as u32)
                .unwrap_or(sess.project.canvas.width);
            let h = args
                .get("height")
                .and_then(Value::as_u64)
                .map(|v| v as u32)
                .unwrap_or(sess.project.canvas.height);
            let fps = args
                .get("fps")
                .and_then(Value::as_f64)
                .unwrap_or(sess.project.canvas.fps);
            let bg = args
                .get("background")
                .and_then(Value::as_str)
                .map(String::from);
            sess.set_canvas(w, h, fps, bg);
            let canvas = sess.project.canvas.clone();
            drop(sess);
            state.notify_project_updated("mcp", format!("Canvas set to {w}x{h}"));
            Ok((
                text_result(&serde_json::to_string_pretty(&canvas)?),
                format!("Set canvas to {w}x{h} @ {fps}fps"),
            ))
        }
        "import_media" => {
            let path = req_str(args, "path")?;
            let asset = media::probe_media(Path::new(path), &state.cache_dir).await?;
            let add_tl = args
                .get("add_to_timeline")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let start = args.get("start").and_then(Value::as_f64);
            let mut added_clip = None;
            {
                let mut sess = state.session.write().await;
                sess.push_undo();
                sess.project.media.push(asset.clone());
                if add_tl {
                    let s = start.unwrap_or_else(|| sess.project.duration());
                    let clip = Clip::from_media(&asset, s);
                    added_clip = Some(sess.add_clip_to_track(None, clip)?);
                }
            }
            state.notify_project_updated("mcp", format!("Imported {}", asset.name));
            Ok((
                text_result(&serde_json::to_string_pretty(&json!({
                    "media": asset,
                    "clip": added_clip
                }))?),
                format!("Imported media '{}'", asset.name),
            ))
        }
        "list_media" => {
            let sess = state.session.read().await;
            Ok((
                text_result(&serde_json::to_string_pretty(&sess.project.media)?),
                format!("Listed {} media assets", sess.project.media.len()),
            ))
        }
        "add_track" => {
            let tname = req_str(args, "name")?;
            let kind: TrackKind = serde_json::from_value(
                args.get("kind")
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("Missing kind"))?,
            )?;
            let track = {
                let mut sess = state.session.write().await;
                sess.add_track(tname.to_string(), kind)
            };
            state.notify_project_updated("mcp", format!("Added track {tname}"));
            Ok((
                text_result(&serde_json::to_string_pretty(&track)?),
                format!("Added track '{tname}'"),
            ))
        }
        "remove_track" => {
            let tid = req_str(args, "track_id")?;
            {
                let mut sess = state.session.write().await;
                sess.remove_track(tid)?;
            }
            state.notify_project_updated("mcp", "Removed track");
            Ok((
                text_result(&json!({ "removed_track": tid }).to_string()),
                format!("Removed track {tid}"),
            ))
        }
        "add_clip" => {
            let mid = req_str(args, "media_id")?;
            let tid = args.get("track_id").and_then(Value::as_str);
            let start = args.get("start").and_then(Value::as_f64).unwrap_or(0.0);
            let source_in = args.get("source_in").and_then(Value::as_f64).unwrap_or(0.0);
            let dur_opt = args.get("duration").and_then(Value::as_f64);
            let clip = {
                let mut sess = state.session.write().await;
                let asset = sess
                    .project
                    .find_media(mid)
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("Media not found: {mid}"))?;
                let mut c = Clip::from_media(&asset, start);
                c.source_in = source_in.max(0.0);
                if let Some(d) = dur_opt {
                    c.duration = d.max(0.1);
                }
                c.source_out = c.source_in + c.duration * c.speed;
                sess.add_clip_to_track(tid, c)?
            };
            state.notify_project_updated("mcp", format!("Added clip {}", clip.name));
            Ok((
                text_result(&serde_json::to_string_pretty(&clip)?),
                format!("Added clip '{}' at {:.2}s", clip.name, clip.start),
            ))
        }
        "split_clip" => {
            let cid = req_str(args, "clip_id")?;
            let at = req_f64(args, "at_time")?;
            let (left, right) = {
                let mut sess = state.session.write().await;
                sess.split_clip(cid, at)?
            };
            state.notify_project_updated("mcp", format!("Split clip at {at:.2}s"));
            Ok((
                text_result(&serde_json::to_string_pretty(&json!({
                    "left": left,
                    "right": right
                }))?),
                format!("Split clip at {at:.2}s"),
            ))
        }
        "trim_clip" => {
            let cid = req_str(args, "clip_id")?;
            let clip = {
                let mut sess = state.session.write().await;
                sess.trim_clip(
                    cid,
                    args.get("start").and_then(Value::as_f64),
                    args.get("duration").and_then(Value::as_f64),
                    args.get("source_in").and_then(Value::as_f64),
                )?
            };
            state.notify_project_updated("mcp", format!("Trimmed clip {}", clip.name));
            Ok((
                text_result(&serde_json::to_string_pretty(&clip)?),
                format!("Trimmed clip '{}'", clip.name),
            ))
        }
        "move_clip" => {
            let cid = req_str(args, "clip_id")?;
            let start = req_f64(args, "start")?;
            let tid = args.get("track_id").and_then(Value::as_str);
            let clip = {
                let mut sess = state.session.write().await;
                sess.move_clip(cid, start, tid)?
            };
            state.notify_project_updated("mcp", format!("Moved clip to {start:.2}s"));
            Ok((
                text_result(&serde_json::to_string_pretty(&clip)?),
                format!("Moved '{}' to {start:.2}s", clip.name),
            ))
        }
        "delete_clip" => {
            let cid = req_str(args, "clip_id")?;
            let ripple = args.get("ripple").and_then(Value::as_bool).unwrap_or(false);
            {
                let mut sess = state.session.write().await;
                sess.delete_clip(cid, ripple)?;
            }
            state.notify_project_updated("mcp", "Deleted clip");
            Ok((
                text_result(&json!({ "deleted": cid, "ripple": ripple }).to_string()),
                format!("Deleted clip (ripple={ripple})"),
            ))
        }
        "detach_audio" => {
            let cid = req_str(args, "clip_id")?;
            let audio_clip = {
                let mut sess = state.session.write().await;
                sess.detach_audio(cid)?
            };
            state.notify_project_updated("mcp", "Detached audio");
            Ok((
                text_result(&serde_json::to_string_pretty(&audio_clip)?),
                format!("Detached audio '{}'", audio_clip.name),
            ))
        }
        "set_clip_transform" => {
            let cid = req_str(args, "clip_id")?;
            let clip = {
                let mut sess = state.session.write().await;
                if sess.project.find_clip(cid).is_none() {
                    bail!("Clip not found: {cid}");
                }
                sess.push_undo();
                let c = sess.project.find_clip_mut(cid).unwrap();
                if let Some(v) = args.get("x").and_then(Value::as_f64) {
                    c.transform.x = v;
                }
                if let Some(v) = args.get("y").and_then(Value::as_f64) {
                    c.transform.y = v;
                }
                if let Some(v) = args.get("scale_x").and_then(Value::as_f64) {
                    c.transform.scale_x = v.clamp(0.05, 8.0);
                }
                if let Some(v) = args.get("scale_y").and_then(Value::as_f64) {
                    c.transform.scale_y = v.clamp(0.05, 8.0);
                }
                if let Some(v) = args.get("rotation").and_then(Value::as_f64) {
                    c.transform.rotation = v;
                }
                if let Some(v) = args.get("opacity").and_then(Value::as_f64) {
                    c.transform.opacity = v.clamp(0.0, 1.0);
                }
                if let Some(v) = args.get("flip_h").and_then(Value::as_bool) {
                    c.transform.flip_h = v;
                }
                if let Some(v) = args.get("flip_v").and_then(Value::as_bool) {
                    c.transform.flip_v = v;
                }
                if let Some(v) = args.get("crop_top").and_then(Value::as_f64) {
                    c.transform.crop_top = v.clamp(0.0, 0.45);
                }
                if let Some(v) = args.get("crop_bottom").and_then(Value::as_f64) {
                    c.transform.crop_bottom = v.clamp(0.0, 0.45);
                }
                if let Some(v) = args.get("crop_left").and_then(Value::as_f64) {
                    c.transform.crop_left = v.clamp(0.0, 0.45);
                }
                if let Some(v) = args.get("crop_right").and_then(Value::as_f64) {
                    c.transform.crop_right = v.clamp(0.0, 0.45);
                }
                if let Some(bm) = args.get("blend_mode")
                    && let Ok(parsed) = serde_json::from_value(bm.clone()) {
                        c.transform.blend_mode = parsed;
                    }
                if let Some(mk) = args.get("mask_kind")
                    && let Ok(parsed) = serde_json::from_value(mk.clone()) {
                        c.mask.kind = parsed;
                    }
                c.clone()
            };
            state.notify_project_updated("mcp", format!("Updated transform on {}", clip.name));
            Ok((
                text_result(&serde_json::to_string_pretty(&clip.transform)?),
                format!("Updated transform on '{}'", clip.name),
            ))
        }
        "set_clip_speed" => {
            let cid = req_str(args, "clip_id")?;
            let clip = {
                let mut sess = state.session.write().await;
                if sess.project.find_clip(cid).is_none() {
                    bail!("Clip not found: {cid}");
                }
                sess.push_undo();
                let c = sess.project.find_clip_mut(cid).unwrap();
                if let Some(sp) = args.get("speed").and_then(Value::as_f64) {
                    let old_src = c.duration * c.speed;
                    c.speed = sp.clamp(0.1, 16.0);
                    c.duration = (old_src / c.speed).max(0.1);
                }
                if let Some(rev) = args.get("reversed").and_then(Value::as_bool) {
                    c.reversed = rev;
                }
                if let Some(curve) = args.get("curve").and_then(Value::as_str) {
                    c.speed_curve = match curve {
                        "montage" => SpeedCurve::Montage,
                        "hero" => SpeedCurve::Hero,
                        "bullet" => SpeedCurve::Bullet,
                        "jump_cut" => SpeedCurve::JumpCut,
                        "flash_in" => SpeedCurve::FlashIn,
                        "flash_out" => SpeedCurve::FlashOut,
                        _ => SpeedCurve::Uniform,
                    };
                }
                c.clone()
            };
            state.notify_project_updated("mcp", format!("Set speed {:.2}x", clip.speed));
            Ok((
                text_result(&serde_json::to_string_pretty(&clip)?),
                format!("Set speed {:.2}x on '{}'", clip.speed, clip.name),
            ))
        }
        "set_clip_color" => {
            let cid = req_str(args, "clip_id")?;
            let color = {
                let mut sess = state.session.write().await;
                if sess.project.find_clip(cid).is_none() {
                    bail!("Clip not found: {cid}");
                }
                sess.push_undo();
                let c = sess.project.find_clip_mut(cid).unwrap();
                if let Some(preset) = args.get("lut_preset").and_then(Value::as_str) {
                    c.color.apply_preset(preset);
                }
                if let Some(lp) = args.get("lut_path").and_then(Value::as_str) {
                    c.color.lut_path = (!lp.is_empty()).then(|| lp.to_string());
                }
                if let Some(v) = args.get("exposure").and_then(Value::as_f64) {
                    c.color.exposure = v.clamp(-2.0, 2.0);
                }
                if let Some(v) = args.get("brightness").and_then(Value::as_f64) {
                    c.color.brightness = v.clamp(-1.0, 1.0);
                }
                if let Some(v) = args.get("contrast").and_then(Value::as_f64) {
                    c.color.contrast = v.clamp(0.1, 3.0);
                }
                if let Some(v) = args.get("saturation").and_then(Value::as_f64) {
                    c.color.saturation = v.clamp(0.0, 3.0);
                }
                if let Some(v) = args.get("vibrance").and_then(Value::as_f64) {
                    c.color.vibrance = v.clamp(-1.0, 1.0);
                }
                if let Some(v) = args.get("temperature").and_then(Value::as_f64) {
                    c.color.temperature = v.clamp(-1.0, 1.0);
                }
                if let Some(v) = args.get("tint").and_then(Value::as_f64) {
                    c.color.tint = v.clamp(-1.0, 1.0);
                }
                if let Some(v) = args.get("highlights").and_then(Value::as_f64) {
                    c.color.highlights = v.clamp(-1.0, 1.0);
                }
                if let Some(v) = args.get("shadows").and_then(Value::as_f64) {
                    c.color.shadows = v.clamp(-1.0, 1.0);
                }
                if let Some(v) = args.get("gamma").and_then(Value::as_f64) {
                    c.color.gamma = v.clamp(0.2, 3.0);
                }
                if let Some(v) = args.get("sharpen").and_then(Value::as_f64) {
                    c.color.sharpen = v.clamp(0.0, 2.0);
                }
                if let Some(v) = args.get("vignette").and_then(Value::as_f64) {
                    c.color.vignette = v.clamp(0.0, 1.0);
                }
                if let Some(v) = args.get("grain").and_then(Value::as_f64) {
                    c.color.grain = v.clamp(0.0, 1.0);
                }
                c.color.clone()
            };
            state.notify_project_updated("mcp", format!("Color graded ({})", color.lut_preset));
            Ok((
                text_result(&serde_json::to_string_pretty(&color)?),
                format!("Applied color grade ({})", color.lut_preset),
            ))
        }
        "set_clip_chroma_key" => {
            let cid = req_str(args, "clip_id")?;
            let ck = {
                let mut sess = state.session.write().await;
                if sess.project.find_clip(cid).is_none() {
                    bail!("Clip not found: {cid}");
                }
                sess.push_undo();
                let c = sess.project.find_clip_mut(cid).unwrap();
                if let Some(v) = args.get("enabled").and_then(Value::as_bool) {
                    c.chroma_key.enabled = v;
                }
                if let Some(v) = args.get("color").and_then(Value::as_str) {
                    c.chroma_key.color = v.to_string();
                }
                if let Some(v) = args.get("similarity").and_then(Value::as_f64) {
                    c.chroma_key.similarity = v.clamp(0.01, 1.0);
                }
                if let Some(v) = args.get("smoothness").and_then(Value::as_f64) {
                    c.chroma_key.smoothness = v.clamp(0.0, 1.0);
                }
                if let Some(v) = args.get("spill").and_then(Value::as_f64) {
                    c.chroma_key.spill = v.clamp(0.0, 1.0);
                }
                c.chroma_key.clone()
            };
            state.notify_project_updated("mcp", "Updated chroma key");
            Ok((
                text_result(&serde_json::to_string_pretty(&ck)?),
                format!("Set chroma key enabled={}", ck.enabled),
            ))
        }
        "add_effect" => {
            let cid = req_str(args, "clip_id")?;
            let kind: EffectKind = serde_json::from_value(
                args.get("kind")
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("Missing effect kind"))?,
            )?;
            let intensity = args.get("intensity").and_then(Value::as_f64).unwrap_or(0.5);
            let fx = {
                let mut sess = state.session.write().await;
                if sess.project.find_clip(cid).is_none() {
                    bail!("Clip not found: {cid}");
                }
                sess.push_undo();
                let c = sess.project.find_clip_mut(cid).unwrap();
                let fx = VideoEffect::new(kind, intensity);
                c.effects.push(fx.clone());
                fx
            };
            state.notify_project_updated("mcp", format!("Added effect {:?}", kind));
            Ok((
                text_result(&serde_json::to_string_pretty(&fx)?),
                format!("Added effect {:?}", kind),
            ))
        }
        "set_transition" => {
            let cid = req_str(args, "clip_id")?;
            let edge = req_str(args, "edge")?;
            let kind_str = req_str(args, "kind")?;
            let duration = args.get("duration").and_then(Value::as_f64).unwrap_or(0.5);
            let tr = if kind_str == "none" {
                None
            } else {
                let kind: TransitionKind = serde_json::from_value(json!(kind_str))?;
                Some(Transition {
                    kind,
                    duration: duration.clamp(0.05, 5.0),
                })
            };
            {
                let mut sess = state.session.write().await;
                if sess.project.find_clip(cid).is_none() {
                    bail!("Clip not found: {cid}");
                }
                sess.push_undo();
                let c = sess.project.find_clip_mut(cid).unwrap();
                if edge == "in" {
                    c.transition_in = tr.clone();
                } else {
                    c.transition_out = tr.clone();
                }
            }
            state.notify_project_updated("mcp", format!("Set {edge} transition ({kind_str})"));
            Ok((
                text_result(&serde_json::to_string_pretty(&tr)?),
                format!("Set {edge} transition to {kind_str}"),
            ))
        }
        "add_keyframe" => {
            let cid = req_str(args, "clip_id")?;
            let time = req_f64(args, "time")?;
            let prop: KeyframeProp = serde_json::from_value(
                args.get("property")
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("Missing property"))?,
            )?;
            let value = req_f64(args, "value")?;
            let easing: Easing = args
                .get("easing")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or(Easing::Cinematic);
            let kf = {
                let mut sess = state.session.write().await;
                sess.add_keyframe(cid, time, prop, value, easing)?
            };
            state.notify_project_updated("mcp", format!("Added {:?} keyframe", prop));
            Ok((
                text_result(&serde_json::to_string_pretty(&kf)?),
                format!("Added {:?}={value:.2} keyframe at {time:.2}s", prop),
            ))
        }
        "add_text_clip" => {
            let content = req_str(args, "content")?;
            let start = args.get("start").and_then(Value::as_f64).unwrap_or(0.0);
            let duration = args.get("duration").and_then(Value::as_f64).unwrap_or(3.0);
            let tid = args.get("track_id").and_then(Value::as_str);
            let mut tc = TextContent {
                content: content.to_string(),
                ..TextContent::default()
            };
            if let Some(f) = args.get("font_family").and_then(Value::as_str) {
                tc.font_family = f.to_string();
            }
            if let Some(sz) = args.get("font_size").and_then(Value::as_f64) {
                tc.font_size = sz.clamp(12.0, 280.0);
            }
            if let Some(col) = args.get("color").and_then(Value::as_str) {
                tc.color = col.to_string();
            }
            if let Some(bg) = args.get("bg_color").and_then(Value::as_str) {
                tc.bg_color = bg.to_string();
            }
            if let Some(ai) = args.get("animation_in")
                && let Ok(a) = serde_json::from_value(ai.clone()) {
                    tc.animation_in = a;
                }
            if let Some(ao) = args.get("animation_out")
                && let Ok(a) = serde_json::from_value(ao.clone()) {
                    tc.animation_out = a;
                }
            let mut clip = Clip::new_text(tc, start, duration);
            if let Some(x) = args.get("x").and_then(Value::as_f64) {
                clip.transform.x = x;
            }
            if let Some(y) = args.get("y").and_then(Value::as_f64) {
                clip.transform.y = y;
            }
            let added = {
                let mut sess = state.session.write().await;
                sess.add_clip_to_track(tid, clip)?
            };
            state.notify_project_updated("mcp", format!("Added title '{}'", added.name));
            Ok((
                text_result(&serde_json::to_string_pretty(&added)?),
                format!("Added text clip '{}' at {start:.2}s", added.name),
            ))
        }
        "add_sticker_clip" => {
            let kind: StickerKind = serde_json::from_value(
                args.get("kind")
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("Missing sticker kind"))?,
            )?;
            let start = args.get("start").and_then(Value::as_f64).unwrap_or(0.0);
            let duration = args.get("duration").and_then(Value::as_f64).unwrap_or(4.0);
            let sc = StickerContent {
                kind,
                primary_color: args
                    .get("primary_color")
                    .and_then(Value::as_str)
                    .unwrap_or("#e08a3c")
                    .to_string(),
                secondary_color: "#f2ece3".into(),
                label: args
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                stroke_width: 3.0,
            };
            let clip = Clip::new_sticker(sc, start, duration);
            let added = {
                let mut sess = state.session.write().await;
                sess.add_clip_to_track(None, clip)?
            };
            state.notify_project_updated("mcp", format!("Added sticker {:?}", kind));
            Ok((
                text_result(&serde_json::to_string_pretty(&added)?),
                format!("Added sticker {:?}", kind),
            ))
        }
        "import_subtitles_srt" => {
            let srt_text = if let Some(t) = args.get("srt_text").and_then(Value::as_str) {
                t.to_string()
            } else if let Some(p) = args.get("srt_path").and_then(Value::as_str) {
                tokio::fs::read_to_string(p).await?
            } else {
                bail!("Provide either srt_text or srt_path");
            };
            let tid = args.get("track_id").and_then(Value::as_str);
            let clips = {
                let mut sess = state.session.write().await;
                sess.import_srt(&srt_text, tid)?
            };
            state.notify_project_updated("mcp", format!("Imported {} subtitles", clips.len()));
            Ok((
                text_result(&json!({ "imported_count": clips.len(), "clips": clips }).to_string()),
                format!("Imported {} subtitle cues", clips.len()),
            ))
        }
        "set_audio_settings" => {
            let cid = req_str(args, "clip_id")?;
            let audio = {
                let mut sess = state.session.write().await;
                if sess.project.find_clip(cid).is_none() {
                    bail!("Clip not found: {cid}");
                }
                sess.push_undo();
                let c = sess.project.find_clip_mut(cid).unwrap();
                if let Some(v) = args.get("volume").and_then(Value::as_f64) {
                    c.audio.volume = v.clamp(0.0, 3.0);
                }
                if let Some(v) = args.get("muted").and_then(Value::as_bool) {
                    c.audio.muted = v;
                }
                if let Some(v) = args.get("pan").and_then(Value::as_f64) {
                    c.audio.pan = v.clamp(-1.0, 1.0);
                }
                if let Some(v) = args.get("fade_in").and_then(Value::as_f64) {
                    c.audio.fade_in = v.max(0.0);
                }
                if let Some(v) = args.get("fade_out").and_then(Value::as_f64) {
                    c.audio.fade_out = v.max(0.0);
                }
                if let Some(v) = args.get("eq_low").and_then(Value::as_f64) {
                    c.audio.eq_low = v.clamp(-12.0, 12.0);
                }
                if let Some(v) = args.get("eq_mid").and_then(Value::as_f64) {
                    c.audio.eq_mid = v.clamp(-12.0, 12.0);
                }
                if let Some(v) = args.get("eq_high").and_then(Value::as_f64) {
                    c.audio.eq_high = v.clamp(-12.0, 12.0);
                }
                if let Some(v) = args.get("denoise").and_then(Value::as_f64) {
                    c.audio.denoise = v.clamp(0.0, 1.0);
                }
                if let Some(v) = args.get("normalize_lufs").and_then(Value::as_bool) {
                    c.audio.normalize_lufs = v;
                }
                if let Some(fx) = args.get("voice_fx")
                    && let Ok(parsed) = serde_json::from_value(fx.clone()) {
                        c.audio.voice_fx = parsed;
                    }
                c.audio.clone()
            };
            state.notify_project_updated("mcp", "Updated audio mix");
            Ok((
                text_result(&serde_json::to_string_pretty(&audio)?),
                format!("Updated audio (vol={:.0}%)", audio.volume * 100.0),
            ))
        }
        "detect_silences" => {
            let mid = req_str(args, "media_id")?;
            let noise_db = args.get("noise_db").and_then(Value::as_f64).unwrap_or(-35.0);
            let min_dur = args
                .get("min_duration")
                .and_then(Value::as_f64)
                .unwrap_or(0.45);
            let path = {
                let sess = state.session.read().await;
                sess.project
                    .find_media(mid)
                    .map(|m| m.path.clone())
                    .ok_or_else(|| anyhow::anyhow!("Media not found: {mid}"))?
            };
            let silences = media::detect_silences(Path::new(&path), noise_db, min_dur).await?;
            Ok((
                text_result(&serde_json::to_string_pretty(&silences)?),
                format!("Detected {} silent segments", silences.len()),
            ))
        }
        "auto_cut_silences" => {
            let cid = req_str(args, "clip_id")?;
            let noise_db = args.get("noise_db").and_then(Value::as_f64).unwrap_or(-35.0);
            let min_dur = args
                .get("min_duration")
                .and_then(Value::as_f64)
                .unwrap_or(0.45);
            let pad = args.get("padding").and_then(Value::as_f64).unwrap_or(0.08);
            let ripple = args.get("ripple").and_then(Value::as_bool).unwrap_or(true);

            let (media_path, src_in, speed) = {
                let sess = state.session.read().await;
                let (_, clip) = sess
                    .project
                    .find_clip(cid)
                    .ok_or_else(|| anyhow::anyhow!("Clip not found: {cid}"))?;
                let mid = clip
                    .media_id
                    .as_deref()
                    .ok_or_else(|| anyhow::anyhow!("Clip has no media source"))?;
                let asset = sess
                    .project
                    .find_media(mid)
                    .ok_or_else(|| anyhow::anyhow!("Media asset not found"))?;
                (asset.path.clone(), clip.source_in, clip.speed)
            };

            let silences = media::detect_silences(Path::new(&media_path), noise_db, min_dur).await?;
            let cuts: Vec<(f64, f64)> = silences
                .iter()
                .filter_map(|iv| {
                    let s = ((iv.start - src_in) / speed) + pad;
                    let e = ((iv.end - src_in) / speed) - pad;
                    (e > s + 0.05).then_some((s, e))
                })
                .collect();
            if cuts.is_empty() {
                return Ok((
                    text_result(&json!({ "removed_silences": 0, "message": "No silence cuts needed" }).to_string()),
                    "No silences found to cut".into(),
                ));
            }
            let segments = {
                let mut sess = state.session.write().await;
                sess.cut_intervals_out(cid, &cuts, ripple)?
            };
            state.notify_project_updated(
                "mcp",
                format!("Auto-cut {} silences -> {} clips", cuts.len(), segments.len()),
            );
            Ok((
                text_result(&serde_json::to_string_pretty(&json!({
                    "removed_silences": cuts.len(),
                    "resulting_clips": segments
                }))?),
                format!("Auto-cut {} silences into {} clips", cuts.len(), segments.len()),
            ))
        }
        "detect_beats" => {
            let mid = req_str(args, "media_id")?;
            let sens = args
                .get("sensitivity")
                .and_then(Value::as_f64)
                .unwrap_or(0.6);
            let add_markers = args
                .get("add_markers")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let offset = args.get("offset").and_then(Value::as_f64).unwrap_or(0.0);
            let path = {
                let sess = state.session.read().await;
                sess.project
                    .find_media(mid)
                    .map(|m| m.path.clone())
                    .ok_or_else(|| anyhow::anyhow!("Media not found: {mid}"))?
            };
            let beats = media::detect_beats(Path::new(&path), sens).await?;
            if add_markers && !beats.is_empty() {
                let mut sess = state.session.write().await;
                sess.push_undo();
                for (i, &t) in beats.iter().enumerate() {
                    sess.project.markers.push(Marker {
                        id: Uuid::new_v4().to_string(),
                        time: (t + offset).max(0.0),
                        label: format!("Beat {}", i + 1),
                        color: "#3aa884".into(),
                        kind: MarkerKind::Beat,
                    });
                }
                sess.project
                    .markers
                    .sort_by(|a, b| a.time.total_cmp(&b.time));
                drop(sess);
                state.notify_project_updated("mcp", format!("Added {} beat markers", beats.len()));
            }
            Ok((
                text_result(&json!({ "beat_count": beats.len(), "beats": beats }).to_string()),
                format!("Detected {} beats", beats.len()),
            ))
        }
        "add_marker" => {
            let time = req_f64(args, "time")?;
            let label = req_str(args, "label")?;
            let color = args.get("color").and_then(Value::as_str).map(String::from);
            let kind: MarkerKind = args
                .get("kind")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or(MarkerKind::AiNote);
            let m = {
                let mut sess = state.session.write().await;
                sess.add_marker(time, label.to_string(), color, kind)
            };
            state.notify_project_updated("mcp", format!("Added marker '{label}'"));
            Ok((
                text_result(&serde_json::to_string_pretty(&m)?),
                format!("Added marker '{label}' at {time:.2}s"),
            ))
        }
        "extract_frame_preview" => {
            let mid = req_str(args, "media_id")?;
            let time = args.get("time").and_then(Value::as_f64).unwrap_or(0.0);
            let width = args.get("width").and_then(Value::as_u64).unwrap_or(640) as u32;
            let path = {
                let sess = state.session.read().await;
                sess.project
                    .find_media(mid)
                    .map(|m| m.path.clone())
                    .ok_or_else(|| anyhow::anyhow!("Media not found: {mid}"))?
            };
            let png = media::extract_frame_png(Path::new(&path), time, width.clamp(160, 1920)).await?;
            let encoded = base64::engine::general_purpose::STANDARD.encode(png);
            Ok((
                json!({
                    "content": [
                        { "type": "image", "data": encoded, "mimeType": "image/png" },
                        { "type": "text", "text": format!("Frame extracted at {time:.2}s from {path}") }
                    ]
                }),
                format!("Extracted visual frame at {time:.2}s"),
            ))
        }
        "undo" => {
            let ok = state.session.write().await.undo();
            if ok {
                state.notify_project_updated("mcp", "Undo");
            }
            Ok((
                text_result(&json!({ "undone": ok }).to_string()),
                if ok { "Undid last edit" } else { "Nothing to undo" }.into(),
            ))
        }
        "redo" => {
            let ok = state.session.write().await.redo();
            if ok {
                state.notify_project_updated("mcp", "Redo");
            }
            Ok((
                text_result(&json!({ "redone": ok }).to_string()),
                if ok { "Redid edit" } else { "Nothing to redo" }.into(),
            ))
        }
        "export_video" => {
            let out_path = req_str(args, "output_path")?;
            let project = state.session.read().await.project.clone();
            let mut settings = ExportSettings::default_for(&project, out_path);
            if let Some(v) = args.get("format").and_then(Value::as_str) {
                settings.format = v.to_string();
            }
            if let Some(v) = args.get("codec").and_then(Value::as_str) {
                settings.codec = v.to_string();
            }
            if let Some(v) = args.get("width").and_then(Value::as_u64) {
                settings.width = v as u32;
            }
            if let Some(v) = args.get("height").and_then(Value::as_u64) {
                settings.height = v as u32;
            }
            if let Some(v) = args.get("fps").and_then(Value::as_f64) {
                settings.fps = v;
            }
            if let Some(v) = args.get("crf").and_then(Value::as_u64) {
                settings.crf = v as u32;
            }
            if let Some(v) = args.get("hw_accel").and_then(Value::as_str) {
                settings.hw_accel = v.to_string();
            }
            let job_id = Uuid::new_v4().to_string();
            let tx = state.events_tx.clone();
            let rendered = media::run_export(&project, &settings, &job_id, move |prog: ExportProgress| {
                let _ = tx.send(ServerEvent::ExportProgress(prog));
            })
            .await?;
            Ok((
                text_result(&json!({ "exported": rendered, "format": settings.format, "codec": settings.codec }).to_string()),
                format!("Exported video to {rendered}"),
            ))
        }
        _ => bail!("Unknown MCP tool: {name}"),
    }
}

fn text_result(text: &str) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }]
    })
}

fn req_str<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("Missing required string argument '{key}'"))
}

fn req_f64(args: &Value, key: &str) -> Result<f64> {
    args.get(key)
        .and_then(Value::as_f64)
        .ok_or_else(|| anyhow::anyhow!("Missing required numeric argument '{key}'"))
}
