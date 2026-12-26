use crate::model::project::*;
use anyhow::{Result, bail};
use uuid::Uuid;

const MAX_HISTORY: usize = 100;

#[derive(Debug, Clone)]
pub struct ProjectSession {
    pub project: Project,
    undo_stack: Vec<Project>,
    redo_stack: Vec<Project>,
    pub dirty: bool,
}

impl Default for ProjectSession {
    fn default() -> Self {
        Self::new(Project::default())
    }
}

impl ProjectSession {
    pub fn new(project: Project) -> Self {
        Self {
            project,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            dirty: false,
        }
    }

    pub fn push_undo(&mut self) {
        self.undo_stack.push(self.project.clone());
        if self.undo_stack.len() > MAX_HISTORY {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.dirty = true;
        self.project.touch();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.project.clone());
            self.project = prev;
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.project.clone());
            self.project = next;
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn set_canvas(&mut self, width: u32, height: u32, fps: f64, background: Option<String>) {
        self.push_undo();
        self.project.canvas.width = width.clamp(128, 7680);
        self.project.canvas.height = height.clamp(128, 4320);
        self.project.canvas.fps = fps.clamp(12.0, 120.0);
        self.project.canvas.aspect_label =
            aspect_label_for(self.project.canvas.width, self.project.canvas.height);
        if let Some(bg) = background {
            self.project.canvas.background = bg;
        }
    }

    pub fn add_track(&mut self, name: String, kind: TrackKind) -> Track {
        self.push_undo();
        let track = Track::new(name, kind);
        // Video/overlay/text/effect above, audio at bottom
        match kind {
            TrackKind::Audio => self.project.tracks.push(track.clone()),
            _ => {
                let pos = self
                    .project
                    .tracks
                    .iter()
                    .position(|t| t.kind == TrackKind::Audio)
                    .unwrap_or(self.project.tracks.len());
                self.project.tracks.insert(pos, track.clone());
            }
        }
        track
    }

    pub fn remove_track(&mut self, track_id: &str) -> Result<()> {
        if self.project.tracks.len() <= 1 {
            bail!("Cannot remove the last remaining track");
        }
        let idx = self
            .project
            .tracks
            .iter()
            .position(|t| t.id == track_id)
            .ok_or_else(|| anyhow::anyhow!("Track not found: {track_id}"))?;
        self.push_undo();
        self.project.tracks.remove(idx);
        Ok(())
    }

    pub fn add_clip_to_track(&mut self, track_id: Option<&str>, clip: Clip) -> Result<Clip> {
        let target_id = match track_id {
            Some(id) => id.to_string(),
            None => self.default_track_id_for(clip.kind),
        };
        let track_idx = self
            .project
            .tracks
            .iter()
            .position(|t| t.id == target_id)
            .ok_or_else(|| anyhow::anyhow!("Track not found: {target_id}"))?;
        self.push_undo();
        self.project.tracks[track_idx].clips.push(clip.clone());
        self.project.tracks[track_idx]
            .clips
            .sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(clip)
    }

    fn default_track_id_for(&mut self, kind: ClipKind) -> String {
        let desired = match kind {
            ClipKind::Video | ClipKind::Image => TrackKind::Video,
            ClipKind::Audio => TrackKind::Audio,
            ClipKind::Text | ClipKind::Sticker => TrackKind::Text,
            ClipKind::Adjustment => TrackKind::Effect,
        };
        if let Some(t) = self.project.tracks.iter().find(|t| t.kind == desired) {
            return t.id.clone();
        }
        let created = Track::new(format!("{desired:?}"), desired);
        let id = created.id.clone();
        self.project.tracks.push(created);
        id
    }

