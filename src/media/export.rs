use crate::model::*;
use anyhow::{Context, Result, bail};
use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ExportProgress {
    pub job_id: String,
    pub status: String, // running, completed, failed, cancelled
    pub progress: f64,  // 0.0 .. 1.0
    pub speed: String,
    pub output_path: String,
    pub error: Option<String>,
}

/// Build the full FFmpeg command arguments from a Kinoform Project & ExportSettings.
pub fn build_ffmpeg_args(project: &Project, settings: &ExportSettings) -> Result<Vec<String>> {
    let total_dur = project.duration().max(0.5);
    let w = settings.width.max(128) & !1; // even dimensions for yuv420p
    let h = settings.height.max(128) & !1;
    let fps = settings.fps.clamp(12.0, 120.0);
    let audio_only = matches!(settings.format.as_str(), "mp3" | "wav" | "flac");

    let mut args: Vec<String> = vec![
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "warning".into(),
        "-progress".into(),
        "pipe:1".into(),
    ];

    if settings.hw_accel == "vaapi" && !audio_only {
        args.extend([
            "-vaapi_device".into(),
            "/dev/dri/renderD128".into(),
        ]);
    }

    // Collect distinct media inputs referenced by active clips
    let mut media_input_index: HashMap<String, usize> = HashMap::new();
    let mut input_paths: Vec<(String, MediaKind)> = Vec::new();

    for track in &project.tracks {
        if !track.visible && track.kind != TrackKind::Audio {
            continue;
        }
        for clip in &track.clips {
            if clip.disabled {
                continue;
            }
            if let Some(mid) = &clip.media_id
                && !media_input_index.contains_key(mid)
                    && let Some(asset) = project.find_media(mid)
                        && Path::new(&asset.path).exists() {
                            let idx = input_paths.len();
                            media_input_index.insert(mid.clone(), idx);
                            input_paths.push((asset.path.clone(), asset.kind));
                        }
        }
    }

    for (path, kind) in &input_paths {
        if *kind == MediaKind::Image {
            args.extend(["-loop".into(), "1".into(), "-framerate".into(), format!("{fps:.2}")]);
        }
        args.extend(["-i".into(), path.clone()]);
    }

    let mut filter_parts: Vec<String> = Vec::new();
    let mut current_v: String;

    if !audio_only {
        let bg_hex = project.canvas.background.trim_start_matches('#');
        let bg = if bg_hex.len() == 6 { bg_hex } else { "0b0a09" };
        filter_parts.push(format!(
            "color=c=0x{bg}:s={w}x{h}:r={fps:.3}:d={total_dur:.3},format=rgba[vbase]"
        ));
        current_v = "vbase".into();

        // Layer order: bottom video tracks first, overlay/text/effect tracks above
        let mut visual_tracks: Vec<&Track> = project
            .tracks
            .iter()
            .filter(|t| t.visible && t.kind != TrackKind::Audio)
            .collect();
        visual_tracks.reverse();

        let mut clip_counter = 0_usize;

        for track in &visual_tracks {
            for clip in &track.clips {
                if clip.disabled {
                    continue;
                }
                clip_counter += 1;
                match clip.kind {
                    ClipKind::Video | ClipKind::Image => {
                        let Some(mid) = &clip.media_id else { continue };
                        let Some(&in_idx) = media_input_index.get(mid) else {
                            continue;
                        };
                        let label_in = format!("vc{clip_counter}");
                        let mut chain: Vec<String> = Vec::new();

                        let eff_speed = clip.speed_curve.effective_average_multiplier(clip.speed);
                        if clip.kind == ClipKind::Image {
                            chain.push(format!("trim=duration={:.3}", clip.duration));
                            chain.push("setpts=PTS-STARTPTS".into());
                        } else {
                            let s_in = clip.source_in.max(0.0);
                            let s_out = (s_in + clip.duration * eff_speed).max(s_in + 0.05);
                            chain.push(format!("trim=start={s_in:.3}:end={s_out:.3}"));
                            chain.push("setpts=PTS-STARTPTS".into());
                            if clip.reversed {
                                chain.push("reverse".into());
                            }
                            if (eff_speed - 1.0).abs() > 0.01 {
                                chain.push(format!("setpts=PTS/{eff_speed:.4}"));
                            }
                        }
                        chain.push(format!("fps={fps:.3}"));

                        // Crop if specified
                        let ct = clip.transform.crop_top.clamp(0.0, 0.45);
                        let cb = clip.transform.crop_bottom.clamp(0.0, 0.45);
                        let cl = clip.transform.crop_left.clamp(0.0, 0.45);
                        let cr = clip.transform.crop_right.clamp(0.0, 0.45);
                        if ct + cb + cl + cr > 0.001 {
                            chain.push(format!(
                                "crop=iw*{:.4}:ih*{:.4}:iw*{:.4}:ih*{:.4}",
                                (1.0 - cl - cr).max(0.05),
                                (1.0 - ct - cb).max(0.05),
                                cl,
                                ct
                            ));
                        }

                        // Scale to fit canvas then apply user scale
                        let sx = clip.transform.scale_x.clamp(0.05, 6.0);
                        let sy = clip.transform.scale_y.clamp(0.05, 6.0);
                        let target_w = ((w as f64 * sx).round() as u32).max(16) & !1;
                        let target_h = ((h as f64 * sy).round() as u32).max(16) & !1;
                        chain.push(format!(
                            "scale={target_w}:{target_h}:force_original_aspect_ratio=decrease"
                        ));

                        if clip.transform.flip_h {
                            chain.push("hflip".into());
                        }
                        if clip.transform.flip_v {
                            chain.push("vflip".into());
                        }

                        // Color grading & LUTs
                        push_color_filters(&mut chain, &clip.color);

                        // Visual effects
                        push_effect_filters(&mut chain, &clip.effects);

                        chain.push("format=rgba".into());

                        // Chroma key
                        if clip.chroma_key.enabled {
                            let hex = clip.chroma_key.color.trim_start_matches('#');
                            let col = if hex.len() == 6 { hex } else { "00b140" };
                            let sim = clip.chroma_key.similarity.clamp(0.01, 1.0);
                            let blend = clip.chroma_key.smoothness.clamp(0.0, 1.0);
                            chain.push(format!("chromakey=color=0x{col}:similarity={sim:.3}:blend={blend:.3}"));
                        }

                        // Rotation
                        if clip.transform.rotation.abs() > 0.05 {
                            let rad = clip.transform.rotation.to_radians();
                            chain.push(format!(
                                "rotate={rad:.5}:fillcolor=0x00000000:ow=rotw({rad:.5}):oh=roth({rad:.5})"
                            ));
                        }

                        // Opacity
                        let opacity = clip.transform.opacity.clamp(0.0, 1.0);
                        if (opacity - 1.0).abs() > 0.005 {
                            chain.push(format!("colorchannelmixer=aa={opacity:.3}"));
                        }

                        // Transitions in/out via alpha fade
                        if let Some(tr) = &clip.transition_in {
                            let td = tr.duration.min(clip.duration * 0.5).max(0.05);
                            chain.push(format!("fade=t=in:st=0:d={td:.3}:alpha=1"));
                        }
                        if let Some(tr) = &clip.transition_out {
                            let td = tr.duration.min(clip.duration * 0.5).max(0.05);
                            let st = (clip.duration - td).max(0.0);
                            chain.push(format!("fade=t=out:st={st:.3}:d={td:.3}:alpha=1"));
                        }

                        // Shift clip PTS to timeline start
                        chain.push(format!("setpts=PTS+{:.3}/TB", clip.start));

                        filter_parts.push(format!("[{in_idx}:v]{}[{label_in}]", chain.join(",")));

                        let next_v = format!("vcomp{clip_counter}");
                        let ox = format!("(W-w)/2+({:.2})", clip.transform.x * w as f64);
                        let oy = format!("(H-h)/2+({:.2})", clip.transform.y * h as f64);
                        filter_parts.push(format!(
                            "[{current_v}][{label_in}]overlay=x='{ox}':y='{oy}':enable='between(t,{:.3},{:.3})':eof_action=pass[{next_v}]",
                            clip.start,
                            clip.end()
                        ));
                        current_v = next_v;
                    }
                    ClipKind::Adjustment => {
                        if !clip.color.is_identity() || !clip.effects.is_empty() {
                            let mut adj_chain = Vec::new();
                            push_color_filters(&mut adj_chain, &clip.color);
                            push_effect_filters(&mut adj_chain, &clip.effects);
                            if !adj_chain.is_empty() {
                                let split_a = format!("vadj_a{clip_counter}");
                                let split_b = format!("vadj_b{clip_counter}");
                                let graded = format!("vadj_g{clip_counter}");
                                let next_v = format!("vcomp{clip_counter}");
                                filter_parts.push(format!(
                                    "[{current_v}]split=2[{split_a}][{split_b}]"
                                ));
                                filter_parts.push(format!(
                                    "[{split_b}]{}[{graded}]",
                                    adj_chain.join(",")
                                ));
                                filter_parts.push(format!(
                                    "[{split_a}][{graded}]overlay=enable='between(t,{:.3},{:.3})'[{next_v}]",
                                    clip.start,
                                    clip.end()
                                ));
                                current_v = next_v;
                            }
                        }
                    }
                    ClipKind::Text => {
                        if let Some(tc) = &clip.text {
                            let next_v = format!("vcomp{clip_counter}");
                            let dt = build_drawtext_filter(clip, tc, w, h);
                            filter_parts.push(format!("[{current_v}]{dt}[{next_v}]"));
                            current_v = next_v;
                        }
                    }
                    ClipKind::Sticker => {
                        if let Some(sc) = &clip.sticker {
                            let next_v = format!("vcomp{clip_counter}");
                            let df = build_sticker_filter(clip, sc, w, h);
                            filter_parts.push(format!("[{current_v}]{df}[{next_v}]"));
                            current_v = next_v;
                        }
                    }
                    ClipKind::Audio => {}
                }
            }
        }

        // Final video formatting
        let final_v = "vout";
        if settings.codec == "gif" || settings.format == "gif" {
            filter_parts.push(format!(
                "[{current_v}]fps={:.2},split[g0][g1];[g0]palettegen=stats_mode=diff[pal];[g1][pal]paletteuse=dither=bayer[{final_v}]",
                fps.min(20.0)
            ));
        } else if settings.hw_accel == "vaapi" {
            filter_parts.push(format!(
                "[{current_v}]format=nv12,hwupload[{final_v}]"
            ));
        } else {
            filter_parts.push(format!("[{current_v}]format=yuv420p[{final_v}]"));
        }
    }

    // Audio tracks & clips
    let any_solo = project
        .tracks
        .iter()
        .any(|t| t.solo && matches!(t.kind, TrackKind::Audio | TrackKind::Video | TrackKind::Overlay));
    let mut audio_labels: Vec<String> = Vec::new();
    let mut a_idx = 0_usize;

    if settings.format != "gif" && settings.codec != "gif" {
        for track in &project.tracks {
            if track.muted || (any_solo && !track.solo) {
                continue;
            }
            for clip in &track.clips {
                if clip.disabled || clip.audio.muted || clip.audio.volume <= 0.001 {
                    continue;
                }
                if !matches!(clip.kind, ClipKind::Audio | ClipKind::Video) {
                    continue;
                }
                let Some(mid) = &clip.media_id else { continue };
                let Some(asset) = project.find_media(mid) else {
                    continue;
                };
                if !asset.has_audio {
                    continue;
                }
                let Some(&in_idx) = media_input_index.get(mid) else {
                    continue;
                };

                a_idx += 1;
                let label = format!("ac{a_idx}");
                let mut achain: Vec<String> = Vec::new();
                let eff_speed = clip.speed_curve.effective_average_multiplier(clip.speed);
                let s_in = clip.source_in.max(0.0);
                let s_out = (s_in + clip.duration * eff_speed).max(s_in + 0.05);

                achain.push(format!("atrim=start={s_in:.3}:end={s_out:.3}"));
                achain.push("asetpts=PTS-STARTPTS".into());

                if clip.reversed {
                    achain.push("areverse".into());
                }

                // Chain atempo filters since each supports [0.5, 2.0]
                if (eff_speed - 1.0).abs() > 0.01 {
                    let mut rem = eff_speed;
                    while rem > 2.0 {
                        achain.push("atempo=2.0".into());
                        rem /= 2.0;
                    }
                    while rem < 0.5 {
                        achain.push("atempo=0.5".into());
                        rem /= 0.5;
                    }
                    achain.push(format!("atempo={rem:.4}"));
                }

                // Denoise
                if clip.audio.denoise > 0.05 {
                    let nr = (clip.audio.denoise * 24.0).clamp(1.0, 24.0);
                    achain.push(format!("afftdn=nr={nr:.1}"));
                }

                // 3-band EQ
                if clip.audio.eq_low.abs() > 0.2 {
                    achain.push(format!("bass=g={:.1}", clip.audio.eq_low.clamp(-12.0, 12.0)));
                }
                if clip.audio.eq_mid.abs() > 0.2 {
                    achain.push(format!(
                        "equalizer=f=1200:t=q:w=1.0:g={:.1}",
                        clip.audio.eq_mid.clamp(-12.0, 12.0)
                    ));
                }
                if clip.audio.eq_high.abs() > 0.2 {
                    achain.push(format!(
                        "treble=g={:.1}",
                        clip.audio.eq_high.clamp(-12.0, 12.0)
                    ));
                }

                // Voice FX
                match clip.audio.voice_fx {
                    VoiceFx::None => {}
                    VoiceFx::StudioWarm => achain.push("bass=g=3,acompressor=threshold=-18dB:ratio=3".into()),
                    VoiceFx::Radio => achain.push("highpass=f=350,lowpass=f=3200".into()),
                    VoiceFx::Echo => achain.push("aecho=0.8:0.7:180:0.35".into()),
                    VoiceFx::Deep => achain.push("asetrate=44100*0.84,aresample=44100,atempo=1.19".into()),
                    VoiceFx::High => achain.push("asetrate=44100*1.2,aresample=44100,atempo=0.833".into()),
                }

                // Loudness normalization
                if clip.audio.normalize_lufs {
                    achain.push("loudnorm=I=-14:TP=-1.5:LRA=11".into());
                }

                // Volume
                if (clip.audio.volume - 1.0).abs() > 0.01 {
                    achain.push(format!("volume={:.3}", clip.audio.volume.clamp(0.0, 3.0)));
                }

                // Audio fades
                if clip.audio.fade_in > 0.02 {
                    let fi = clip.audio.fade_in.min(clip.duration * 0.5);
                    achain.push(format!("afade=t=in:st=0:d={fi:.3}"));
                }
                if clip.audio.fade_out > 0.02 {
                    let fo = clip.audio.fade_out.min(clip.duration * 0.5);
                    let st = (clip.duration - fo).max(0.0);
                    achain.push(format!("afade=t=out:st={st:.3}:d={fo:.3}"));
                }

                // Stereo pan & delay to timeline position
                achain.push("aformat=channel_layouts=stereo:sample_rates=48000".into());
                if clip.audio.pan.abs() > 0.02 {
                    let p = clip.audio.pan.clamp(-1.0, 1.0);
                    let l = (1.0 - p.max(0.0)).clamp(0.0, 1.0);
                    let r = (1.0 + p.min(0.0)).clamp(0.0, 1.0);
                    achain.push(format!("pan=stereo|c0={l:.2}*c0|c1={r:.2}*c1"));
                }
                let delay_ms = (clip.start.max(0.0) * 1000.0).round() as u64;
                if delay_ms > 0 {
                    achain.push(format!("adelay={delay_ms}|{delay_ms}"));
                }

                filter_parts.push(format!("[{in_idx}:a]{}[{label}]", achain.join(",")));
                audio_labels.push(label);
            }
        }
    }

    let has_audio_out = !audio_labels.is_empty();
    if has_audio_out {
        if audio_labels.len() == 1 {
            filter_parts.push(format!(
                "[{}]apad=whole_dur={total_dur:.3},atrim=0:{total_dur:.3}[aout]",
                audio_labels[0]
            ));
        } else {
            let joined = audio_labels
                .iter()
                .map(|l| format!("[{l}]"))
                .collect::<String>();
            filter_parts.push(format!(
                "{joined}amix=inputs={}:duration=longest:normalize=0,apad=whole_dur={total_dur:.3},atrim=0:{total_dur:.3}[aout]",
                audio_labels.len()
            ));
        }
    } else if audio_only {
        filter_parts.push(format!(
            "anullsrc=r=48000:cl=stereo,atrim=0:{total_dur:.3}[aout]"
        ));
    }

    if !filter_parts.is_empty() {
        args.extend(["-filter_complex".into(), filter_parts.join(";")]);
    }

    if !audio_only {
        args.extend(["-map".into(), "[vout]".into()]);
    }
    if has_audio_out || audio_only {
        args.extend(["-map".into(), "[aout]".into()]);
    }

    // Video encoding flags
    if !audio_only {
        match settings.codec.as_str() {
            "gif" => {}
            "libx265" | "hevc" => {
                if settings.hw_accel == "vaapi" {
                    args.extend(["-c:v".into(), "hevc_vaapi".into()]);
                } else if settings.hw_accel == "nvenc" {
                    args.extend(["-c:v".into(), "hevc_nvenc".into()]);
                } else {
                    args.extend([
                        "-c:v".into(),
                        "libx265".into(),
                        "-crf".into(),
                        settings.crf.clamp(12, 36).to_string(),
                        "-preset".into(),
                        "medium".into(),
                    ]);
                }
            }
            "libvpx-vp9" | "vp9" => {
                args.extend([
                    "-c:v".into(),
                    "libvpx-vp9".into(),
                    "-crf".into(),
                    settings.crf.clamp(16, 42).to_string(),
                    "-b:v".into(),
                    "0".into(),
                ]);
            }
            "libsvtav1" | "av1" => {
                args.extend([
                    "-c:v".into(),
                    "libsvtav1".into(),
                    "-crf".into(),
                    settings.crf.clamp(18, 45).to_string(),
                ]);
            }
            "prores" => {
                args.extend(["-c:v".into(), "prores_ks".into(), "-profile:v".into(), "3".into()]);
            }
            _ => {
                if settings.hw_accel == "vaapi" {
                    args.extend(["-c:v".into(), "h264_vaapi".into()]);
                } else if settings.hw_accel == "nvenc" {
                    args.extend(["-c:v".into(), "h264_nvenc".into()]);
                } else {
                    args.extend([
                        "-c:v".into(),
                        "libx264".into(),
                        "-crf".into(),
                        settings.crf.clamp(12, 36).to_string(),
                        "-preset".into(),
                        "medium".into(),
                        "-movflags".into(),
                        "+faststart".into(),
                    ]);
                }
            }
        }
    }

    // Audio encoding flags
    if has_audio_out || audio_only {
        match settings.format.as_str() {
            "webm" => args.extend(["-c:a".into(), "libopus".into(), "-b:a".into(), settings.audio_bitrate.clone()]),
            "wav" => args.extend(["-c:a".into(), "pcm_s16le".into()]),
            "flac" => args.extend(["-c:a".into(), "flac".into()]),
            "mp3" => args.extend(["-c:a".into(), "libmp3lame".into(), "-b:a".into(), settings.audio_bitrate.clone()]),
            _ => args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), settings.audio_bitrate.clone()]),
        }
    }

    args.extend(["-t".into(), format!("{total_dur:.3}")]);
    args.push(settings.output_path.clone());
    Ok(args)
}

