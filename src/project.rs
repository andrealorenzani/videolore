// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The project (media list, video track, music track, mix, subtitles) and its `.vlproj`
//! JSON file.
//!
//! Files are untrusted input: size-limited, schema-versioned, and every id is validated
//! before use. Saving is atomic (temporary file, fsync, rename). Schema 1 files (videolore
//! 0.1.x) are migrated in memory; files from a newer version are refused untouched.

use crate::base::io::read_limited;
use crate::camera::CameraPaths;
use crate::media::{MediaFormat, MediaId, MediaItem};
use crate::music::{Mix, MusicTrack};
use crate::subtitles::{self, Subtitles};
use crate::text::{TextItem, Texts};
use crate::time::Micros;
use crate::timeline::Timeline;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

mod order;
pub use order::ClipRows;
#[cfg(test)]
mod order_tests;
#[cfg(test)]
mod v12_tests;
mod v13;
#[cfg(test)]
mod v13_tests;
#[cfg(test)]
mod v14_tests;
#[cfg(test)]
mod v15_tests;
#[cfg(test)]
mod v17_tests;
#[cfg(test)]
mod v18_tests;
pub use v13::Conversion;
mod v9;

/// Schema written by this version (10 since 2.0.3: text readability and box height; 9 since 1.6.1: every whole-video effect is a copy on each clip,
/// edge fades are flags of the clips; 8 since 1.6.0: Apply LUT paths; 7 since 1.5.0: Change aspect, Scale and Move with
/// keyframes; 6 since 1.4.0: text widths; 5 since 1.3.0: text items and 360 anchors; 4 since 1.2.6: subtitle sizes, the 360° switch and
/// the camera paths; 3 since 1.2.0: clip volumes, fades at the video's edges, subtitle
/// positions, subtitle tracks of media; 12 since 2.1.0: text shadows and the subtitle
/// style settings; 14 since 2.3.0: overlap media, no crop; 18 since 4.1.0: timer items and clip
/// vignettes). 13 is converted in memory when it is opened (`v13`).
pub const SCHEMA_VERSION: u64 = 18;
/// Oldest schema that can still be opened (0.1.x).
pub const OLDEST_SCHEMA: u64 = 1;
pub const MAX_PROJECT_BYTES: u64 = 96 * 1024 * 1024;
/// Largest copy of one LUT kept in a project, and all copies together (REQ-293, ADR-191).
pub const MAX_LUT_COPY: usize = 20 * 1024 * 1024;
pub const MAX_LUT_COPIES: usize = 64 * 1024 * 1024;
pub const EXTENSION: &str = "vlproj";

/// True for a file with the project extension (by name only; the file is not read).
pub fn is_project_path(p: &std::path::Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

/// Everything an edit can change: what undo/redo snapshots.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Edit {
    pub timeline: Timeline,
    pub music: MusicTrack,
    pub subtitles: Subtitles,
    pub mix: Mix,
    /// Points of view of the 360 sources (source time).
    pub camera: CameraPaths,
    /// Text items on the timeline (1.3.0).
    pub texts: Texts,
}

/// In-memory project.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Project {
    pub media: Vec<MediaItem>,
    pub timeline: Timeline,
    pub music: MusicTrack,
    pub subtitles: Subtitles,
    pub mix: Mix,
    pub camera: CameraPaths,
    pub texts: Texts,
    pub next_media_id: u64,
    /// The picture-based subtitle track the player draws: the media and the track's ordinal
    /// (REQ-253). Never saved; the editor leaves it empty.
    pub picture_sub: Option<(MediaId, u8)>,
    /// What the conversion of a project of format 13 or older changed when it was opened
    /// (REQ-332). Never saved; the opening shows it once.
    pub converted: Option<Conversion>,
}

/// The saved content of a project (for "unsaved changes" detection): media that finished
/// analysing plus the edit. Transient state (analysis, proxies) is not part of it.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectDoc {
    media: Vec<(MediaId, PathBuf, String, Micros, MediaFormat)>,
    edit: Edit,
}

impl ProjectDoc {
    /// Records the subtitle tracks found by a later check of a file (the project does not
    /// become "unsaved" because of it).
    pub fn set_subtitle_tracks(&mut self, id: MediaId, tracks: Vec<crate::media::SubtitleTrack>) {
        if let Some(m) = self.media.iter_mut().find(|m| m.0 == id) {
            m.4.subtitle_tracks = Some(tracks);
        }
    }

