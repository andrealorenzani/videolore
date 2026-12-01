// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Imported media: [`MediaItem`], [`MediaFormat`] and a defensive ffprobe JSON parser.

use crate::ffmpeg::{Runner, argv, file_arg};
use crate::time::{Fps, Micros};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Identifier of a media item inside a project.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(transparent)]
pub struct MediaId(pub u64);

/// Technical description of a media file (what export decisions are based on).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MediaFormat {
    /// Normalised container: `mp4`, `mov`, `matroska`, `webm`, or ffprobe's first name.
    pub container: String,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub width: u32,
    pub height: u32,
    pub fps: Option<Fps>,
    /// Video bitrate in bit/s (stream value, or the container value as a fallback).
    pub bit_rate: Option<u64>,
    pub audio_bit_rate: Option<u64>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    /// Every audio track of the file (3.1.0, REQ-340). `None`: not checked yet (media
    /// imported before 3.1.0); `Some(empty)`: checked, there is no sound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_tracks: Option<Vec<AudioTrack>>,
    /// Text subtitle tracks inside the file (1.2.0). `None`: not checked yet (media
    /// imported before 1.2.0); `Some(empty)`: checked, there are none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle_tracks: Option<Vec<SubtitleTrack>>,
    /// Picture-based subtitle tracks (DVB, DVD, Blu-ray PGS) of the file (2.0.4, REQ-253):
    /// the player draws them; the editor does not use them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub picture_tracks: Vec<PictureTrack>,
    /// The file carries equirectangular spherical-video information, one picture, not
    /// stereo (1.2.6). `None`: not checked yet (media imported before 1.2.6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spherical: Option<bool>,
    /// The user marked this plain 2:1 video as 360° in Clip details (2.0.4, REQ-263). Only a
    /// picture twice as wide as high can be marked; not written when off.
    #[serde(default, skip_serializing_if = "crate::base::skip::is_false")]
    pub marked_360: bool,
    /// The initial view the file asks for (yaw, pitch, roll in hundredths of a degree), when
    /// it is not straight ahead (REQ-269).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose: Option<[i32; 3]>,
}

impl MediaFormat {
    /// True when the source is shown through the 360 camera: the file says so, or the user
    /// marked a 2:1 video (REQ-263). Only video can be 360.
    pub fn is_360(&self) -> bool {
        self.vcodec.is_some()
            && (self.spherical.unwrap_or(false) || self.can_be_marked() && self.marked_360)
    }

    /// A picture twice as wide as it is high may be marked as 360°.
    pub fn can_be_marked(&self) -> bool {
        self.vcodec.is_some() && self.height > 0 && self.width == 2 * self.height
    }
}

/// The initial view of a spherical video: the yaw, pitch and roll of its "Spherical Mapping"
/// side data, each finite and within a full turn; `None` when straight ahead or damaged.
pub fn spherical_pose(video: &Value) -> Option<[i32; 3]> {
    let list = video.get("side_data_list")?.as_array()?;
    let d = list
        .iter()
        .find(|d| d.get("side_data_type").and_then(Value::as_str) == Some("Spherical Mapping"))?;
    let get = |k: &str| d.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let v = [get("yaw"), get("pitch"), get("roll")];
    if v.iter().any(|x| !x.is_finite() || x.abs() > 360.0) {
        return None;
    }
    let cd = v.map(|x| (x * 100.0).round() as i32);
    (cd != [0, 0, 0]).then_some(cd)
}

/// True when the video stream says equirectangular projection, with no cropped bounds
/// and no stereo layout. Only fixed values of ffprobe's output are read.
pub fn spherical_of(video: &Value) -> bool {
    let Some(list) = video.get("side_data_list").and_then(Value::as_array) else {
        return false;
    };
    let kind = |d: &Value| {
        d.get("side_data_type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let equirect = list.iter().any(|d| {
        kind(d) == "Spherical Mapping"
            && d.get("projection").and_then(Value::as_str) == Some("equirectangular")
            && ["bound_left", "bound_top", "bound_right", "bound_bottom"]
                .iter()
                .all(|k| d.get(*k).and_then(num_u64).unwrap_or(0) == 0)
    });
    let flat = list.iter().all(|d| {
        kind(d) != "Stereo 3D" || matches!(d.get("type").and_then(Value::as_str), None | Some("2D"))
    });
    equirect && flat
}

