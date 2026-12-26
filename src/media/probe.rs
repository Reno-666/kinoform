use crate::model::{MediaAsset, MediaKind};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use tokio::process::Command;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
struct FfprobeOutput {
    #[serde(default)]
    streams: Vec<FfprobeStream>,
    format: Option<FfprobeFormat>,
}

#[derive(Debug, Deserialize)]
struct FfprobeStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    r_frame_rate: Option<String>,
    avg_frame_rate: Option<String>,
    duration: Option<String>,
    channels: Option<u32>,
    sample_rate: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FfprobeFormat {
    duration: Option<String>,
    size: Option<String>,
}

fn parse_fraction(s: &str) -> f64 {
    if let Some((a, b)) = s.split_once('/') {
        let num: f64 = a.parse().unwrap_or(0.0);
        let den: f64 = b.parse().unwrap_or(1.0);
        if den > 0.0 { num / den } else { 0.0 }
    } else {
        s.parse().unwrap_or(0.0)
    }
}

fn is_image_ext(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "webp" | "bmp" | "tiff" | "tif" | "svg" | "avif")
    )
}

pub async fn probe_media(path: &Path, cache_dir: &Path) -> Result<MediaAsset> {
    if !path.exists() {
        bail!("Media file does not exist: {}", path.display());
    }
    let abs_path = tokio::fs::canonicalize(path)
        .await
        .unwrap_or_else(|_| path.to_path_buf());
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(&abs_path)
        .output()
        .await
        .context("Failed to execute ffprobe (is FFmpeg installed?)")?;

    if !output.status.success() {
        bail!(
            "ffprobe failed on {}: {}",
            abs_path.display(),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let parsed: FfprobeOutput =
        serde_json::from_slice(&output.stdout).context("Failed to parse ffprobe JSON")?;

    let video_stream = parsed
        .streams
        .iter()
        .find(|s| s.codec_type.as_deref() == Some("video"));
    let audio_stream = parsed
        .streams
        .iter()
        .find(|s| s.codec_type.as_deref() == Some("audio"));

    let image_ext = is_image_ext(&abs_path);
    let kind = if image_ext {
        MediaKind::Image
    } else if video_stream.is_some() {
        MediaKind::Video
    } else if audio_stream.is_some() {
        MediaKind::Audio
    } else {
        bail!("Unsupported or unreadable media file: {}", abs_path.display());
    };

    let format_dur = parsed
        .format
        .as_ref()
        .and_then(|f| f.duration.as_deref())
        .and_then(|d| d.parse::<f64>().ok())
        .unwrap_or(0.0);

    let stream_dur = video_stream
        .and_then(|s| s.duration.as_deref())
        .or_else(|| audio_stream.and_then(|s| s.duration.as_deref()))
        .and_then(|d| d.parse::<f64>().ok())
        .unwrap_or(0.0);

    let duration = if kind == MediaKind::Image {
        4.0
    } else {
        format_dur.max(stream_dur).max(0.1)
    };

    let (width, height, fps, codec) = if let Some(vs) = video_stream {
        let rate_str = vs
            .avg_frame_rate
            .as_deref()
            .filter(|r| *r != "0/0")
            .or(vs.r_frame_rate.as_deref())
            .unwrap_or("30/1");
        let fps = parse_fraction(rate_str);
        (
            vs.width.unwrap_or(0),
            vs.height.unwrap_or(0),
            if fps > 0.5 && fps < 240.0 { fps } else { 30.0 },
            vs.codec_name.clone().unwrap_or_default(),
        )
    } else {
        let codec = audio_stream
            .and_then(|a| a.codec_name.clone())
            .unwrap_or_default();
        (0, 0, 0.0, codec)
    };

    let has_audio = audio_stream.is_some();
    let audio_channels = audio_stream.and_then(|a| a.channels).unwrap_or(0);
    let sample_rate = audio_stream
        .and_then(|a| a.sample_rate.as_deref())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let size_bytes = parsed
        .format
        .as_ref()
        .and_then(|f| f.size.as_deref())
        .and_then(|s| s.parse().ok())
        .or_else(|| std::fs::metadata(&abs_path).ok().map(|m| m.len()))
        .unwrap_or(0);

    let id = Uuid::new_v4().to_string();
    let name = abs_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("media")
        .to_string();

    tokio::fs::create_dir_all(cache_dir).await.ok();

    let thumbnail_url = if matches!(kind, MediaKind::Video | MediaKind::Image) {
        let thumb_file = cache_dir.join(format!("thumb_{id}.jpg"));
        let seek_t = if kind == MediaKind::Video {
            (duration * 0.15).min(2.0)
        } else {
            0.0
        };
        if generate_thumbnail(&abs_path, &thumb_file, seek_t)
            .await
            .is_ok()
        {
            Some(format!("/api/cache/thumb_{id}.jpg"))
        } else {
            None
        }
    } else {
        None
    };

    let waveform = if has_audio {
        extract_waveform(&abs_path, 180).await.unwrap_or_default()
    } else {
        Vec::new()
    };

    Ok(MediaAsset {
        id,
        name,
        path: abs_path.to_string_lossy().into_owned(),
        kind,
        duration,
        width,
        height,
        fps,
        has_audio,
        audio_channels,
        sample_rate,
        size_bytes,
        codec,
        waveform,
        thumbnail_url,
    })
}

pub async fn generate_thumbnail(input: &Path, output: &Path, time_secs: f64) -> Result<()> {
    let status = Command::new("ffmpeg")
        .args(["-y", "-hide_banner", "-loglevel", "error"])
        .args(["-ss", &format!("{time_secs:.3}")])
        .arg("-i")
        .arg(input)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale=320:-2:force_original_aspect_ratio=decrease",
            "-q:v",
            "5",
        ])
        .arg(output)
        .status()
        .await?;
    if !status.success() {
        bail!("Failed to generate thumbnail");
    }
    Ok(())
}