    /// Records the audio tracks found by a later check of a file (REQ-340, REQ-186).
    pub fn set_audio_tracks(&mut self, id: MediaId, tracks: Vec<crate::media::AudioTrack>) {
        if let Some(m) = self.media.iter_mut().find(|m| m.0 == id) {
            m.4.audio_tracks = Some(tracks);
        }
    }

    /// Records the new analysis of a file that changed on disk (the project does not become
    /// "unsaved" because of it).
    pub fn set_media(&mut self, id: MediaId, duration: Micros, format: MediaFormat) {
        if let Some(m) = self.media.iter_mut().find(|m| m.0 == id) {
            m.3 = duration;
            m.4 = format;
        }
    }

    /// Records what a later check of a file found about spherical information (the
    /// project does not become "unsaved" because of it).
    pub fn set_spherical(&mut self, id: MediaId, spherical: bool) {
        if let Some(m) = self.media.iter_mut().find(|m| m.0 == id) {
            m.4.spherical = Some(spherical);
        }
    }
}

impl Project {
    /// A copy of the editable part.
    pub fn edit(&self) -> Edit {
        Edit {
            timeline: self.timeline.clone(),
            music: self.music.clone(),
            subtitles: self.subtitles.clone(),
            mix: self.mix,
            camera: self.camera.clone(),
            texts: self.texts.clone(),
        }
    }

    /// Replaces the editable part.
    pub fn set_edit(&mut self, e: Edit) {
        self.timeline = e.timeline;
        self.music = e.music;
        self.subtitles = e.subtitles;
        self.mix = e.mix;
        self.camera = e.camera;
        self.texts = e.texts;
    }

    /// What would be saved.
    pub fn doc(&self) -> ProjectDoc {
        ProjectDoc {
            media: self
                .media
                .iter()
                .filter(|m| m.is_ready())
                .map(|m| {
                    (
                        m.id,
                        m.path.clone(),
                        m.name.clone(),
                        m.duration,
                        m.format.clone(),
                    )
                })
                .collect(),
            edit: self.edit(),
        }
    }

    pub fn media(&self, id: MediaId) -> Option<&MediaItem> {
        self.media.iter().find(|m| m.id == id)
    }

    /// Reserves a new media id.
    pub fn new_media_id(&mut self) -> MediaId {
        self.next_media_id += 1;
        MediaId(self.next_media_id)
    }

    /// Adds an already probed media item (its id must come from [`Self::new_media_id`]).
    pub fn add_media(&mut self, item: MediaItem) {
        self.media.push(item);
    }
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ProjectError {
    #[error("{0}")]
    Io(String),
    #[error("the project file is larger than 16 MiB")]
    TooLarge,
    #[error("not a valid project file: {0}")]
    Invalid(String),
    #[error("project schema version {0} is not supported by this version of videolore")]
    UnsupportedSchema(u64),
    #[error(
        "this project was saved by a newer version of videolore (format {0}): update videolore to open it"
    )]
    TooNew(u64),
}

fn io_err(e: std::io::Error) -> ProjectError {
    ProjectError::Io(e.to_string())
}

#[derive(Serialize, Deserialize)]
struct MediaEntry {
    id: MediaId,
    path_abs: PathBuf,
    #[serde(default)]
    path_rel: Option<PathBuf>,
    name: String,
    duration: Micros,
    format: MediaFormat,
    /// Size and modification time at the last analysis (schema 11, REQ-186); absent =
    /// unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file_size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    modified_ms: Option<i64>,
    /// A project imported as media (schema 16, REQ-371): its file, absolute and relative.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from_abs: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from_rel: Option<PathBuf>,
}

#[derive(Serialize, Deserialize)]
struct ProjectFile {
    schema_version: u64,
    next_media_id: u64,
    media: Vec<MediaEntry>,
    timeline: Timeline,
    // Added in schema 2; absent (= empty / defaults) in schema 1 files.
    #[serde(default)]
    music: MusicTrack,
    #[serde(default)]
    mix: Mix,
    #[serde(default)]
    subtitles: Subtitles,
    // Added in schema 4; absent (= no points of view) before.
    #[serde(default, skip_serializing_if = "CameraPaths::is_empty")]
    camera: CameraPaths,
    // Added in schema 5; absent (= no text items) before.
    #[serde(default)]
    texts: Vec<TextItem>,
    // Added in 2.0.4 (REQ-293): the LUT files used, so a project still works when they are gone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    lut_copies: Vec<LutCopy>,
}