/// Most subtitle tracks recorded for one file.
pub const MAX_SUBTITLE_TRACKS: usize = 16;
/// Most audio tracks of a file that are kept (REQ-340).
pub const MAX_AUDIO_TRACKS: usize = 32;
/// Longest track title kept (characters).
pub const MAX_TRACK_TITLE: usize = 64;

/// Kind of a text subtitle track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextCodec {
    Srt,
    Ass,
    MovText,
    WebVtt,
    Text,
}

impl TextCodec {
    /// The text codecs videolore can read; picture-based tracks (DVD, Blu-ray PGS, DVB,
    /// teletext, …) are `None`.
    pub fn from_ffprobe(name: &str) -> Option<TextCodec> {
        Some(match name {
            "subrip" | "srt" => TextCodec::Srt,
            "ass" | "ssa" => TextCodec::Ass,
            "mov_text" => TextCodec::MovText,
            "webvtt" => TextCodec::WebVtt,
            "text" => TextCodec::Text,
            _ => return None,
        })
    }
}

/// A text subtitle track inside a video file.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SubtitleTrack {
    /// Position among the file's subtitle streams (`-map 0:s:<ordinal>`).
    pub ordinal: u8,
    pub codec: TextCodec,
    /// Language code from the file (`eng`, `it`, …), when valid.
    #[serde(default)]
    pub language: Option<String>,
    /// Title from the file, sanitised for display.
    #[serde(default)]
    pub title: Option<String>,
}

/// An audio track inside a video file (3.1.0, REQ-340).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AudioTrack {
    /// Position among the file's audio streams (`-map 0:a:<ordinal>`).
    pub ordinal: u8,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    /// Number of channels (0 when unknown).
    #[serde(default)]
    pub channels: u32,
}

impl AudioTrack {
    /// Makes stored values safe (a project file is untrusted input).
    pub fn sanitised(self) -> AudioTrack {
        let t = SubtitleTrack {
            ordinal: self.ordinal,
            codec: TextCodec::Text,
            language: self.language,
            title: self.title,
        }
        .sanitised();
        AudioTrack {
            ordinal: self.ordinal,
            language: t.language,
            title: t.title,
            channels: self.channels.min(64),
        }
    }

    /// How the track is named to the user: the subtitle rule, then the channel count.
    pub fn label(&self) -> String {
        let name = SubtitleTrack {
            ordinal: self.ordinal,
            codec: TextCodec::Text,
            language: self.language.clone(),
            title: self.title.clone(),
        }
        .label();
        match self.channels {
            0 => name,
            1 => format!("{name} (mono)"),
            2 => format!("{name} (stereo)"),
            n => format!("{name} ({n} channels)"),
        }
    }
}

/// Reads every audio track of an ffprobe `streams` list; at most [`MAX_AUDIO_TRACKS`].
pub fn audio_tracks(streams: &[Value]) -> Vec<AudioTrack> {
    let auds = streams
        .iter()
        .filter(|s| s.get("codec_type").and_then(Value::as_str) == Some("audio"));
    auds.take(MAX_AUDIO_TRACKS)
        .enumerate()
        .map(|(ordinal, s)| {
            let tag = |k: &str| {
                s.get("tags")
                    .and_then(|t| t.get(k))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            };
            AudioTrack {
                ordinal: ordinal as u8,
                language: tag("language"),
                title: tag("title"),
                channels: s.get("channels").and_then(num_u64).unwrap_or(0) as u32,
            }
            .sanitised()
        })
        .collect()
}

/// A picture-based subtitle track inside a video file (REQ-253): its lines are bitmaps.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PictureTrack {
    /// Position among the file's subtitle streams (`[0:s:<ordinal>]`).
    pub ordinal: u8,
    /// `pgs` (Blu-ray), `dvd` or `dvb`.
    pub kind: String,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

