use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub created_at: String,
    pub updated_at: String,
    pub canvas: CanvasConfig,
    pub media: Vec<MediaAsset>,
    pub tracks: Vec<Track>,
    pub markers: Vec<Marker>,
    pub playhead: f64,
    #[serde(default)]
    pub project_path: Option<String>,
}

impl Default for Project {
    fn default() -> Self {
        Self::new("Untitled Film", 1920, 1080, 30.0)
    }
}

impl Project {
    pub fn new(name: impl Into<String>, width: u32, height: u32, fps: f64) -> Self {
        let now = Utc::now().to_rfc3339();
        Self {
            version: 1,
            id: Uuid::new_v4().to_string(),
            name: name.into(),
            created_at: now.clone(),
            updated_at: now,
            canvas: CanvasConfig {
                width,
                height,
                fps,
                background: "#0b0a09".to_string(),
                aspect_label: aspect_label_for(width, height),
            },
            media: Vec::new(),
            tracks: vec![
                Track::new("V2 · Overlay", TrackKind::Overlay),
                Track::new("T1 · Titles", TrackKind::Text),
                Track::new("FX · Grade", TrackKind::Effect),
                Track::new("V1 · Main", TrackKind::Video),
                Track::new("A1 · Dialogue", TrackKind::Audio),
                Track::new("A2 · Music", TrackKind::Audio),
            ],
            markers: Vec::new(),
            playhead: 0.0,
            project_path: None,
        }
    }

    pub fn touch(&mut self) {
        self.updated_at = Utc::now().to_rfc3339();
    }

    pub fn duration(&self) -> f64 {
        self.tracks
            .iter()
            .flat_map(|t| t.clips.iter())
            .map(|c| c.end())
            .fold(0.0_f64, f64::max)
    }

    pub fn find_media(&self, media_id: &str) -> Option<&MediaAsset> {
        self.media.iter().find(|m| m.id == media_id)
    }

    pub fn find_clip(&self, clip_id: &str) -> Option<(&Track, &Clip)> {
        for track in &self.tracks {
            if let Some(clip) = track.clips.iter().find(|c| c.id == clip_id) {
                return Some((track, clip));
            }
        }
        None
    }

    pub fn find_clip_mut(&mut self, clip_id: &str) -> Option<&mut Clip> {
        for track in &mut self.tracks {
            if let Some(clip) = track.clips.iter_mut().find(|c| c.id == clip_id) {
                return Some(clip);
            }
        }
        None
    }
}