fn push_color_filters(chain: &mut Vec<String>, c: &ColorGrade) {
    if let Some(lut) = &c.lut_path
        && Path::new(lut).exists() {
            let escaped = escape_ffmpeg_path(lut);
            chain.push(format!("lut3d=file='{escaped}'"));
        }
    let brightness = (c.brightness + c.exposure * 0.22).clamp(-1.0, 1.0);
    let contrast = c.contrast.clamp(0.1, 3.0);
    let saturation = (c.saturation + c.vibrance * 0.35).clamp(0.0, 3.0);
    let gamma = c.gamma.clamp(0.2, 3.0);
    if brightness.abs() > 0.005
        || (contrast - 1.0).abs() > 0.005
        || (saturation - 1.0).abs() > 0.005
        || (gamma - 1.0).abs() > 0.005
    {
        chain.push(format!(
            "eq=brightness={brightness:.3}:contrast={contrast:.3}:saturation={saturation:.3}:gamma={gamma:.3}"
        ));
    }
    if c.temperature.abs() > 0.01
        || c.tint.abs() > 0.01
        || c.highlights.abs() > 0.01
        || c.shadows.abs() > 0.01
    {
        let rs = (c.shadows * 0.25 + c.temperature * 0.12).clamp(-0.6, 0.6);
        let bs = (c.shadows * 0.25 - c.temperature * 0.14).clamp(-0.6, 0.6);
        let gm = (c.tint * 0.22).clamp(-0.5, 0.5);
        let rh = (c.highlights * 0.25 + c.temperature * 0.18).clamp(-0.6, 0.6);
        let bh = (c.highlights * 0.25 - c.temperature * 0.16).clamp(-0.6, 0.6);
        chain.push(format!(
            "colorbalance=rs={rs:.3}:bs={bs:.3}:gm={gm:.3}:rh={rh:.3}:bh={bh:.3}"
        ));
    }
    if c.sharpen > 0.02 {
        let amt = (c.sharpen * 1.4).clamp(0.1, 2.8);
        chain.push(format!("unsharp=5:5:{amt:.2}:5:5:0.0"));
    }
    if c.vignette > 0.02 {
        let angle = (0.35 + c.vignette * 0.65).clamp(0.2, 1.2);
        chain.push(format!("vignette=angle={angle:.3}"));
    }
    if c.grain > 0.02 {
        let strength = (c.grain * 28.0).round() as u32;
        chain.push(format!("noise=alls={strength}:allf=t+u"));
    }
}