/// A copy of a LUT file kept in the project: its path as used by the clips and its table
/// as normalised `.cube` text.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct LutCopy {
    path: String,
    cube: String,
}

/// Relative path from directory `from` to `to` (both absolute); `None` across roots.
pub fn relative_path(from: &Path, to: &Path) -> Option<PathBuf> {
    let f: Vec<Component> = from.components().collect();
    let t: Vec<Component> = to.components().collect();
    let common = f.iter().zip(&t).take_while(|(a, b)| a == b).count();
    if common == 0 {
        return None;
    }
    let mut out = PathBuf::new();
    for _ in common..f.len() {
        out.push("..");
    }
    for c in &t[common..] {
        out.push(c.as_os_str());
    }
    Some(out)
}

fn project_dir(path: &Path) -> PathBuf {
    crate::base::io::parent_dir(path)
}

/// Serialises the project for `path` (relative paths are computed against its folder).
pub fn to_json(project: &Project, path: &Path) -> Result<String, ProjectError> {
    let dir = project_dir(path);
    let file = ProjectFile {
        schema_version: SCHEMA_VERSION,
        next_media_id: project.next_media_id,
        media: project
            .media
            .iter()
            .filter(|m| m.is_ready())
            .map(|m| MediaEntry {
                id: m.id,
                path_abs: m.path.clone(),
                path_rel: relative_path(&dir, &m.path),
                name: m.name.clone(),
                duration: m.duration,
                format: m.format.clone(),
                file_size: m.stat.map(|s| s.size),
                modified_ms: m.stat.map(|s| s.modified_ms),
                from_abs: m.from.clone(),
                from_rel: m.from.as_ref().and_then(|f| relative_path(&dir, f)),
            })
            .collect(),
        timeline: project.timeline.clone(),
        music: project.music.clone(),
        mix: project.mix,
        subtitles: project.subtitles.clone(),
        camera: project.camera.clone(),
        texts: project.texts.items.clone(),
        lut_copies: lut_copies(&project.timeline),
    };
    serde_json::to_string_pretty(&file).map_err(|e| ProjectError::Invalid(e.to_string()))
}

/// The LUT tables the clips use, to be kept in the project (REQ-293): each file once, when it
/// can be read now (or is already embedded); copies over 20 MB or beyond 64 MB in all are left
/// out, the path alone is kept for them.
fn lut_copies(tl: &Timeline) -> Vec<LutCopy> {
    let mut paths: Vec<&String> = tl.clip_luts.iter().map(|l| &l.path).collect();
    paths.sort();
    paths.dedup();
    let mut total = 0;
    let mut out = Vec::new();
    for p in paths {
        let Ok(lut) = crate::lut::cached(p) else {
            continue;
        };
        // above 20 MB of text the project keeps only the path (REQ-301)
        let len = lut.cube_len();
        if len > MAX_LUT_COPY || total + len > MAX_LUT_COPIES {
            continue;
        }
        let cube = lut.to_cube();
        total += len;
        out.push(LutCopy {
            path: p.clone(),
            cube,
        });
    }
    out
}

/// Atomically writes `contents` to `path`: temp file in the same folder, fsync, rename.
pub fn write_atomic(path: &Path, contents: &[u8]) -> Result<(), ProjectError> {
    crate::base::io::write_atomic(path, contents).map_err(io_err)
}

/// Saves the project to `path`.
pub fn save(project: &Project, path: &Path) -> Result<(), ProjectError> {
    let json = to_json(project, path)?;
    write_atomic(path, json.as_bytes())
}

fn invalid(msg: &str) -> ProjectError {
    ProjectError::Invalid(msg.to_string())
}

/// Takes the `size` of every text out of a project of schema 5 or older (a text of 1.4.0
/// has a `width` instead) and gives each a placeholder width.
fn take_legacy_text_sizes(value: &mut serde_json::Value) -> Result<Vec<u16>, ProjectError> {
    let Some(items) = value.get_mut("texts").and_then(|t| t.as_array_mut()) else {
        return Ok(Vec::new());
    };
    let mut sizes = Vec::with_capacity(items.len());
    for t in items {
        let Some(obj) = t.as_object_mut() else {
            return Err(invalid("text item is not an object"));
        };
        let size = obj
            .remove("size")
            .and_then(|v| v.as_u64())
            .and_then(|v| u16::try_from(v).ok())
            .filter(|v| (subtitles::SIZE_MIN..=subtitles::SIZE_MAX).contains(v))
            .ok_or_else(|| invalid("text item with an invalid place or size"))?;
        obj.insert("width".into(), crate::text::DEFAULT_WIDTH.into());
        sizes.push(size);
    }
    Ok(sizes)
}