impl PictureTrack {
    /// The kind of an ffprobe codec name of a picture-based subtitle (DVD VobSub, Blu-ray PGS,
    /// DVB); `None` for every other codec.
    pub fn kind_of(codec: &str) -> Option<&'static str> {
        Some(match codec {
            "hdmv_pgs_subtitle" => "pgs",
            "dvd_subtitle" => "dvd",
            "dvb_subtitle" => "dvb",
            _ => return None,
        })
    }

    /// Makes a stored track safe (a project file is untrusted input): the kind must be a
    /// known one, the language and title are checked like a text track's.
    pub fn sanitised(self) -> Option<PictureTrack> {
        if !matches!(self.kind.as_str(), "pgs" | "dvd" | "dvb") {
            return None;
        }
        let t = SubtitleTrack {
            ordinal: self.ordinal,
            codec: TextCodec::Text,
            language: self.language,
            title: self.title,
        }
        .sanitised();
        Some(PictureTrack {
            ordinal: self.ordinal,
            kind: self.kind,
            language: t.language,
            title: t.title,
        })
    }

    /// How the track is named to the user (the same rule as a text track).
    pub fn label(&self) -> String {
        SubtitleTrack {
            ordinal: self.ordinal,
            codec: TextCodec::Text,
            language: self.language.clone(),
            title: self.title.clone(),
        }
        .label()
    }
}