fn push_effect_filters(chain: &mut Vec<String>, effects: &[VideoEffect]) {
    for fx in effects.iter().filter(|e| e.enabled && e.intensity > 0.01) {
        let k = fx.intensity.clamp(0.0, 1.0);
        match fx.kind {
            EffectKind::Blur => {
                let sigma = (k * 18.0).max(0.5);
                chain.push(format!("gblur=sigma={sigma:.2}"));
            }
            EffectKind::MotionBlur => {
                let frames = (2 + (k * 5.0).round() as u32).clamp(2, 7);
                chain.push(format!("tmix=frames={frames}"));
            }
            EffectKind::ChromaticAberration => {
                let shift = (1 + (k * 10.0).round() as i32).clamp(1, 14);
                chain.push(format!("rgbashift=rh={shift}:bh=-{shift}"));
            }
            EffectKind::Glitch => {
                let shift = (2 + (k * 14.0).round() as i32).clamp(2, 18);
                let n = (k * 20.0).round() as u32;
                chain.push(format!("rgbashift=rh={shift}:bv=-{shift},noise=alls={n}:allf=t"));
            }
            EffectKind::Vhs => {
                let n = (8.0 + k * 24.0).round() as u32;
                chain.push(format!(
                    "eq=saturation=0.82:contrast=1.1,rgbashift=rh=3:bh=-3,noise=alls={n}:allf=t"
                ));
            }
            EffectKind::FilmGate => {
                chain.push("vignette=angle=0.75,noise=alls=10:allf=t".into());
            }
            EffectKind::Halation | EffectKind::Glow => {
                let b = (k * 0.12).clamp(0.02, 0.2);
                chain.push(format!("eq=brightness={b:.3}:contrast=1.08"));
            }
            EffectKind::Pixelate => {
                let factor = (4.0 + k * 24.0).round() as u32;
                chain.push(format!(
                    "scale=iw/{factor}:ih/{factor}:flags=neighbor,scale=iw*{factor}:ih*{factor}:flags=neighbor"
                ));
            }
            EffectKind::Mirror => {
                chain.push("hflip".into());
            }
            EffectKind::ZoomPulse | EffectKind::CameraShake => {
                // Subtle crop jitter / gentle breathing handled safely
                let amp = (k * 8.0).max(1.0);
                chain.push(format!(
                    "crop=iw-20:ih-20:10+{amp:.1}*sin(t*12):10+{amp:.1}*cos(t*9),scale=iw+20:ih+20"
                ));
            }
        }
    }
}