pub async fn extract_frame_png(input: &Path, time_secs: f64, max_width: u32) -> Result<Vec<u8>> {
    let vf = format!("scale={max_width}:-2:force_original_aspect_ratio=decrease");
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error"])
        .args(["-ss", &format!("{:.3}", time_secs.max(0.0))])
        .arg("-i")
        .arg(input)
        .args(["-frames:v", "1", "-vf", &vf, "-f", "image2pipe", "-vcodec", "png", "pipe:1"])
        .output()
        .await?;
    if !out.status.success() || out.stdout.is_empty() {
        bail!(
            "Failed to extract frame: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(out.stdout)
}

pub async fn extract_waveform(input: &Path, buckets: usize) -> Result<Vec<f32>> {
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(input)
        .args(["-vn", "-ac", "1", "-ar", "4000", "-f", "f32le", "pipe:1"])
        .output()
        .await?;
    if !out.status.success() || out.stdout.len() < 4 {
        return Ok(Vec::new());
    }
    let samples: Vec<f32> = out
        .stdout
        .as_chunks::<4>().0.iter()
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]).abs())
        .collect();
    if samples.is_empty() {
        return Ok(Vec::new());
    }
    let bucket_count = buckets.clamp(16, 512);
    let step = (samples.len() as f64 / bucket_count as f64).max(1.0);
    let mut peaks = Vec::with_capacity(bucket_count);
    let mut max_peak = 0.001_f32;
    for i in 0..bucket_count {
        let s = (i as f64 * step) as usize;
        let e = (((i + 1) as f64 * step) as usize).min(samples.len());
        let p = samples[s..e.max(s + 1)]
            .iter()
            .copied()
            .fold(0.0_f32, f32::max);
        max_peak = max_peak.max(p);
        peaks.push(p);
    }
    for p in &mut peaks {
        *p = (*p / max_peak).clamp(0.02, 1.0);
    }
    Ok(peaks)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SilenceInterval {
    pub start: f64,
    pub end: f64,
    pub duration: f64,
}

pub async fn detect_silences(
    input: &Path,
    noise_db: f64,
    min_duration: f64,
) -> Result<Vec<SilenceInterval>> {
    let filter = format!("silencedetect=noise={noise_db:.1}dB:d={min_duration:.2}");
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-i"])
        .arg(input)
        .args(["-af", &filter, "-f", "null", "-"])
        .output()
        .await?;

    let stderr = String::from_utf8_lossy(&out.stderr);
    let mut intervals = Vec::new();
    let mut current_start: Option<f64> = None;
    for line in stderr.lines() {
        if let Some(rest) = line.split("silence_start:").nth(1) {
            if let Some(val) = rest.split_whitespace().next().and_then(|s| s.parse().ok()) {
                current_start = Some(val);
            }
        } else if let Some(rest) = line.split("silence_end:").nth(1)
            && let Some(end_val) = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<f64>().ok())
            {
                let start_val = current_start.take().unwrap_or(0.0);
                if end_val > start_val {
                    intervals.push(SilenceInterval {
                        start: start_val,
                        end: end_val,
                        duration: end_val - start_val,
                    });
                }
            }
    }
    Ok(intervals)
}