    pub fn split_clip(&mut self, clip_id: &str, at_time: f64) -> Result<(Clip, Clip)> {
        let mut found = None;
        for (ti, track) in self.project.tracks.iter().enumerate() {
            if let Some(ci) = track.clips.iter().position(|c| c.id == clip_id) {
                found = Some((ti, ci));
                break;
            }
        }
        let (ti, ci) = found.ok_or_else(|| anyhow::anyhow!("Clip not found: {clip_id}"))?;
        let orig = self.project.tracks[ti].clips[ci].clone();
        let min_margin = 0.05;
        if at_time <= orig.start + min_margin || at_time >= orig.end() - min_margin {
            bail!(
                "Split time {at_time:.3}s must be strictly inside clip [{:.3}s, {:.3}s]",
                orig.start,
                orig.end()
            );
        }

        self.push_undo();
        let left_dur = at_time - orig.start;
        let right_dur = orig.duration - left_dur;
        let src_delta = left_dur * orig.speed;

        let mut left = orig.clone();
        left.duration = left_dur;
        left.source_out = orig.source_in + src_delta;
        left.transition_out = None;
        left.keyframes.retain(|k| k.time <= left_dur + 1e-4);

        let mut right = orig.clone();
        right.id = Uuid::new_v4().to_string();
        right.start = at_time;
        right.duration = right_dur;
        right.source_in = orig.source_in + src_delta;
        right.transition_in = None;
        right.keyframes = orig
            .keyframes
            .into_iter()
            .filter(|k| k.time >= left_dur - 1e-4)
            .map(|mut k| {
                k.id = Uuid::new_v4().to_string();
                k.time = (k.time - left_dur).max(0.0);
                k
            })
            .collect();

        let track = &mut self.project.tracks[ti];
        track.clips[ci] = left.clone();
        track.clips.insert(ci + 1, right.clone());
        Ok((left, right))
    }

    pub fn trim_clip(
        &mut self,
        clip_id: &str,
        new_start: Option<f64>,
        new_duration: Option<f64>,
        new_source_in: Option<f64>,
    ) -> Result<Clip> {
        let exists = self.project.find_clip(clip_id).is_some();
        if !exists {
            bail!("Clip not found: {clip_id}");
        }
        self.push_undo();
        let clip = self
            .project
            .find_clip_mut(clip_id)
            .ok_or_else(|| anyhow::anyhow!("Clip disappeared"))?;
        if let Some(s) = new_start {
            let s = s.max(0.0);
            let delta = s - clip.start;
            clip.start = s;
            if new_source_in.is_none() {
                clip.source_in = (clip.source_in + delta * clip.speed).max(0.0);
            }
        }
        if let Some(si) = new_source_in {
            clip.source_in = si.max(0.0);
        }
        if let Some(d) = new_duration {
            clip.duration = d.max(0.08);
        }
        clip.source_out = clip.source_in + clip.duration * clip.speed;
        Ok(clip.clone())
    }

    pub fn move_clip(
        &mut self,
        clip_id: &str,
        new_start: f64,
        target_track_id: Option<&str>,
    ) -> Result<Clip> {
        let mut src_pos = None;
        for (ti, track) in self.project.tracks.iter().enumerate() {
            if let Some(ci) = track.clips.iter().position(|c| c.id == clip_id) {
                src_pos = Some((ti, ci));
                break;
            }
        }
        let (src_ti, src_ci) =
            src_pos.ok_or_else(|| anyhow::anyhow!("Clip not found: {clip_id}"))?;
        let dst_ti = match target_track_id {
            Some(tid) => self
                .project
                .tracks
                .iter()
                .position(|t| t.id == tid)
                .ok_or_else(|| anyhow::anyhow!("Target track not found: {tid}"))?,
            None => src_ti,
        };
        self.push_undo();
        let mut clip = self.project.tracks[src_ti].clips.remove(src_ci);
        clip.start = new_start.max(0.0);
        let result = clip.clone();
        self.project.tracks[dst_ti].clips.push(clip);
        self.project.tracks[dst_ti]
            .clips
            .sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(result)
    }

    pub fn delete_clip(&mut self, clip_id: &str, ripple: bool) -> Result<()> {
        let mut found = None;
        for (ti, track) in self.project.tracks.iter().enumerate() {
            if let Some(ci) = track.clips.iter().position(|c| c.id == clip_id) {
                found = Some((ti, ci));
                break;
            }
        }
        let (ti, ci) = found.ok_or_else(|| anyhow::anyhow!("Clip not found: {clip_id}"))?;
        self.push_undo();
        let removed = self.project.tracks[ti].clips.remove(ci);
        if ripple {
            let gap = removed.duration;
            let after = removed.start;
            for clip in &mut self.project.tracks[ti].clips {
                if clip.start >= after {
                    clip.start = (clip.start - gap).max(0.0);
                }
            }
        }
        Ok(())
    }