fn build_drawtext_filter(clip: &Clip, tc: &TextContent, w: u32, h: u32) -> String {
    let text = escape_drawtext(&tc.content);
    let font = escape_drawtext(&tc.font_family);
    let font_size = (tc.font_size * (h as f64 / 1080.0)).clamp(14.0, 280.0);
    let color = to_ffmpeg_color(&tc.color);
    let x_expr = match tc.align {
        TextAlign::Left => format!("w*0.08+({:.1})", clip.transform.x * w as f64),
        TextAlign::Right => format!("w*0.92-text_w+({:.1})", clip.transform.x * w as f64),
        TextAlign::Center => format!("(w-text_w)/2+({:.1})", clip.transform.x * w as f64),
    };
    let y_expr = format!("(h-text_h)/2+({:.1})", clip.transform.y * h as f64);

    let mut opts = vec![
        format!("text='{text}'"),
        format!("font='{font}'"),
        format!("fontsize={font_size:.1}"),
        format!("fontcolor={color}"),
        format!("x='{x_expr}'"),
        format!("y='{y_expr}'"),
        format!("enable='between(t,{:.3},{:.3})'", clip.start, clip.end()),
    ];

    if tc.stroke_width > 0.2 {
        opts.push(format!("borderw={:.1}", tc.stroke_width));
        opts.push(format!("bordercolor={}", to_ffmpeg_color(&tc.stroke_color)));
    }
    if tc.shadow_blur > 0.1 || tc.shadow_y.abs() > 0.1 {
        opts.push(format!("shadowx={:.1}", tc.shadow_x));
        opts.push(format!("shadowy={:.1}", tc.shadow_y));
        opts.push("shadowcolor=black@0.65".into());
    }
    if !tc.bg_color.trim().is_empty() {
        opts.push("box=1".into());
        opts.push(format!("boxcolor={}", to_ffmpeg_color(&tc.bg_color)));
        opts.push(format!("boxborderw={:.0}", tc.bg_padding.max(4.0)));
    }

    // Fade in/out alpha expression when animated
    if tc.animation_in != TextAnim::None || tc.animation_out != TextAnim::None {
        let d = tc.anim_duration.min(clip.duration * 0.45).max(0.08);
        let s = clip.start;
        let e = clip.end();
        let op = clip.transform.opacity.clamp(0.0, 1.0);
        opts.push(format!(
            "alpha='{op:.3}*if(lt(t,{s:.3}+{d:.3}),(t-{s:.3})/{d:.3},if(gt(t,{e:.3}-{d:.3}),({e:.3}-t)/{d:.3},1))'"
        ));
    }

    format!("drawtext={}", opts.join(":"))
}