/// Detect rhythmic audio onsets (beats) using short-window RMS energy flux.
pub async fn detect_beats(input: &Path, sensitivity: f64) -> Result<Vec<f64>> {
    let sample_rate = 8000_usize;
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(input)
        .args([
            "-vn",
            "-ac",
            "1",
            "-ar",
            &sample_rate.to_string(),
            "-f",
            "f32le",
            "pipe:1",
        ])
        .output()
        .await?;
    if !out.status.success() || out.stdout.len() < 400 {
        return Ok(Vec::new());
    }
    let samples: Vec<f32> = out
        .stdout
        .as_chunks::<4>().0.iter()
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();

    let hop = sample_rate / 40; // 25ms windows
    let energies: Vec<f64> = samples
        .chunks(hop)
        .map(|chunk| {
            let sum_sq: f64 = chunk.iter().map(|&x| (x as f64) * (x as f64)).sum();
            (sum_sq / chunk.len().max(1) as f64).sqrt()
        })
        .collect();

    if energies.len() < 8 {
        return Ok(Vec::new());
    }

    let mut flux = vec![0.0_f64; energies.len()];
    for i in 1..energies.len() {
        flux[i] = (energies[i] - energies[i - 1]).max(0.0);
    }

    // Threshold multiplier controlled by sensitivity (0.1 = strict, 1.0 = dense)
    let sens = sensitivity.clamp(0.1, 1.0);
    let mult = 2.4 - sens * 1.1;
    let win = 16_usize; // ~400ms local average
    let min_gap = 0.28_f64;
    let mut beats = Vec::new();
    let mut last_beat = -1.0_f64;

    for i in 2..flux.len().saturating_sub(1) {
        let lo = i.saturating_sub(win);
        let hi = (i + win).min(flux.len());
        let avg = flux[lo..hi].iter().sum::<f64>() / (hi - lo).max(1) as f64;
        let is_local_max = flux[i] >= flux[i - 1] && flux[i] > flux[i + 1];
        if is_local_max && flux[i] > avg * mult && flux[i] > 0.015 {
            let t = i as f64 * (hop as f64 / sample_rate as f64);
            if t - last_beat >= min_gap {
                beats.push((t * 1000.0).round() / 1000.0);
                last_beat = t;
            }
        }
    }
    Ok(beats)
}

/// Optional local transcription bridge using whisper / whisper-cli if installed on PATH.
pub async fn transcribe_to_srt(input: &Path, language: Option<&str>) -> Result<String> {
    let tmp_dir = std::env::temp_dir().join(format!("kinoform_srt_{}", Uuid::new_v4()));
    tokio::fs::create_dir_all(&tmp_dir).await?;

    let mut cmd = Command::new("whisper");
    cmd.arg(input)
        .args(["--output_format", "srt", "--output_dir"])
        .arg(&tmp_dir);
    if let Some(lang) = language.filter(|l| !l.trim().is_empty()) {
        cmd.args(["--language", lang]);
    }
    let res = cmd.output().await;
    match res {
        Ok(out) if out.status.success() => {
            let stem = input
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("output");
            let srt_path: PathBuf = tmp_dir.join(format!("{stem}.srt"));
            let content = tokio::fs::read_to_string(&srt_path)
                .await
                .context("Whisper finished but SRT file was not created")?;
            tokio::fs::remove_dir_all(&tmp_dir).await.ok();
            Ok(content)
        }
        Ok(out) => {
            tokio::fs::remove_dir_all(&tmp_dir).await.ok();
            bail!(
                "whisper CLI returned error: {}",
                String::from_utf8_lossy(&out.stderr)
            )
        }
        Err(_) => {
            tokio::fs::remove_dir_all(&tmp_dir).await.ok();
            bail!(
                "Local `whisper` CLI not found on PATH. Install openai-whisper or use the MCP tool `import_subtitles_srt` to let your AI assistant generate synced subtitles."
            )
        }
    }
}