/// Gives a text of 1.3.0 the width (and for a text fixed to the sphere the height) that
/// keep its look (REQ-123, ADR-088).
fn migrate_text(item: &mut crate::text::TextItem, old_size: u16) {
    item.width = crate::text::legacy_width(&item.text, old_size);
    if let Some(a) = item.anchor.as_mut() {
        a.height_cd =
            crate::text::legacy_anchor_height(&item.text, a.height_cd, a.width_cd, old_size);
    }
}

/// What opening a project saved before 2.0.3 (format 9 or older) did to its text items
/// (REQ-167): their sizes are measured again and they lose the old outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextMigration {
    /// Text items of the project.
    pub texts: usize,
    /// Text items whose size changed (measured on a 1920x1080 picture).
    pub resized: usize,
}

impl TextMigration {
    /// The one message of REQ-167.
    pub fn message(&self) -> String {
        let n = self.resized;
        format!(
            "This project is from an older version: {n} text {} changed size and the text{} lost {} black outline (choose Outline to bring it back)",
            if n == 1 { "item" } else { "items" },
            if self.texts == 1 { "" } else { "s" },
            if self.texts == 1 { "its" } else { "their" },
        )
    }
}

/// Counts the text items that change size now that their font is measured, and so the ones
/// whose 2.0.2 estimate was different (REQ-167).
fn text_migration(texts: &Texts) -> Option<TextMigration> {
    if texts.items.is_empty() {
        return None;
    }
    let resized = texts
        .items
        .iter()
        .filter(|t| {
            let new = crate::text::layout(t, 1920, 1080).px.floor() as u32;
            new != crate::text::legacy_fit_px(t, 1920, 1080)
        })
        .count();
    Some(TextMigration {
        texts: texts.items.len(),
        resized,
    })
}

/// The file stored as `abs` with the relative path `rel` from the project folder `dir`:
/// the absolute one when it is there, else the relative one.
fn find_file(abs: &Path, rel: Option<&Path>, dir: &Path) -> Option<PathBuf> {
    if abs.is_absolute() && abs.is_file() {
        return Some(abs.to_path_buf());
    }
    rel.filter(|r| r.is_relative())
        .map(|r| dir.join(r))
        .filter(|p| p.is_file())
        .and_then(|p| std::path::absolute(p).ok())
}

/// Parses and validates project JSON. `dir` is the project's folder (for relative paths).
/// Returns the project and the names of sources that could not be found.
pub fn from_json(json: &str, dir: &Path) -> Result<(Project, Vec<String>), ProjectError> {
    from_json_noted(json, dir).map(|(p, m, _)| (p, m))
}