fn build_sticker_filter(clip: &Clip, sc: &StickerContent, w: u32, h: u32) -> String {
    let col = to_ffmpeg_color(&sc.primary_color);
    let en = format!("between(t,{:.3},{:.3})", clip.start, clip.end());
    match sc.kind {
        StickerKind::Frame35mm => {
            let m = (h as f64 * 0.06).round() as u32;
            format!(
                "drawbox=x={m}:y={m}:w=iw-2*{m}:h=ih-2*{m}:color={col}@0.75:t=3:enable='{en}'"
            )
        }
        StickerKind::LowerThirdBar => {
            let bw = (w as f64 * 0.42).round() as u32;
            let bh = (h as f64 * 0.085).round() as u32;
            let bx = (w as f64 * 0.06).round() as u32;
            let by = (h as f64 * 0.78).round() as u32;
            format!("drawbox=x={bx}:y={by}:w={bw}:h={bh}:color={col}@0.88:t=fill:enable='{en}'")
        }
        StickerKind::ProgressBar => {
            let bh = (h as f64 * 0.012).max(6.0).round() as u32;
            format!("drawbox=x=0:y=ih-{bh}:w=iw:h={bh}:color={col}@0.9:t=fill:enable='{en}'")
        }
        _ => {
            let label = if sc.label.is_empty() {
                "● REC".to_string()
            } else {
                sc.label.clone()
            };
            let cx = ((0.5 + clip.transform.x) * w as f64).round() as i32;
            let cy = ((0.5 + clip.transform.y) * h as f64).round() as i32;
            format!(
                "drawtext=text='{}':fontsize=36:fontcolor={col}:x={cx}:y={cy}:box=1:boxcolor=black@0.55:boxborderw=10:enable='{en}'",
                escape_drawtext(&label)
            )
        }
    }
}