    pub fn duplicate_clip(&mut self, clip_id: &str) -> Result<Clip> {
        let mut found = None;
        for (ti, track) in self.project.tracks.iter().enumerate() {
            if let Some(c) = track.clips.iter().find(|c| c.id == clip_id) {
                found = Some((ti, c.clone()));
                break;
            }
        }
        let (ti, mut copy) = found.ok_or_else(|| anyhow::anyhow!("Clip not found: {clip_id}"))?;
        self.push_undo();
        copy.id = Uuid::new_v4().to_string();
        copy.start = copy.end();
        copy.name = format!("{} (Copy)", copy.name);
        self.project.tracks[ti].clips.push(copy.clone());
        self.project.tracks[ti]
            .clips
            .sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(copy)
    }

    pub fn detach_audio(&mut self, clip_id: &str) -> Result<Clip> {
        let (_, orig) = self
            .project
            .find_clip(clip_id)
            .ok_or_else(|| anyhow::anyhow!("Clip not found: {clip_id}"))?;
        if orig.kind != ClipKind::Video {
            bail!("Only video clips can detach audio");
        }
        let mut audio_clip = orig.clone();
        audio_clip.id = Uuid::new_v4().to_string();
        audio_clip.name = format!("{} (Audio)", orig.name);
        audio_clip.kind = ClipKind::Audio;
        audio_clip.audio.muted = false;
        audio_clip.effects.clear();
        audio_clip.transition_in = None;
        audio_clip.transition_out = None;

        self.push_undo();
        if let Some(video_clip) = self.project.find_clip_mut(clip_id) {
            video_clip.audio.muted = true;
        }
        let audio_track_id = self
            .project
            .tracks
            .iter()
            .find(|t| t.kind == TrackKind::Audio)
            .map(|t| t.id.clone());
        let tid = match audio_track_id {
            Some(id) => id,
            None => {
                let t = Track::new("A1 · Detached", TrackKind::Audio);
                let id = t.id.clone();
                self.project.tracks.push(t);
                id
            }
        };
        if let Some(track) = self.project.tracks.iter_mut().find(|t| t.id == tid) {
            track.clips.push(audio_clip.clone());
            track.clips.sort_by(|a, b| a.start.total_cmp(&b.start));
        }
        Ok(audio_clip)
    }

    pub fn add_keyframe(
        &mut self,
        clip_id: &str,
        time: f64,
        property: KeyframeProp,
        value: f64,
        easing: Easing,
    ) -> Result<Keyframe> {
        if self.project.find_clip(clip_id).is_none() {
            bail!("Clip not found: {clip_id}");
        }
        self.push_undo();
        let clip = self
            .project
            .find_clip_mut(clip_id)
            .ok_or_else(|| anyhow::anyhow!("Clip not found"))?;
        let t = time.clamp(0.0, clip.duration);
        clip.keyframes
            .retain(|k| !(k.property == property && (k.time - t).abs() < 0.02));
        let kf = Keyframe {
            id: Uuid::new_v4().to_string(),
            time: t,
            property,
            value,
            easing,
        };
        clip.keyframes.push(kf.clone());
        clip.keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
        Ok(kf)
    }

    pub fn add_marker(
        &mut self,
        time: f64,
        label: String,
        color: Option<String>,
        kind: MarkerKind,
    ) -> Marker {
        self.push_undo();
        let marker = Marker {
            id: Uuid::new_v4().to_string(),
            time: time.max(0.0),
            label,
            color: color.unwrap_or_else(|| "#e08a3c".into()),
            kind,
        };
        self.project.markers.push(marker.clone());
        self.project
            .markers
            .sort_by(|a, b| a.time.total_cmp(&b.time));
        marker
    }