/// [`from_json`] that also says what changed in the text items of a project saved before
/// 2.0.3 (`None` for a newer file or one without text items).
pub fn from_json_noted(
    json: &str,
    dir: &Path,
) -> Result<(Project, Vec<String>, Option<TextMigration>), ProjectError> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| ProjectError::Invalid(e.to_string()))?;
    let version = value
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| invalid("missing schema_version"))?;
    if version > SCHEMA_VERSION {
        return Err(ProjectError::TooNew(version));
    }
    if version < OLDEST_SCHEMA {
        return Err(ProjectError::UnsupportedSchema(version));
    }
    let mut value = value;
    // texts of 1.3.0 and before have a size, not a width: read it aside (ADR-088)
    let legacy_sizes = if version < 6 {
        take_legacy_text_sizes(&mut value)?
    } else {
        Vec::new()
    };
    // the whole-video effects of 1.6.0 and before are read aside (REQ-149, ADR-124)
    let legacy = if version < 9 {
        Some(v9::Legacy::take(&mut value)?)
    } else {
        None
    };
    let mut file: ProjectFile =
        serde_json::from_value(value).map_err(|e| ProjectError::Invalid(e.to_string()))?;
    for (item, size) in file.texts.iter_mut().zip(legacy_sizes) {
        migrate_text(item, size);
    }
    // the shadows and the style settings of 2.1.0 are brought inside their ranges (REQ-311)
    for item in &mut file.texts {
        item.shadow = item.shadow.clamped();
    }
    file.subtitles.style = file.subtitles.style.clamped();
    // the LUT copies of the project are checked and made known (REQ-293): a copy that is not a
    // valid table is dropped, and the sizes are limited
    let mut copied = 0;
    for c in &file.lut_copies {
        copied += c.cube.len();
        if c.cube.len() > MAX_LUT_COPY || copied > MAX_LUT_COPIES || !crate::lut::path_ok(&c.path) {
            continue;
        }
        if let Ok(lut) = crate::lut::parse(c.cube.as_bytes()) {
            crate::lut::embed(&c.path, lut);
        }
    }

    let mut ids = BTreeSet::new();
    let mut missing = Vec::new();
    let mut media = Vec::with_capacity(file.media.len());
    for e in file.media {
        if !ids.insert(e.id) {
            return Err(invalid("duplicate media id"));
        }
        if e.duration <= Micros::ZERO {
            return Err(invalid("media with a non-positive duration"));
        }
        let found = find_file(&e.path_abs, e.path_rel.as_deref(), dir);
        // the source of an imported project, at its stored place or beside the project
        // (a stored path that is not absolute is read from the project's folder)
        let from = e
            .from_abs
            .as_ref()
            .map(|abs| find_file(abs, e.from_rel.as_deref(), dir).unwrap_or_else(|| dir.join(abs)));
        // The stored name is only shown: hostile characters are neutralised, length capped.
        let name = if e.name.is_empty() {
            crate::media::display_name(&e.path_abs)
        } else {
            crate::media::sanitize_for_display(&e.name.chars().take(255).collect::<String>())
        };
        // the video of an imported project is made again from its source: not reported here
        if found.is_none() && from.is_none() {
            missing.push(name.clone());
        }
        let mut format = e.format;
        // subtitle track descriptions come from the file: made safe, never refused
        format.subtitle_tracks = format.subtitle_tracks.map(|v| {
            v.into_iter()
                .take(crate::media::MAX_SUBTITLE_TRACKS)
                .map(crate::media::SubtitleTrack::sanitised)
                .collect()
        });
        format.audio_tracks = format.audio_tracks.map(|v| {
            v.into_iter()
                .take(crate::media::MAX_AUDIO_TRACKS)
                .map(crate::media::AudioTrack::sanitised)
                .collect()
        });
        format.picture_tracks = std::mem::take(&mut format.picture_tracks)
            .into_iter()
            .take(crate::media::MAX_SUBTITLE_TRACKS)
            .filter_map(crate::media::PictureTrack::sanitised)
            .collect();
        media.push(MediaItem {
            id: e.id,
            path: found.clone().unwrap_or(e.path_abs),
            name,
            duration: e.duration,
            format,
            stat: match (e.file_size, e.modified_ms) {
                (Some(size), Some(modified_ms)) => {
                    Some(crate::media::FileStat { size, modified_ms })
                }
                _ => None,
            },
            missing: found.is_none(),
            status: Default::default(),
            proxy: Default::default(),
            from,
        });
    }

    let mut timeline = file.timeline;
    let mut clip_ids = BTreeSet::new();
    for c in &timeline.clips {
        if !clip_ids.insert(c.id) {
            return Err(invalid("duplicate clip id"));
        }
        let m = media
            .iter()
            .find(|m| m.id == c.media)
            .ok_or_else(|| invalid("clip refers to an unknown media id"))?;
        if c.src_in < Micros::ZERO || c.src_out <= c.src_in || c.src_out > m.duration {
            return Err(invalid("clip range outside its source"));
        }
        if !(crate::timeline::MIN_SPEED..=crate::timeline::MAX_SPEED).contains(&c.speed) {
            return Err(invalid("clip speed outside 50% to 200%"));
        }
        if c.volume > crate::timeline::FULL_VOLUME {
            return Err(invalid("clip volume above 100%"));
        }
    }
    for (a, b) in &timeline.fades {
        if !clip_ids.contains(a) || !clip_ids.contains(b) {
            return Err(invalid("fade refers to an unknown clip"));
        }
    }
    let mut mix = file.mix;
    if mix.video_volume > 100 || mix.music_volume > 100 {
        return Err(invalid("volume above 100%"));
    }
    validate_frames(&mut timeline, &media);
    validate_audio_tracks(&mut timeline, &media, &mut missing);
    validate_clip_effects(&mut timeline, &media, &mut missing);
    if let Some(old) = legacy {
        v9::apply(&mut timeline, &mut mix, old, &mut missing);
    }
    validate_luts(&mut timeline, &mut missing);
    let mut music = file.music;
    validate_music(&mut music, &media)?;
    let mut subs = file.subtitles;
    validate_subtitles(&mut subs, &media)?;
    let mut camera = file.camera;
    camera
        .validate(|m| media.iter().find(|x| x.id == m).map(|x| x.duration))
        .map_err(invalid)?;
    // an own camera path of a clip that is not there (a damaged file) is left out
    camera.retain_clips(|c| timeline.clips.iter().any(|x| x.id.0 == c));
    // a text maximum outside 2 to 50 % (format 13, REQ-323) is dropped with a note: the text
    // goes back to the default cap
    let mut items = file.texts;
    let mut bad_max = false;
    for t in &mut items {
        if t.max_size
            .is_some_and(|m| !(crate::text::MAX_SIZE_MIN..=crate::text::MAX_SIZE_MAX).contains(&m))
        {
            t.max_size = None;
            bad_max = true;
        }
    }
    if bad_max {
        missing.push("A text size maximum outside 2 to 50 was removed".to_string());
    }
    let texts = Texts {
        next_id: items.iter().map(|t| t.id.0).max().unwrap_or(0),
        items,
    };
    texts.validate().map_err(|m| invalid(&m))?;
    let max_clip = clip_ids.iter().map(|c| c.0).max().unwrap_or(0);
    let max_media = ids.iter().map(|m| m.0).max().unwrap_or(0);
    let mut project = Project {
        media,
        timeline,
        music,
        subtitles: subs,
        mix,
        camera,
        texts,
        next_media_id: file.next_media_id.max(max_media),
        picture_sub: None,
        converted: None,
    };
    project.timeline.next_clip_id = project.timeline.next_clip_id.max(max_clip);
    // format 13 and older: Crop is dropped and picture items become overlaps (REQ-330, 332)
    if version < 14 {
        project.converted = v13::convert(&mut project);
    }
    validate_overlaps(&mut project.timeline, &mut missing);
    project.repair_orders(&mut missing);
    let note = (version < 10)
        .then(|| text_migration(&project.texts))
        .flatten();
    Ok((project, missing, note))
}