pub fn aspect_label_for(w: u32, h: u32) -> String {
    if w == 0 || h == 0 {
        return "Custom".into();
    }
    let ratio = w as f64 / h as f64;
    if (ratio - 16.0 / 9.0).abs() < 0.03 {
        "16:9".into()
    } else if (ratio - 9.0 / 16.0).abs() < 0.03 {
        "9:16".into()
    } else if (ratio - 1.0).abs() < 0.03 {
        "1:1".into()
    } else if (ratio - 0.8).abs() < 0.03 {
        "4:5".into()
    } else if (ratio - 2.39).abs() < 0.08 {
        "2.39:1".into()
    } else if (ratio - 4.0 / 3.0).abs() < 0.03 {
        "4:3".into()
    } else {
        format!("{w}:{h}")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanvasConfig {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub background: String,
    #[serde(default)]
    pub aspect_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Video,
    Audio,
    Image,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaAsset {
    pub id: String,
    pub name: String,
    pub path: String,
    pub kind: MediaKind,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub has_audio: bool,
    pub audio_channels: u32,
    pub sample_rate: u32,
    pub size_bytes: u64,
    #[serde(default)]
    pub codec: String,
    #[serde(default)]
    pub waveform: Vec<f32>,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    Video,
    Overlay,
    Text,
    Effect,
    Audio,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub kind: TrackKind,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub solo: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_track_height")]
    pub height: u32,
    #[serde(default)]
    pub clips: Vec<Clip>,
}

impl Track {
    pub fn new(name: impl Into<String>, kind: TrackKind) -> Self {
        let height = match kind {
            TrackKind::Video => 68,
            TrackKind::Overlay => 56,
            TrackKind::Audio => 56,
            TrackKind::Text | TrackKind::Effect => 44,
        };
        Self {
            id: Uuid::new_v4().to_string(),
            name: name.into(),
            kind,
            muted: false,
            solo: false,
            locked: false,
            visible: true,
            height,
            clips: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipKind {
    Video,
    Image,
    Audio,
    Text,
    Sticker,
    Adjustment,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Clip {
    pub id: String,
    pub name: String,
    pub kind: ClipKind,
    #[serde(default)]
    pub media_id: Option<String>,
    pub start: f64,
    pub duration: f64,
    #[serde(default)]
    pub source_in: f64,
    #[serde(default)]
    pub source_out: f64,
    #[serde(default = "default_one")]
    pub speed: f64,
    #[serde(default)]
    pub speed_curve: SpeedCurve,
    #[serde(default)]
    pub reversed: bool,
    #[serde(default = "default_true")]
    pub pitch_preserve: bool,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default)]
    pub mask: MaskConfig,
    #[serde(default)]
    pub color: ColorGrade,
    #[serde(default)]
    pub chroma_key: ChromaKey,
    #[serde(default)]
    pub effects: Vec<VideoEffect>,
    #[serde(default)]
    pub transition_in: Option<Transition>,
    #[serde(default)]
    pub transition_out: Option<Transition>,
    #[serde(default)]
    pub keyframes: Vec<Keyframe>,
    #[serde(default)]
    pub audio: AudioSettings,
    #[serde(default)]
    pub text: Option<TextContent>,
    #[serde(default)]
    pub sticker: Option<StickerContent>,
    #[serde(default)]
    pub disabled: bool,
}

impl Clip {
    pub fn end(&self) -> f64 {
        self.start + self.duration
    }

    pub fn from_media(asset: &MediaAsset, start: f64) -> Self {
        let kind = match asset.kind {
            MediaKind::Video => ClipKind::Video,
            MediaKind::Audio => ClipKind::Audio,
            MediaKind::Image => ClipKind::Image,
        };
        let duration = if asset.kind == MediaKind::Image {
            if asset.duration > 0.0 {
                asset.duration
            } else {
                4.0
            }
        } else {
            asset.duration.max(0.2)
        };
        Self {
            id: Uuid::new_v4().to_string(),
            name: asset.name.clone(),
            kind,
            media_id: Some(asset.id.clone()),
            start: start.max(0.0),
            duration,
            source_in: 0.0,
            source_out: duration,
            speed: 1.0,
            speed_curve: SpeedCurve::Uniform,
            reversed: false,
            pitch_preserve: true,
            transform: Transform::default(),
            mask: MaskConfig::default(),
            color: ColorGrade::default(),
            chroma_key: ChromaKey::default(),
            effects: Vec::new(),
            transition_in: None,
            transition_out: None,
            keyframes: Vec::new(),
            audio: AudioSettings::default(),
            text: None,
            sticker: None,
            disabled: false,
        }
    }

    pub fn new_text(text: TextContent, start: f64, duration: f64) -> Self {
        let preview = text
            .content
            .lines()
            .next()
            .unwrap_or("Title")
            .chars()
            .take(28)
            .collect::<String>();
        Self {
            id: Uuid::new_v4().to_string(),
            name: if preview.is_empty() {
                "Title".into()
            } else {
                preview
            },
            kind: ClipKind::Text,
            media_id: None,
            start: start.max(0.0),
            duration: duration.max(0.2),
            source_in: 0.0,
            source_out: duration.max(0.2),
            speed: 1.0,
            speed_curve: SpeedCurve::Uniform,
            reversed: false,
            pitch_preserve: true,
            transform: Transform::default(),
            mask: MaskConfig::default(),
            color: ColorGrade::default(),
            chroma_key: ChromaKey::default(),
            effects: Vec::new(),
            transition_in: None,
            transition_out: None,
            keyframes: Vec::new(),
            audio: AudioSettings::default(),
            text: Some(text),
            sticker: None,
            disabled: false,
        }
    }

    pub fn new_sticker(sticker: StickerContent, start: f64, duration: f64) -> Self {
        let name = format!("Sticker · {:?}", sticker.kind);
        Self {
            id: Uuid::new_v4().to_string(),
            name,
            kind: ClipKind::Sticker,
            media_id: None,
            start: start.max(0.0),
            duration: duration.max(0.2),
            source_in: 0.0,
            source_out: duration.max(0.2),
            speed: 1.0,
            speed_curve: SpeedCurve::Uniform,
            reversed: false,
            pitch_preserve: true,
            transform: Transform::default(),
            mask: MaskConfig::default(),
            color: ColorGrade::default(),
            chroma_key: ChromaKey::default(),
            effects: Vec::new(),
            transition_in: None,
            transition_out: None,
            keyframes: Vec::new(),
            audio: AudioSettings::default(),
            text: None,
            sticker: Some(sticker),
            disabled: false,
        }
    }

    pub fn new_adjustment(name: impl Into<String>, start: f64, duration: f64) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: name.into(),
            kind: ClipKind::Adjustment,
            media_id: None,
            start: start.max(0.0),
            duration: duration.max(0.2),
            source_in: 0.0,
            source_out: duration.max(0.2),
            speed: 1.0,
            speed_curve: SpeedCurve::Uniform,
            reversed: false,
            pitch_preserve: true,
            transform: Transform::default(),
            mask: MaskConfig::default(),
            color: ColorGrade::default(),
            chroma_key: ChromaKey::default(),
            effects: Vec::new(),
            transition_in: None,
            transition_out: None,
            keyframes: Vec::new(),
            audio: AudioSettings::default(),
            text: None,
            sticker: None,
            disabled: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(tag = "type", content = "points", rename_all = "snake_case")]
pub enum SpeedCurve {
    #[default]
    Uniform,
    Montage,
    Hero,
    Bullet,
    JumpCut,
    FlashIn,
    FlashOut,
    Custom(Vec<(f64, f64)>),
}

impl SpeedCurve {
    pub fn effective_average_multiplier(&self, base_speed: f64) -> f64 {
        let curve_avg = match self {
            SpeedCurve::Uniform => 1.0,
            SpeedCurve::Montage => 1.65,
            SpeedCurve::Hero => 0.85,
            SpeedCurve::Bullet => 0.72,
            SpeedCurve::JumpCut => 1.4,
            SpeedCurve::FlashIn => 1.35,
            SpeedCurve::FlashOut => 1.35,
            SpeedCurve::Custom(pts) if !pts.is_empty() => {
                pts.iter().map(|(_, s)| *s).sum::<f64>() / pts.len() as f64
            }
            SpeedCurve::Custom(_) => 1.0,
        };
        (base_speed * curve_avg).clamp(0.1, 16.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    #[default]
    Normal,
    Screen,
    Multiply,
    Overlay,
    SoftLight,
    Lighten,
    Darken,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transform {
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default = "default_one")]
    pub scale_x: f64,
    #[serde(default = "default_one")]
    pub scale_y: f64,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default = "default_one")]
    pub opacity: f64,
    #[serde(default)]
    pub flip_h: bool,
    #[serde(default)]
    pub flip_v: bool,
    #[serde(default)]
    pub crop_top: f64,
    #[serde(default)]
    pub crop_bottom: f64,
    #[serde(default)]
    pub crop_left: f64,
    #[serde(default)]
    pub crop_right: f64,
    #[serde(default)]
    pub blend_mode: BlendMode,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation: 0.0,
            opacity: 1.0,
            flip_h: false,
            flip_v: false,
            crop_top: 0.0,
            crop_bottom: 0.0,
            crop_left: 0.0,
            crop_right: 0.0,
            blend_mode: BlendMode::Normal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MaskKind {
    #[default]
    None,
    Rectangle,
    Circle,
    Linear,
    Vignette,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaskConfig {
    #[serde(default)]
    pub kind: MaskKind,
    #[serde(default = "default_half")]
    pub x: f64,
    #[serde(default = "default_half")]
    pub y: f64,
    #[serde(default = "default_mask_size")]
    pub width: f64,
    #[serde(default = "default_mask_size")]
    pub height: f64,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default = "default_feather")]
    pub feather: f64,
    #[serde(default)]
    pub invert: bool,
}

impl Default for MaskConfig {
    fn default() -> Self {
        Self {
            kind: MaskKind::None,
            x: 0.5,
            y: 0.5,
            width: 0.6,
            height: 0.6,
            rotation: 0.0,
            feather: 0.08,
            invert: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorGrade {
    #[serde(default)]
    pub lut_preset: String,
    #[serde(default)]
    pub lut_path: Option<String>,
    #[serde(default)]
    pub exposure: f64, // -2.0 .. 2.0
    #[serde(default)]
    pub brightness: f64, // -1.0 .. 1.0
    #[serde(default = "default_one")]
    pub contrast: f64, // 0.0 .. 2.0
    #[serde(default = "default_one")]
    pub saturation: f64, // 0.0 .. 3.0
    #[serde(default)]
    pub vibrance: f64, // -1.0 .. 1.0
    #[serde(default)]
    pub temperature: f64, // -1.0 .. 1.0
    #[serde(default)]
    pub tint: f64, // -1.0 .. 1.0
    #[serde(default)]
    pub highlights: f64, // -1.0 .. 1.0
    #[serde(default)]
    pub shadows: f64, // -1.0 .. 1.0
    #[serde(default = "default_one")]
    pub gamma: f64, // 0.2 .. 3.0
    #[serde(default)]
    pub sharpen: f64, // 0.0 .. 2.0
    #[serde(default)]
    pub vignette: f64, // 0.0 .. 1.0
    #[serde(default)]
    pub grain: f64, // 0.0 .. 1.0
}

impl Default for ColorGrade {
    fn default() -> Self {
        Self {
            lut_preset: "none".into(),
            lut_path: None,
            exposure: 0.0,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            vibrance: 0.0,
            temperature: 0.0,
            tint: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            gamma: 1.0,
            sharpen: 0.0,
            vignette: 0.0,
            grain: 0.0,
        }
    }
}

impl ColorGrade {
    pub fn apply_preset(&mut self, preset: &str) {
        *self = ColorGrade::default();
        self.lut_preset = preset.to_string();
        match preset {
            "kodak_2383" => {
                self.contrast = 1.16;
                self.saturation = 1.12;
                self.temperature = 0.16;
                self.shadows = -0.08;
                self.highlights = 0.06;
                self.vignette = 0.24;
                self.grain = 0.14;
            }
            "fuji_eterna" => {
                self.contrast = 0.94;
                self.saturation = 0.86;
                self.temperature = -0.06;
                self.tint = 0.08;
                self.gamma = 1.06;
                self.grain = 0.12;
            }
            "nocturne_teal_orange" => {
                self.contrast = 1.24;
                self.saturation = 1.18;
                self.temperature = -0.14;
                self.highlights = 0.18;
                self.shadows = -0.16;
                self.vignette = 0.32;
            }
            "bleach_bypass" => {
                self.contrast = 1.38;
                self.saturation = 0.42;
                self.exposure = -0.08;
                self.sharpen = 0.45;
                self.grain = 0.22;
            }
            "warm_16mm" => {
                self.contrast = 1.08;
                self.saturation = 0.96;
                self.temperature = 0.28;
                self.tint = 0.05;
                self.vignette = 0.35;
                self.grain = 0.34;
            }
            "monochrome_trix" => {
                self.saturation = 0.0;
                self.contrast = 1.34;
                self.gamma = 0.96;
                self.vignette = 0.28;
                self.grain = 0.28;
            }
            "pastel_kyoto" => {
                self.exposure = 0.12;
                self.contrast = 0.90;
                self.saturation = 0.82;
                self.temperature = 0.09;
                self.tint = -0.06;
                self.highlights = 0.12;
            }
            "cyber_dusk" => {
                self.contrast = 1.28;
                self.saturation = 1.32;
                self.temperature = -0.24;
                self.tint = -0.18;
                self.vignette = 0.30;
            }
            _ => {
                self.lut_preset = "none".into();
            }
        }
    }

    pub fn is_identity(&self) -> bool {
        self.lut_path.is_none()
            && self.exposure.abs() < 1e-4
            && self.brightness.abs() < 1e-4
            && (self.contrast - 1.0).abs() < 1e-4
            && (self.saturation - 1.0).abs() < 1e-4
            && self.vibrance.abs() < 1e-4
            && self.temperature.abs() < 1e-4
            && self.tint.abs() < 1e-4
            && self.highlights.abs() < 1e-4
            && self.shadows.abs() < 1e-4
            && (self.gamma - 1.0).abs() < 1e-4
            && self.sharpen.abs() < 1e-4
            && self.vignette.abs() < 1e-4
            && self.grain.abs() < 1e-4
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChromaKey {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_chroma_color")]
    pub color: String,
    #[serde(default = "default_chroma_sim")]
    pub similarity: f64,
    #[serde(default = "default_chroma_blend")]
    pub smoothness: f64,
    #[serde(default = "default_chroma_spill")]
    pub spill: f64,
}

impl Default for ChromaKey {
    fn default() -> Self {
        Self {
            enabled: false,
            color: default_chroma_color(),
            similarity: default_chroma_sim(),
            smoothness: default_chroma_blend(),
            spill: default_chroma_spill(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectKind {
    Blur,
    MotionBlur,
    ChromaticAberration,
    Glitch,
    Vhs,
    FilmGate,
    Halation,
    ZoomPulse,
    CameraShake,
    Pixelate,
    Mirror,
    Glow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoEffect {
    pub id: String,
    pub kind: EffectKind,
    #[serde(default = "default_half")]
    pub intensity: f64,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl VideoEffect {
    pub fn new(kind: EffectKind, intensity: f64) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            kind,
            intensity: intensity.clamp(0.0, 1.0),
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionKind {
    Fade,
    Dissolve,
    DipBlack,
    DipWhite,
    WipeLeft,
    WipeRight,
    WipeUp,
    WipeDown,
    SlideLeft,
    SlideRight,
    ZoomIn,
    CircleOpen,
    GlitchCut,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transition {
    pub kind: TransitionKind,
    pub duration: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyframeProp {
    X,
    Y,
    ScaleX,
    ScaleY,
    Rotation,
    Opacity,
    Volume,
    Blur,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Easing {
    Linear,
    EaseIn,
    EaseOut,
    #[default]
    EaseInOut,
    Cinematic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Keyframe {
    pub id: String,
    pub time: f64, // seconds relative to clip start
    pub property: KeyframeProp,
    pub value: f64,
    #[serde(default)]
    pub easing: Easing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VoiceFx {
    #[default]
    None,
    StudioWarm,
    Radio,
    Echo,
    Deep,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioSettings {
    #[serde(default = "default_one")]
    pub volume: f64, // 0.0 .. 2.0
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub pan: f64, // -1.0 .. 1.0
    #[serde(default)]
    pub fade_in: f64,
    #[serde(default)]
    pub fade_out: f64,
    #[serde(default)]
    pub eq_low: f64, // -12.0 .. 12.0 dB
    #[serde(default)]
    pub eq_mid: f64,
    #[serde(default)]
    pub eq_high: f64,
    #[serde(default)]
    pub denoise: f64, // 0.0 .. 1.0
    #[serde(default)]
    pub normalize_lufs: bool,
    #[serde(default)]
    pub voice_fx: VoiceFx,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            volume: 1.0,
            muted: false,
            pan: 0.0,
            fade_in: 0.0,
            fade_out: 0.0,
            eq_low: 0.0,
            eq_mid: 0.0,
            eq_high: 0.0,
            denoise: 0.0,
            normalize_lufs: false,
            voice_fx: VoiceFx::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextAnim {
    #[default]
    None,
    Fade,
    SlideUp,
    SlideDown,
    PopSpring,
    Typewriter,
    BlurReveal,
    TrackingExpand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextContent {
    pub content: String,
    #[serde(default = "default_font_family")]
    pub font_family: String,
    #[serde(default = "default_font_size")]
    pub font_size: f64,
    #[serde(default = "default_font_weight")]
    pub font_weight: u32,
    #[serde(default)]
    pub italic: bool,
    #[serde(default = "default_text_color")]
    pub color: String,
    #[serde(default = "default_stroke_color")]
    pub stroke_color: String,
    #[serde(default)]
    pub stroke_width: f64,
    #[serde(default = "default_shadow_color")]
    pub shadow_color: String,
    #[serde(default = "default_shadow_blur")]
    pub shadow_blur: f64,
    #[serde(default)]
    pub shadow_x: f64,
    #[serde(default = "default_shadow_y")]
    pub shadow_y: f64,
    #[serde(default)]
    pub bg_color: String,
    #[serde(default = "default_bg_padding")]
    pub bg_padding: f64,
    #[serde(default = "default_bg_radius")]
    pub bg_radius: f64,
    #[serde(default)]
    pub align: TextAlign,
    #[serde(default)]
    pub letter_spacing: f64,
    #[serde(default = "default_line_height")]
    pub line_height: f64,
    #[serde(default)]
    pub animation_in: TextAnim,
    #[serde(default)]
    pub animation_out: TextAnim,
    #[serde(default = "default_anim_dur")]
    pub anim_duration: f64,
    #[serde(default)]
    pub style_preset: String,
}

impl Default for TextContent {
    fn default() -> Self {
        Self {
            content: "Kinoform Title".into(),
            font_family: default_font_family(),
            font_size: default_font_size(),
            font_weight: default_font_weight(),
            italic: false,
            color: default_text_color(),
            stroke_color: default_stroke_color(),
            stroke_width: 0.0,
            shadow_color: default_shadow_color(),
            shadow_blur: default_shadow_blur(),
            shadow_x: 0.0,
            shadow_y: default_shadow_y(),
            bg_color: String::new(),
            bg_padding: default_bg_padding(),
            bg_radius: default_bg_radius(),
            align: TextAlign::Center,
            letter_spacing: 0.0,
            line_height: default_line_height(),
            animation_in: TextAnim::Fade,
            animation_out: TextAnim::Fade,
            anim_duration: default_anim_dur(),
            style_preset: "cinema_title".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StickerKind {
    Arrow,
    Callout,
    Frame35mm,
    RecBadge,
    ProgressBar,
    LowerThirdBar,
    CircleFocus,
    FilmDateStamp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StickerContent {
    pub kind: StickerKind,
    #[serde(default = "default_amber")]
    pub primary_color: String,
    #[serde(default = "default_text_color")]
    pub secondary_color: String,
    #[serde(default)]
    pub label: String,
    #[serde(default = "default_stroke_w")]
    pub stroke_width: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MarkerKind {
    #[default]
    Manual,
    Beat,
    Chapter,
    AiNote,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Marker {
    pub id: String,
    pub time: f64,
    pub label: String,
    #[serde(default = "default_amber")]
    pub color: String,
    #[serde(default)]
    pub kind: MarkerKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportSettings {
    pub output_path: String,
    pub format: String, // mp4, mov, webm, gif, mp3, wav
    pub codec: String,  // libx264, libx265, libvpx-vp9, libsvtav1, prores, gif, audio
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub crf: u32,
    pub audio_bitrate: String, // e.g. "192k"
    pub hw_accel: String,      // none, vaapi, nvenc
}

impl ExportSettings {
    pub fn default_for(project: &Project, output_path: impl Into<String>) -> Self {
        Self {
            output_path: output_path.into(),
            format: "mp4".into(),
            codec: "libx264".into(),
            width: project.canvas.width,
            height: project.canvas.height,
            fps: project.canvas.fps,
            crf: 18,
            audio_bitrate: "192k".into(),
            hw_accel: "none".into(),
        }
    }
}

fn default_true() -> bool {
    true
}
fn default_one() -> f64 {
    1.0
}
fn default_half() -> f64 {
    0.5
}
fn default_track_height() -> u32 {
    56
}
fn default_mask_size() -> f64 {
    0.6
}
fn default_feather() -> f64 {
    0.08
}
fn default_chroma_color() -> String {
    "#00b140".into()
}
fn default_chroma_sim() -> f64 {
    0.22
}
fn default_chroma_blend() -> f64 {
    0.08
}
fn default_chroma_spill() -> f64 {
    0.35
}
fn default_font_family() -> String {
    "Liberation Serif".into()
}
fn default_font_size() -> f64 {
    64.0
}
fn default_font_weight() -> u32 {
    600
}
fn default_text_color() -> String {
    "#f2ece3".into()
}
fn default_stroke_color() -> String {
    "#0d0c0b".into()
}
fn default_shadow_color() -> String {
    "rgba(0,0,0,0.65)".into()
}
fn default_shadow_blur() -> f64 {
    12.0
}
fn default_shadow_y() -> f64 {
    4.0
}
fn default_bg_padding() -> f64 {
    18.0
}
fn default_bg_radius() -> f64 {
    8.0
}
fn default_line_height() -> f64 {
    1.25
}
fn default_anim_dur() -> f64 {
    0.45
}
fn default_amber() -> String {
    "#e08a3c".into()
}
fn default_stroke_w() -> f64 {
    3.0
}