    pub fn cut_intervals_out(
        &mut self,
        clip_id: &str,
        remove_intervals: &[(f64, f64)],
        ripple: bool,
    ) -> Result<Vec<Clip>> {
        let mut found = None;
        for (ti, track) in self.project.tracks.iter().enumerate() {
            if let Some(ci) = track.clips.iter().position(|c| c.id == clip_id) {
                found = Some((ti, ci));
                break;
            }
        }
        let (ti, ci) = found.ok_or_else(|| anyhow::anyhow!("Clip not found: {clip_id}"))?;
        let orig = self.project.tracks[ti].clips[ci].clone();

        // Build kept segments relative to clip local time [0, orig.duration]
        let mut cuts: Vec<(f64, f64)> = remove_intervals
            .iter()
            .filter_map(|&(s, e)| {
                let s = s.clamp(0.0, orig.duration);
                let e = e.clamp(0.0, orig.duration);
                (e - s > 0.08).then_some((s, e))
            })
            .collect();
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut kept: Vec<(f64, f64)> = Vec::new();
        let mut cursor = 0.0;
        for (s, e) in cuts {
            if s > cursor + 0.05 {
                kept.push((cursor, s));
            }
            cursor = cursor.max(e);
        }
        if orig.duration > cursor + 0.05 {
            kept.push((cursor, orig.duration));
        }
        if kept.is_empty() {
            bail!("All segments would be removed by silence cut");
        }

        self.push_undo();
        let mut new_clips = Vec::new();
        let mut timeline_cursor = orig.start;
        for (seg_start, seg_end) in kept {
            let seg_dur = seg_end - seg_start;
            let mut seg = orig.clone();
            seg.id = Uuid::new_v4().to_string();
            seg.start = if ripple {
                timeline_cursor
            } else {
                orig.start + seg_start
            };
            seg.duration = seg_dur;
            seg.source_in = orig.source_in + seg_start * orig.speed;
            seg.source_out = seg.source_in + seg_dur * orig.speed;
            seg.transition_in = None;
            seg.transition_out = None;
            timeline_cursor += seg_dur;
            new_clips.push(seg);
        }

        let old_end = orig.end();
        let removed_total = orig.duration - (timeline_cursor - orig.start);
        let track = &mut self.project.tracks[ti];
        track.clips.remove(ci);
        if ripple && removed_total > 0.0 {
            for clip in &mut track.clips {
                if clip.start >= old_end - 1e-4 {
                    clip.start = (clip.start - removed_total).max(0.0);
                }
            }
        }
        for c in &new_clips {
            track.clips.push(c.clone());
        }
        track.clips.sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(new_clips)
    }

    pub fn import_srt(&mut self, srt_text: &str, track_id: Option<&str>) -> Result<Vec<Clip>> {
        let cues = parse_srt(srt_text);
        if cues.is_empty() {
            bail!("No valid subtitle cues found in SRT input");
        }
        let target_tid = match track_id {
            Some(id) => id.to_string(),
            None => self
                .project
                .tracks
                .iter()
                .find(|t| t.kind == TrackKind::Text)
                .map(|t| t.id.clone())
                .unwrap_or_else(|| self.add_track("T · Subtitles".into(), TrackKind::Text).id),
        };
        let ti = self
            .project
            .tracks
            .iter()
            .position(|t| t.id == target_tid)
            .ok_or_else(|| anyhow::anyhow!("Text track not found"))?;
        self.push_undo();
        let mut created = Vec::new();
        for cue in cues {
            let mut tc = TextContent {
                content: cue.text,
                font_family: "Adwaita Sans".into(),
                font_size: 46.0,
                font_weight: 600,
                bg_color: "rgba(13,12,11,0.72)".into(),
                bg_padding: 14.0,
                bg_radius: 6.0,
                animation_in: TextAnim::Fade,
                animation_out: TextAnim::Fade,
                anim_duration: 0.16,
                style_preset: "subtitle_cinema".into(),
                ..TextContent::default()
            };
            tc.shadow_blur = 6.0;
            let mut clip = Clip::new_text(tc, cue.start, (cue.end - cue.start).max(0.25));
            clip.transform.y = 0.36; // lower subtitle safe region
            self.project.tracks[ti].clips.push(clip.clone());
            created.push(clip);
        }
        self.project.tracks[ti]
            .clips
            .sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(created)
    }
}

#[derive(Debug, Clone)]
pub struct SrtCue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