/// Checks the overlaps of the clips (REQ-057): an entry of a clip that is not there, an overlap
/// of an unknown kind, with no length, outside its clip, with a number outside its range, a
/// repeated id, or more than the limit per clip is dropped; the count goes in one line. The
/// next id is moved past the ids in use.
fn validate_overlaps(tl: &mut crate::timeline::Timeline, notes: &mut Vec<String>) {
    let entries = std::mem::take(&mut tl.clip_overlaps);
    let mut seen = BTreeSet::new();
    let mut dropped = 0usize;
    for e in entries {
        let Some(clip) = tl.get(e.clip).copied() else {
            dropped += e.items.len();
            continue;
        };
        let len = clip.len();
        let mut keep = Vec::new();
        for o in e.items {
            let ok =
                keep.len() < crate::overlap::MAX_PER_CLIP && o.is_valid(len) && seen.insert(o.id);
            if ok {
                keep.push(o);
            } else {
                dropped += 1;
            }
        }
        let mut all = tl.overlaps_of(e.clip).to_vec();
        all.extend(keep);
        tl.put_overlaps(e.clip, all);
    }
    if let Some(top) = tl.overlap_ids().into_iter().max() {
        tl.next_overlap_id = tl.next_overlap_id.max(top + 1);
    }
    if dropped > 0 {
        notes.push(format!("{dropped} damaged overlap(s) were removed"));
    }
}

/// A clip's audio track the file does not have (or a track above the first when the file was
/// not analysed) goes back to the first one; the count goes in one line (ADR-245).
fn validate_audio_tracks(
    tl: &mut crate::timeline::Timeline,
    media: &[MediaItem],
    notes: &mut Vec<String>,
) {
    let mut reset = 0usize;
    for c in tl.clips.iter_mut().filter(|c| c.audio_track != 0) {
        let count = media
            .iter()
            .find(|m| m.id == c.media)
            .and_then(|m| m.format.audio_tracks.as_ref())
            .map_or(1, Vec::len);
        if usize::from(c.audio_track) >= count {
            c.audio_track = 0;
            reset += 1;
        }
    }
    if reset > 0 {
        notes.push(format!("{reset} clip track choices reset"));
    }
}