/// Reads the picture-based subtitle tracks of an ffprobe `streams` list, with the same caps as
/// [`subtitle_tracks`]. The ordinal counts every subtitle stream.
pub fn picture_tracks(streams: &[Value]) -> Vec<PictureTrack> {
    let mut out = Vec::new();
    let subs = streams
        .iter()
        .filter(|s| s.get("codec_type").and_then(Value::as_str) == Some("subtitle"));
    for (ordinal, s) in subs.enumerate() {
        if out.len() >= MAX_SUBTITLE_TRACKS || ordinal > usize::from(u8::MAX) {
            break;
        }
        let Some(kind) = s
            .get("codec_name")
            .and_then(Value::as_str)
            .and_then(PictureTrack::kind_of)
        else {
            continue;
        };
        let tag = |k: &str| {
            s.get("tags")
                .and_then(|t| t.get(k))
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        // the same checks as a text track's
        let t = SubtitleTrack {
            ordinal: 0,
            codec: TextCodec::Text,
            language: tag("language"),
            title: tag("title"),
        }
        .sanitised();
        out.push(PictureTrack {
            ordinal: ordinal as u8,
            kind: kind.into(),
            language: t.language,
            title: t.title,
        });
    }
    out
}

/// A language code as stored in files: 1–16 letters, digits or `-`.
pub fn valid_language(code: &str) -> bool {
    (1..=16).contains(&code.len()) && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

impl SubtitleTrack {
    /// Makes stored values safe: language code checked, title sanitised and capped.
    pub fn sanitised(mut self) -> SubtitleTrack {
        self.language = self.language.filter(|l| valid_language(l));
        self.title = self
            .title
            .map(|t| sanitize_for_display(&t.chars().take(MAX_TRACK_TITLE).collect::<String>()))
            .filter(|t| !t.trim().is_empty());
        self
    }

    /// How the track is named to the user: language name (or code) and title.
    pub fn label(&self) -> String {
        let lang = self.language.as_deref().filter(|l| *l != "und").map(|l| {
            crate::base::language::language_name(l)
                .map(str::to_string)
                .unwrap_or_else(|| l.to_string())
        });
        match (lang, &self.title) {
            (Some(l), Some(t)) => format!("{l} — {t}"),
            (Some(l), None) => l,
            (None, Some(t)) => t.clone(),
            (None, None) => format!("Track {}", u32::from(self.ordinal) + 1),
        }
    }
}

/// Reads the text subtitle tracks of an ffprobe `streams` list. Damaged entries are
/// skipped; at most [`MAX_SUBTITLE_TRACKS`] are kept.
pub fn subtitle_tracks(streams: &[Value]) -> Vec<SubtitleTrack> {
    let mut out = Vec::new();
    let subs = streams
        .iter()
        .filter(|s| s.get("codec_type").and_then(Value::as_str) == Some("subtitle"));
    for (ordinal, s) in subs.enumerate() {
        if out.len() >= MAX_SUBTITLE_TRACKS || ordinal > usize::from(u8::MAX) {
            break;
        }
        let Some(codec) = s
            .get("codec_name")
            .and_then(Value::as_str)
            .and_then(TextCodec::from_ffprobe)
        else {
            continue;
        };
        let tag = |k: &str| {
            s.get("tags")
                .and_then(|t| t.get(k))
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        out.push(
            SubtitleTrack {
                ordinal: ordinal as u8,
                codec,
                language: tag("language"),
                title: tag("title"),
            }
            .sanitised(),
        );
    }
    out
}

impl MediaFormat {
    pub fn has_video(&self) -> bool {
        self.vcodec.is_some()
    }

    pub fn has_audio(&self) -> bool {
        self.acodec.is_some()
    }

    /// The fields that must match for two files to count as "the same format".
    pub fn identity(&self) -> (&str, Option<&str>, Option<&str>, u32, u32, Option<Fps>) {
        (
            &self.container,
            self.vcodec.as_deref(),
            self.acodec.as_deref(),
            self.width,
            self.height,
            self.fps,
        )
    }

    pub fn pixels(&self) -> u64 {
        self.width as u64 * self.height as u64
    }

    /// Short human description, e.g. `1280x720 30 fps h264/aac mp4`.
    pub fn describe(&self) -> String {
        let mut s = String::new();
        if self.has_video() {
            s.push_str(&format!("{}x{}", self.width, self.height));
            if let Some(f) = self.fps {
                s.push_str(&format!(" {f} fps"));
            }
            s.push(' ');
        }
        s.push_str(self.vcodec.as_deref().unwrap_or("-"));
        s.push('/');
        s.push_str(self.acodec.as_deref().unwrap_or("-"));
        s.push(' ');
        s.push_str(&self.container);
        s
    }
}

/// Where an imported file is in its analysis.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum MediaStatus {
    /// ffprobe is running (or queued) on it.
    Analysing,
    /// Probed; duration and format are known.
    #[default]
    Ready,
    /// Not a usable video or audio file; the reason is shown to the user.
    Rejected(String),
}

/// The low-resolution preview copy of a big source (never used for export).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ProxyState {
    /// Not needed, disabled, or not started.
    #[default]
    None,
    /// Waiting for a free ffmpeg slot.
    Queued,
    /// Being generated; fraction done.
    Generating(u8),
    /// Ready at this path (in the proxy cache).
    Ready(PathBuf),
    /// Generation failed; the original is used.
    Failed(String),
}

/// What a file can be used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    /// Has a video stream: goes on the video track.
    Video,
    /// Audio only: goes on the music track.
    Audio,
}

/// Size and modification time of a source file when it was analysed (REQ-186).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileStat {
    pub size: u64,
    /// Milliseconds since the Unix epoch (negative before it).
    pub modified_ms: i64,
}

impl FileStat {
    /// The size and modification time of `path` now; `None` when they cannot be read.
    pub fn of(path: &Path) -> Option<FileStat> {
        let m = std::fs::metadata(path).ok()?;
        if !m.is_file() {
            return None;
        }
        let modified = m.modified().ok()?;
        let ms = match modified.duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => i64::try_from(d.as_millis()).ok()?,
            Err(e) => -i64::try_from(e.duration().as_millis()).ok()?,
        };
        Some(FileStat {
            size: m.len(),
            modified_ms: ms,
        })
    }
}

/// A file imported into the project. Never modified by the editor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaItem {
    pub id: MediaId,
    /// Absolute path of the source file.
    pub path: PathBuf,
    pub name: String,
    pub duration: Micros,
    pub format: MediaFormat,
    /// What the file looked like when it was analysed (`None`: not known, as in projects
    /// saved before 2.0.4).
    #[serde(default)]
    pub stat: Option<FileStat>,
    /// Set when a reopened project cannot find the file.
    #[serde(skip)]
    pub missing: bool,
    #[serde(skip)]
    pub status: MediaStatus,
    #[serde(skip)]
    pub proxy: ProxyState,
    /// A project imported as media (3.2.0, REQ-371): the project file the item follows.
    /// `path` is then the video rendered from that project ([`crate::nested`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<PathBuf>,
}