pub fn parse_srt(input: &str) -> Vec<SrtCue> {
    let mut cues = Vec::new();
    let normalized = input.replace("\r\n", "\n");
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if lines.is_empty() {
            continue;
        }
        let arrow_idx = lines.iter().position(|l| l.contains("-->"));
        let Some(idx) = arrow_idx else { continue };
        let parts: Vec<&str> = lines[idx].split("-->").collect();
        if parts.len() != 2 {
            continue;
        }
        let Some(start) = parse_srt_timestamp(parts[0].trim()) else {
            continue;
        };
        let Some(end) = parse_srt_timestamp(parts[1].trim()) else {
            continue;
        };
        let text = lines[idx + 1..].join("\n");
        if !text.is_empty() && end > start {
            cues.push(SrtCue { start, end, text });
        }
    }
    cues
}

pub fn export_srt(project: &Project) -> String {
    let mut text_clips: Vec<&Clip> = project
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Text && t.visible)
        .flat_map(|t| t.clips.iter())
        .filter(|c| !c.disabled && c.text.is_some())
        .collect();
    text_clips.sort_by(|a, b| a.start.total_cmp(&b.start));

    let mut out = String::new();
    for (i, clip) in text_clips.iter().enumerate() {
        if let Some(t) = &clip.text {
            out.push_str(&format!(
                "{}\n{} --> {}\n{}\n\n",
                i + 1,
                format_srt_timestamp(clip.start),
                format_srt_timestamp(clip.end()),
                t.content
            ));
        }
    }
    out
}

fn parse_srt_timestamp(s: &str) -> Option<f64> {
    // Supports HH:MM:SS,mmm or HH:MM:SS.mmm or MM:SS.mmm
    let clean = s.split_whitespace().next()?.replace(',', ".");
    let parts: Vec<&str> = clean.split(':').collect();
    match parts.len() {
        3 => {
            let h: f64 = parts[0].parse().ok()?;
            let m: f64 = parts[1].parse().ok()?;
            let sec: f64 = parts[2].parse().ok()?;
            Some(h * 3600.0 + m * 60.0 + sec)
        }
        2 => {
            let m: f64 = parts[0].parse().ok()?;
            let sec: f64 = parts[1].parse().ok()?;
            Some(m * 60.0 + sec)
        }
        _ => None,
    }
}

fn format_srt_timestamp(secs: f64) -> String {
    let total_ms = (secs.max(0.0) * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let total_s = total_ms / 1000;
    let s = total_s % 60;
    let m = (total_s / 60) % 60;
    let h = total_s / 3600;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

/// Evaluate keyframed property at local time `t` inside a clip.
pub fn eval_keyframe(clip: &Clip, prop: KeyframeProp, local_t: f64, fallback: f64) -> f64 {
    let mut matching: Vec<&Keyframe> = clip
        .keyframes
        .iter()
        .filter(|k| k.property == prop)
        .collect();
    if matching.is_empty() {
        return fallback;
    }
    matching.sort_by(|a, b| a.time.total_cmp(&b.time));
    if local_t <= matching[0].time {
        return matching[0].value;
    }
    if local_t >= matching[matching.len() - 1].time {
        return matching[matching.len() - 1].value;
    }
    for win in matching.windows(2) {
        let (a, b) = (win[0], win[1]);
        if local_t >= a.time && local_t <= b.time {
            let span = (b.time - a.time).max(1e-6);
            let p = ((local_t - a.time) / span).clamp(0.0, 1.0);
            let eased = apply_easing(p, b.easing);
            return a.value + (b.value - a.value) * eased;
        }
    }
    fallback
}

pub fn apply_easing(t: f64, easing: Easing) -> f64 {
    match easing {
        Easing::Linear => t,
        Easing::EaseIn => t * t * t,
        Easing::EaseOut => 1.0 - (1.0 - t).powi(3),
        Easing::EaseInOut => {
            if t < 0.5 {
                4.0 * t * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
            }
        }
        Easing::Cinematic => {
            // Smooth fast-out atelier curve approximation for cubic-bezier(0.16, 1, 0.3, 1)
            1.0 - (1.0 - t).powi(4)
        }
    }
}