/// The added tracks, Reverse bullet time and cross dissolves of format 17 (REQ-378..387):
/// what the clip cannot have is left out with a note, and the rest of the file is kept.
fn validate_clip_effects(
    tl: &mut crate::timeline::Timeline,
    media: &[MediaItem],
    notes: &mut Vec<String>,
) {
    let (mut tracks, mut effects) = (0usize, 0usize);
    for c in &mut tl.clips {
        c.vignette = c.vignette.map(crate::vignette::Vignette::clamped);
        let m = media.iter().find(|m| m.id == c.media);
        let count = m
            .and_then(|m| m.format.audio_tracks.as_ref())
            .map_or(1, Vec::len);
        let main = c.audio_track;
        let before = c.added_tracks.as_slice().len();
        c.added_tracks
            .retain(|t| t.ordinal != main && usize::from(t.ordinal) < count);
        tracks += before - c.added_tracks.as_slice().len();
        if let Some(b) = c.bullet {
            if c.speed != crate::timeline::NORMAL_SPEED || b.check(c.src_in, c.src_out).is_err() {
                c.bullet = None;
                effects += 1;
            } else if let Some(m) = m
                && !m.format.is_360()
            {
                if let Some(b) = &mut c.bullet {
                    b.off = true;
                }
                notes.push(format!(
                    "Reverse bullet time is not drawn: {} is not a 360 video",
                    m.name
                ));
            }
        }
    }
    tl.tidy_dissolves();
    if tracks > 0 {
        notes.push(format!("{tracks} added audio track(s) were removed"));
    }
    if effects > 0 {
        notes.push(format!(
            "{effects} damaged Reverse bullet time effect(s) were removed"
        ));
    }
}

/// Corrects damaged Change aspect, Scale and Move values without refusing the file
/// (REQ-132): values are brought inside their limits, keys outside the media are dropped, equal times keep the first key, at most 200
/// keys per path stay, entries of unknown clips and empty entries are removed.
fn validate_frames(tl: &mut crate::timeline::Timeline, media: &[MediaItem]) {
    use crate::keyframes::sanitise;
    let entries = std::mem::take(&mut tl.clip_frames);
    let mut seen = BTreeSet::new();
    for mut e in entries {
        let Some(c) = tl.get(e.clip).copied() else {
            continue;
        };
        if !seen.insert(e.clip) {
            continue;
        }
        let limit = media
            .iter()
            .find(|m| m.id == c.media)
            .map_or(c.src_out, |m| m.duration);
        for k in &mut e.scale {
            k.v.clamp();
        }
        for k in &mut e.moved {
            clamp_pos(&mut k.v);
        }
        sanitise(&mut e.scale, limit);
        sanitise(&mut e.moved, limit);
        tl.put_frames(e);
    }
}