fn to_ffmpeg_color(c: &str) -> String {
    let trimmed = c.trim();
    if let Some(hex) = trimmed.strip_prefix('#') {
        if hex.len() == 6 {
            return format!("0x{hex}");
        }
        if hex.len() == 8 {
            let rgb = &hex[0..6];
            let alpha = u8::from_str_radix(&hex[6..8], 16).unwrap_or(255) as f64 / 255.0;
            return format!("0x{rgb}@{alpha:.2}");
        }
    }
    if trimmed.starts_with("rgba(") && trimmed.ends_with(')') {
        let inner = &trimmed[5..trimmed.len() - 1];
        let nums: Vec<&str> = inner.split(',').map(str::trim).collect();
        if nums.len() == 4 {
            let r: u8 = nums[0].parse().unwrap_or(0);
            let g: u8 = nums[1].parse().unwrap_or(0);
            let b: u8 = nums[2].parse().unwrap_or(0);
            let a: f64 = nums[3].parse().unwrap_or(1.0);
            return format!("0x{r:02x}{g:02x}{b:02x}@{a:.2}");
        }
    }
    "white".into()
}

fn escape_drawtext(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\'', "\\'")
        .replace(':', "\\:")
        .replace('%', "\\%")
        .replace('\n', "\\n")
}