impl MediaItem {
    /// A list entry for a file that is still being analysed.
    pub fn analysing(id: MediaId, path: &Path) -> MediaItem {
        MediaItem {
            id,
            path: std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()),
            name: display_name(path),
            duration: Micros::ZERO,
            format: MediaFormat::default(),
            stat: None,
            missing: false,
            status: MediaStatus::Analysing,
            proxy: ProxyState::None,
            from: None,
        }
    }

    pub fn has_video(&self) -> bool {
        self.format.has_video()
    }

    pub fn is_ready(&self) -> bool {
        self.status == MediaStatus::Ready
    }

    /// Video track or music track.
    pub fn kind(&self) -> MediaKind {
        if self.has_video() {
            MediaKind::Video
        } else {
            MediaKind::Audio
        }
    }

    /// The proxy file, when ready.
    pub fn proxy_path(&self) -> Option<&Path> {
        match &self.proxy {
            ProxyState::Ready(p) => Some(p),
            _ => None,
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum MediaError {
    #[error("'{0}' does not exist or is not a file")]
    NotAFile(String),
    #[error("'{0}' is not a video or audio file that ffmpeg can read")]
    Unreadable(String),
    #[error("'{0}' has no video or audio stream")]
    NoStreams(String),
    #[error("'{0}' has no usable duration")]
    NoDuration(String),
    #[error("could not run ffprobe: {0}")]
    Ffprobe(String),
    #[error("'{0}' could not be analysed in time")]
    TooSlow(String),
}

/// Longest time ffprobe may take on one file.
pub const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

fn num_u64(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn num_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// Normalises ffprobe's `format_name` (e.g. `mov,mp4,m4a,3gp,3g2,mj2`) using the extension.
pub fn normalize_container(format_name: &str, path: &Path) -> String {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let names: Vec<&str> = format_name.split(',').map(str::trim).collect();
    if names.contains(&"mp4") || names.contains(&"mov") {
        return if ext == "mov" { "mov" } else { "mp4" }.into();
    }
    if names.contains(&"matroska") || names.contains(&"webm") {
        return if ext == "webm" { "webm" } else { "matroska" }.into();
    }
    names.first().copied().unwrap_or("").to_string()
}

/// Parses `ffprobe -print_format json -show_format -show_streams` output.
/// Returns the duration and the format. Ignores cover-art pictures.
pub fn parse_ffprobe(json: &str, path: &Path) -> Result<(Micros, MediaFormat), MediaError> {
    let name = display_name(path);
    let v: Value = serde_json::from_str(json).map_err(|_| MediaError::Unreadable(name.clone()))?;
    let format = v
        .get("format")
        .ok_or(MediaError::Unreadable(name.clone()))?;
    let streams = v
        .get("streams")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let is_pic = |s: &Value| {
        s.get("disposition")
            .and_then(|d| d.get("attached_pic"))
            .and_then(num_u64)
            == Some(1)
    };
    let video = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(Value::as_str) == Some("video") && !is_pic(s));
    let audio = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(Value::as_str) == Some("audio"));
    if video.is_none() && audio.is_none() {
        return Err(MediaError::NoStreams(name));
    }
    let codec = |s: Option<&Value>| {
        s.and_then(|s| s.get("codec_name"))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let tracks = subtitle_tracks(&streams);
    let mut f = MediaFormat {
        audio_tracks: Some(audio_tracks(&streams)),
        subtitle_tracks: Some(tracks),
        picture_tracks: picture_tracks(&streams),
        container: normalize_container(
            format
                .get("format_name")
                .and_then(Value::as_str)
                .unwrap_or(""),
            path,
        ),
        vcodec: codec(video),
        acodec: codec(audio),
        ..MediaFormat::default()
    };
    f.spherical = Some(video.is_some_and(spherical_of));
    f.pose = video.and_then(spherical_pose);
    if f.spherical == Some(true)
        && f.pose.is_none()
        && (f.container == "mp4" || f.container == "mov")
    {
        f.pose = crate::spherical::read_pose(path);
    }
    if let Some(s) = video {
        f.width = s.get("width").and_then(num_u64).unwrap_or(0) as u32;
        f.height = s.get("height").and_then(num_u64).unwrap_or(0) as u32;
        if f.width == 0 || f.height == 0 {
            return Err(MediaError::Unreadable(name));
        }
        f.fps = ["avg_frame_rate", "r_frame_rate"]
            .iter()
            .filter_map(|k| s.get(*k).and_then(Value::as_str).and_then(Fps::parse))
            .find(|r| r.as_f64() > 0.0 && r.as_f64() <= 1000.0);
        f.bit_rate = s
            .get("bit_rate")
            .and_then(num_u64)
            .or_else(|| format.get("bit_rate").and_then(num_u64));
    }
    if let Some(s) = audio {
        f.audio_bit_rate = s.get("bit_rate").and_then(num_u64);
        f.sample_rate = s.get("sample_rate").and_then(num_u64).map(|n| n as u32);
        f.channels = s.get("channels").and_then(num_u64).map(|n| n as u32);
    }
    let duration = format
        .get("duration")
        .and_then(num_f64)
        .or_else(|| {
            video
                .or(audio)
                .and_then(|s| s.get("duration"))
                .and_then(num_f64)
        })
        .filter(|d| d.is_finite() && *d > 0.0)
        .ok_or(MediaError::NoDuration(name))?;
    if f.has_video() && f.fps.is_none() {
        f.fps = Fps::new(30, 1);
    }
    Ok((Micros::from_secs_f64(duration), f))
}

/// The file name shown to users. Control characters and text-direction overrides (which
/// could make a name look like another) are shown as U+FFFD.
pub fn display_name(path: &Path) -> String {
    let raw = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    sanitize_for_display(&raw)
}

/// Replaces control characters and bidirectional overrides/isolates with U+FFFD.
pub fn sanitize_for_display(s: &str) -> String {
    s.chars()
        .map(|c| {
            let bidi = matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
            if c.is_control() || bidi {
                '\u{FFFD}'
            } else {
                c
            }
        })
        .collect()
}

/// Runs ffprobe on `path` and builds a [`MediaItem`].
pub fn probe(
    runner: &dyn Runner,
    ffprobe: &Path,
    path: &Path,
    id: MediaId,
) -> Result<MediaItem, MediaError> {
    probe_within(runner, ffprobe, path, id, PROBE_TIMEOUT)
}

/// [`probe`] with a custom time limit.
pub fn probe_within(
    runner: &dyn Runner,
    ffprobe: &Path,
    path: &Path,
    id: MediaId,
    timeout: std::time::Duration,
) -> Result<MediaItem, MediaError> {
    let name = display_name(path);
    if !path.is_file() {
        return Err(MediaError::NotAFile(name));
    }
    let abs = std::path::absolute(path).map_err(|_| MediaError::NotAFile(name.clone()))?;
    let mut args = argv([
        "-v",
        "error",
        "-protocol_whitelist",
        "file,pipe",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
    ]);
    args.push(file_arg(&abs));
    let out = runner.run_within(ffprobe, &args, timeout).map_err(|e| {
        if e.kind() == std::io::ErrorKind::TimedOut {
            MediaError::TooSlow(name.clone())
        } else {
            MediaError::Ffprobe(e.to_string())
        }
    })?;
    if !out.success {
        return Err(MediaError::Unreadable(name));
    }
    let (duration, format) = parse_ffprobe(&String::from_utf8_lossy(&out.stdout), &abs)?;
    Ok(MediaItem {
        id,
        stat: FileStat::of(&abs),
        path: abs,
        name,
        duration,
        format,
        missing: false,
        status: MediaStatus::Ready,
        proxy: ProxyState::None,
        from: None,
    })
}

#[cfg(test)]
pub(crate) mod tests;