/// Checks the Apply LUT paths (REQ-137): an entry that is empty, longer than 4096
/// characters, holds a NUL, or belongs to an unknown clip is removed with a note; a file
/// that is not there is reported like a missing source (the project still opens, REQ-136).
fn validate_luts(tl: &mut crate::timeline::Timeline, notes: &mut Vec<String>) {
    use crate::timeline::FrameTarget;
    let mut check = |p: &str| -> bool {
        if !crate::lut::path_ok(p) {
            notes.push("A damaged colour (LUT) entry was removed".to_string());
            return false;
        }
        if !Path::new(p).exists() {
            let note = format!("{} (colour LUT file)", crate::lut::display_name(p));
            // one file on several clips (a whole-video LUT) is named once
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
        true
    };
    let entries = std::mem::take(&mut tl.clip_luts);
    let mut seen = BTreeSet::new();
    for e in entries {
        if tl.get(e.clip).is_none() || !seen.insert(e.clip) {
            continue;
        }
        if check(&e.path) {
            let _ = tl.set_lut(FrameTarget::Clip(e.clip), Some(e.path));
        }
    }
}

fn clamp_pos(p: &mut crate::base::pos::Pos) {
    p.x = p.x.min(crate::base::pos::POS_MAX);
    p.y = p.y.min(crate::base::pos::POS_MAX);
}

fn validate_music(music: &mut MusicTrack, media: &[MediaItem]) -> Result<(), ProjectError> {
    let mut ids = BTreeSet::new();
    for c in &music.clips {
        if !ids.insert(c.id) {
            return Err(invalid("duplicate music clip id"));
        }
        let m = media
            .iter()
            .find(|m| m.id == c.media)
            .ok_or_else(|| invalid("music clip refers to an unknown media id"))?;
        if m.has_video() {
            return Err(invalid("music clip refers to a video file"));
        }
        if c.src_in < Micros::ZERO
            || c.src_out <= c.src_in
            || c.src_out > m.duration
            || c.start < Micros::ZERO
        {
            return Err(invalid("music clip range outside its source"));
        }
    }
    music.clips.sort_by_key(|c| (c.start, c.id));
    if music.clips.windows(2).any(|w| w[0].end() > w[1].start) {
        return Err(invalid("music clips overlap"));
    }
    music.next_id = music
        .next_id
        .max(ids.iter().map(|i| i.0).max().unwrap_or(0));
    Ok(())
}

fn validate_subtitles(subs: &mut Subtitles, media: &[MediaItem]) -> Result<(), ProjectError> {
    let mut ids = BTreeSet::new();
    let mut words = 0usize;
    for l in &subs.lines {
        if !ids.insert(l.id) {
            return Err(invalid("duplicate subtitle id"));
        }
        if !media.iter().any(|m| m.id == l.media) {
            return Err(invalid("subtitle refers to an unknown media id"));
        }
        if l.start < Micros::ZERO || l.end <= l.start {
            return Err(invalid("subtitle with an invalid time range"));
        }
        if l.text.chars().count() > subtitles::MAX_TEXT {
            return Err(invalid("subtitle text too long"));
        }
        if l.position.is_some_and(|p| !p.is_valid()) {
            return Err(invalid("subtitle position outside the picture"));
        }
        if l.size
            .is_some_and(|v| !(subtitles::SIZE_MIN..=subtitles::SIZE_MAX).contains(&v))
        {
            return Err(invalid("subtitle size outside 25%-400%"));
        }
        if l.anchor.is_some_and(|a| !a.is_valid()) {
            return Err(invalid("subtitle 360 anchor out of range"));
        }
        if l.words
            .iter()
            .any(|w| w.start < l.start || w.end > l.end || w.end < w.start)
        {
            return Err(invalid("subtitle word outside its line"));
        }
        words += l.words.len();
    }
    if words > subtitles::MAX_WORDS {
        return Err(invalid("too many subtitle words"));
    }
    if subs
        .language
        .as_ref()
        .is_some_and(|l| l.len() > 16 || !l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
    {
        return Err(invalid("invalid subtitle language"));
    }
    subs.next_id = subs.next_id.max(ids.iter().map(|i| i.0).max().unwrap_or(0));
    Ok(())
}

/// Loads a project file (a regular file of at most 16 MiB).
pub fn load(path: &Path) -> Result<(Project, Vec<String>), ProjectError> {
    load_noted(path).map(|(p, m, _)| (p, m))
}

/// [`load`] of the project text in `path`, with its relative media paths resolved against
/// `dir` (an autosave copy lives in the cache but belongs to a project elsewhere).
pub fn load_in(path: &Path, dir: &Path) -> Result<(Project, Vec<String>), ProjectError> {
    load_from(path, dir).map(|(p, m, _)| (p, m))
}

/// [`load`] that also returns the note of REQ-167.
pub fn load_noted(
    path: &Path,
) -> Result<(Project, Vec<String>, Option<TextMigration>), ProjectError> {
    load_from(path, &project_dir(path))
}

fn load_from(
    path: &Path,
    dir: &Path,
) -> Result<(Project, Vec<String>, Option<TextMigration>), ProjectError> {
    let bytes = read_limited(path, MAX_PROJECT_BYTES).map_err(|e| match e.kind() {
        std::io::ErrorKind::InvalidData => ProjectError::TooLarge,
        std::io::ErrorKind::InvalidInput => ProjectError::Invalid("not a regular file".into()),
        _ => io_err(e),
    })?;
    let text = String::from_utf8(bytes).map_err(|_| invalid("the file is not UTF-8 text"))?;
    from_json_noted(&text, dir)
}

#[cfg(test)]
pub(crate) mod tests;