fn escape_ffmpeg_path(s: &str) -> String {
    s.replace('\\', "/").replace(':', "\\:").replace('\'', "\\'")
}

/// Run FFmpeg export asynchronously and emit progress callbacks.
pub async fn run_export<F>(
    project: &Project,
    settings: &ExportSettings,
    job_id: &str,
    mut on_progress: F,
) -> Result<String>
where
    F: FnMut(ExportProgress) + Send,
{
    if let Some(parent) = Path::new(&settings.output_path).parent()
        && !parent.as_os_str().is_empty() {
            tokio::fs::create_dir_all(parent).await.ok();
        }
    let args = build_ffmpeg_args(project, settings)?;
    let total_us = (project.duration().max(0.5) * 1_000_000.0).max(1.0);

    let mut child = Command::new("ffmpeg")
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("Failed to spawn ffmpeg process")?;

    let stdout = child.stdout.take().context("Missing ffmpeg stdout")?;
    let stderr = child.stderr.take().context("Missing ffmpeg stderr")?;

    let stderr_handle = tokio::spawn(async move {
        let mut reader = BufReader::new(stderr).lines();
        let mut buf = String::new();
        while let Ok(Some(line)) = reader.next_line().await {
            buf.push_str(&line);
            buf.push('\n');
        }
        buf
    });

    let mut reader = BufReader::new(stdout).lines();
    let mut speed = String::from("1.0x");
    let mut progress = 0.0_f64;

    while let Ok(Some(line)) = reader.next_line().await {
        if let Some(us_str) = line.strip_prefix("out_time_us=") {
            if let Ok(us) = us_str.trim().parse::<f64>() {
                progress = (us / total_us).clamp(0.0, 0.99);
            }
        } else if let Some(sp) = line.strip_prefix("speed=") {
            speed = sp.trim().to_string();
        } else if line.starts_with("progress=") {
            on_progress(ExportProgress {
                job_id: job_id.to_string(),
                status: "running".into(),
                progress,
                speed: speed.clone(),
                output_path: settings.output_path.clone(),
                error: None,
            });
        }
    }

    let status = child.wait().await?;
    let err_log = stderr_handle.await.unwrap_or_default();

    if !status.success() {
        let msg = err_log.trim().to_string();
        on_progress(ExportProgress {
            job_id: job_id.to_string(),
            status: "failed".into(),
            progress,
            speed,
            output_path: settings.output_path.clone(),
            error: Some(msg.clone()),
        });
        bail!("FFmpeg export failed: {msg}");
    }

    on_progress(ExportProgress {
        job_id: job_id.to_string(),
        status: "completed".into(),
        progress: 1.0,
        speed,
        output_path: settings.output_path.clone(),
        error: None,
    });

    Ok(settings.output_path.clone())
}
