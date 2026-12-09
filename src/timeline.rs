// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The single video track: a contiguous list of clips (no gaps; only the two clips of a cross
//! dissolve overlap) plus the set of boundaries that carry a fade. Every edit is a method
//! returning `Result<_, EditError>`. Where a clip starts and ends on the timeline is
//! decided in one place, [`Timeline::spans`].

use crate::added::{AddedTrack, AddedTracks, MAX_ADDED};
use crate::base::pos::Pos;
use crate::bullet::{Bullet, BulletError};
use crate::frame::{self, FrameAspect, Rgb, Scale, Stack, Track};
use crate::keyframes::{self, Key, KeyError};
use crate::media::{MediaId, MediaItem};
use crate::overlap::Overlap;
use crate::time::Micros;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The usual length of a fade (REQ-274).
pub const MAX_FADE: Micros = Micros(500_000);
/// Shortest fade a user can choose, and the longest (a clip also limits it to half its own
/// length).
pub const MIN_FADE_LEN: Micros = Micros(100_000);
pub const MAX_FADE_LEN: Micros = Micros(10_000_000);

/// How much of each side of a picture was cut away, in whole percents. Crop was removed in
/// 2.3.0 (REQ-283): the type remains only to read a project of format 13 and count the crops
/// it drops (REQ-332); nothing writes or draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Crop {
    pub left: u8,
    pub top: u8,
    pub right: u8,
    pub bottom: u8,
}

impl Crop {
    pub fn is_none(&self) -> bool {
        *self == Crop::default()
    }
}

/// Which clips of a fade at a boundary go through black (REQ-275).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FadeSide {
    /// The clip before fades out and the one after fades in (the default).
    #[default]
    Both,
    /// Only the clip before fades out.
    OutOnly,
    /// Only the clip after fades in.
    InOnly,
}

impl FadeSide {
    pub const ALL: [FadeSide; 3] = [FadeSide::Both, FadeSide::OutOnly, FadeSide::InOnly];
}

fn is_default_len(l: &Micros) -> bool {
    *l == Micros::ZERO
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(transparent)]
pub struct ClipId(pub u64);

/// Full volume of a clip's own sound (percent).
pub const FULL_VOLUME: u8 = 100;

fn full_volume() -> u8 {
    FULL_VOLUME
}

fn black() -> Rgb {
    Rgb::BLACK
}

fn is_black(c: &Rgb) -> bool {
    *c == Rgb::BLACK
}

/// A slice `[src_in, src_out)` of a media item placed on the track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clip {
    pub id: ClipId,
    pub media: MediaId,
    pub src_in: Micros,
    pub src_out: Micros,
    /// Level of the clip's own sound, 0–100 % (1.2.0; absent = 100).
    #[serde(default = "full_volume")]
    pub volume: u8,
    /// The clip's own sound is muted (1.2.0; absent = not muted).
    #[serde(default)]
    pub muted: bool,
    /// Background noise of the clip's own sound is reduced (1.4.0, REQ-114; absent = off).
    #[serde(default)]
    pub clean_audio: bool,
    /// How much of the clean sound is used, 0–100 % (REQ-278; absent = 100). 0 bypasses the
    /// filter.
    #[serde(default = "full_volume", skip_serializing_if = "is_full")]
    pub clean_strength: u8,
    /// Speech is made even in level ("Normalise speech", REQ-279; absent = off).
    #[serde(default, skip_serializing_if = "crate::base::skip::is_false")]
    pub speech_enhance: bool,
    /// Format 13 only: read to be dropped by the loader (REQ-332); never written.
    #[serde(default, skip_serializing)]
    pub crop: Crop,
    /// A fade in from black at this clip's start, used when the clip is the first one
    /// (1.6.1, REQ-083: it belongs to the clip; absent = none).
    #[serde(default, skip_serializing_if = "crate::base::skip::is_false")]
    pub fade_in: bool,
    /// A fade out to black at this clip's end, used when the clip is the last one.
    #[serde(default, skip_serializing_if = "crate::base::skip::is_false")]
    pub fade_out: bool,
    /// Playing speed in thousandths: 1000 = normal, 500..2000 (REQ-281; absent = 1000).
    #[serde(default = "normal_speed", skip_serializing_if = "is_normal_speed")]
    pub speed: u16,
    /// The audio track the clip plays, its ordinal among the file's audio streams (3.1.0,
    /// REQ-340; absent = 0, the first).
    #[serde(default, skip_serializing_if = "crate::base::skip::is_default")]
    pub audio_track: u8,
    /// Reverse bullet time (REQ-378, format 17; absent = none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bullet: Option<Bullet>,
    /// The boundary before this clip is a cross dissolve instead of a fade through colour
    /// (REQ-383; it counts only while that boundary has a fade on both sides).
    #[serde(default, skip_serializing_if = "crate::base::skip::is_false")]
    pub dissolve_in: bool,
    /// The colour a fade in at this clip's start comes from (REQ-385; absent = black).
    #[serde(default = "black", skip_serializing_if = "is_black")]
    pub fade_in_colour: Rgb,
    /// The colour a fade out at this clip's end goes to (absent = black).
    #[serde(default = "black", skip_serializing_if = "is_black")]
    pub fade_out_colour: Rgb,
    /// The audio tracks played besides the main one (REQ-386; absent = none).
    #[serde(default, skip_serializing_if = "AddedTracks::is_empty")]
    pub added_tracks: AddedTracks,
    /// The darkened edges and brightened centre of the picture (4.1.0, REQ-409, format 18;
    /// absent = none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vignette: Option<crate::vignette::Vignette>,
}

/// Normal playing speed, in thousandths.
pub const NORMAL_SPEED: u16 = 1000;
/// Slowest speed of a clip (50 %).
pub const MIN_SPEED: u16 = 500;
/// Fastest speed of a clip (200 %).
pub const MAX_SPEED: u16 = 2000;

fn normal_speed() -> u16 {
    NORMAL_SPEED
}

fn is_normal_speed(v: &u16) -> bool {
    *v == NORMAL_SPEED
}

fn is_full(v: &u8) -> bool {
    *v == FULL_VOLUME
}

impl Clip {
    /// A clip at full volume, not muted.
    pub fn new(id: ClipId, media: MediaId, src_in: Micros, src_out: Micros) -> Clip {
        Clip {
            id,
            media,
            src_in,
            src_out,
            volume: FULL_VOLUME,
            muted: false,
            clean_audio: false,
            clean_strength: FULL_VOLUME,
            crop: Crop::default(),
            speech_enhance: false,
            fade_in: false,
            fade_out: false,
            speed: NORMAL_SPEED,
            audio_track: 0,
            bullet: None,
            dissolve_in: false,
            fade_in_colour: Rgb::BLACK,
            fade_out_colour: Rgb::BLACK,
            added_tracks: AddedTracks::default(),
            vignette: None,
        }
    }

    /// True when the clip's sound is changed (level below 100 % or muted).
    pub fn has_volume(&self) -> bool {
        self.volume != FULL_VOLUME || self.muted
    }

    /// The time map of the clip's Reverse bullet time when it is drawn: the clip plays at
    /// normal speed, has the footage and its file is a 360 video.
    pub fn bullet_map(&self) -> Option<crate::bullet::Map> {
        self.bullet
            .filter(|b| {
                !b.off
                    && self.speed == NORMAL_SPEED
                    && b.check_footage(self.src_in, self.src_out).is_ok()
            })
            .map(|b| b.map(self.src_in))
    }

    /// Length on the timeline: the source length divided by the speed (REQ-281), longer by
    /// the Reverse bullet time (REQ-379).
    pub fn len(&self) -> Micros {
        self.to_timeline(self.src_len())
    }

    /// Length of the source part the clip plays.
    pub fn src_len(&self) -> Micros {
        self.src_out - self.src_in
    }

    fn speed_or_normal(&self) -> i128 {
        i128::from(self.speed.clamp(MIN_SPEED, MAX_SPEED))
    }

    /// Where a source offset from the clip's start is played, as an offset on the timeline.
    pub fn to_timeline(&self, src: Micros) -> Micros {
        if let Some(m) = self.bullet_map() {
            return m.to_out(src);
        }
        if self.speed == NORMAL_SPEED {
            return src;
        }
        Micros((i128::from(src.0) * 1000 / self.speed_or_normal()) as i64)
    }

    /// The source offset played at the timeline offset `tl` from the clip's start.
    pub fn to_src(&self, tl: Micros) -> Micros {
        if let Some(m) = self.bullet_map() {
            return m.to_src(tl);
        }
        if self.speed == NORMAL_SPEED {
            return tl;
        }
        Micros((i128::from(tl.0) * self.speed_or_normal() / 1000) as i64)
    }

    /// Keys (in source time) moved in time so that their distance from the clip's start is
    /// timeline time: the picture effects follow the speed (REQ-281).
    pub fn keys_to_timeline<T: Copy>(&self, keys: &[Key<T>]) -> Vec<Key<T>> {
        keys.iter()
            .map(|k| Key {
                t: self.src_in + self.to_timeline(k.t - self.src_in),
                ..*k
            })
            .collect()
    }

    /// The source instant played `offset` after the clip's start on the timeline.
    pub fn src_at(&self, offset: Micros) -> Micros {
        self.src_in + self.to_src(offset)
    }

    pub fn is_empty(&self) -> bool {
        self.len() <= Micros::ZERO
    }

    /// Length of the fade applied at either end of this clip with the usual length.
    pub fn fade_len(&self) -> Micros {
        self.fade_len_of(MAX_FADE)
    }

    /// Length of the fade at either end of this clip when the chosen length is `chosen`: it
    /// never goes over half the clip (REQ-274).
    pub fn fade_len_of(&self, chosen: Micros) -> Micros {
        chosen.min(Micros(self.len().0 / 2))
    }
}

/// The edge of a clip that is dragged to trim it (REQ-191).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipEdge {
    Start,
    End,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq, Clone)]
pub enum EditError {
    #[error("no such clip")]
    NoSuchClip,
    #[error("no such overlap")]
    NoSuchOverlap,
    #[error("the playhead is not inside a clip")]
    NotInsideClip,
    #[error("'{0}' has no video: audio files go on the music track")]
    NoVideo(String),
    #[error("'{0}' is missing")]
    MissingMedia(String),
    #[error("these clips cannot be merged: they must be adjacent parts of the same file")]
    NotMergeable,
    #[error("invalid range")]
    InvalidRange,
    #[error("no boundary there")]
    NoSuchBoundary,
    #[error("a volume key is from 0 to 100 % inside the clip")]
    VolumeKey,
    #[error("a speed is from 50 % to 200 %")]
    SpeedRange,
    #[error("a fade lasts from 0.1 s to 10 s")]
    FadeLength,
    #[error("that boundary already has a fade")]
    BoundaryTaken,
    #[error("the clipboard is empty")]
    EmptyClipboard,
    #[error("no clip selected")]
    NothingSelected,
    #[error("nothing to undo")]
    NothingToUndo,
    #[error("nothing to redo")]
    NothingToRedo,
    #[error("the timeline is empty")]
    EmptyTimeline,
    #[error("{0}")]
    Key(KeyError),
    #[error("the picture has no such effect")]
    NoSuchEffect,
    #[error("Reverse bullet time: {0}")]
    Bullet(BulletError),
    #[error("Reverse bullet time needs the clip's speed at 100 %")]
    BulletSpeed,
    #[error("that would cut into the footage of Reverse bullet time")]
    BulletFootage,
    #[error("{NO_DISSOLVE}")]
    NoDissolve,
    #[error("a clip has at most 8 added tracks, none of them its main track")]
    AddedTrack,
}

/// Why a boundary cannot be a cross dissolve (REQ-384).
pub const NO_DISSOLVE: &str = "Cross dissolve needs two adjacent clips with a fade on both sides";

/// Merge refused: a clip has Reverse bullet time.
pub const HAS_BULLET: &str = "A clip with Reverse bullet time cannot be merged";

/// Merge refused: there is a cross dissolve between the two clips.
pub const HAS_DISSOLVE: &str = "The clips are joined by a cross dissolve";

/// Merge refused: the clips add different audio tracks (REQ-386).
pub const DIFFERENT_ADDED_TRACKS: &str = "The clips add different audio tracks";

/// Merge refused: the clips play different audio tracks (REQ-340).
pub const DIFFERENT_AUDIO_TRACKS: &str = "The clips play different audio tracks";

/// Why two clips cannot be merged although they are parts of the same file.
pub const DIFFERENT_VOLUMES: &str = "The clips have different volumes";

/// Why two clips cannot be merged: one has Clean audio and the other has not.
pub const DIFFERENT_CLEAN_AUDIO: &str = "The clips have different clean audio settings";

/// Why two clips cannot be merged: their Scale or Move keyframes differ (1.5.0).
pub const DIFFERENT_FRAMES: &str = "The clips have different frame settings";

/// Why two clips cannot be merged: their Apply LUT files differ (1.6.0).
pub const DIFFERENT_SPEEDS: &str = "The clips have different speeds";
pub const DIFFERENT_LUTS: &str = "The clips have different colour effects";
pub const DIFFERENT_VIGNETTES: &str = "The clips have different vignettes";

/// What a Scale, Move or Apply LUT is applied to (REQ-130). `Whole` is not a state of its
/// own (since 1.6.1, and in 2.2.0 it has no popup either): it only means "a copy on every
/// clip" when an effect is applied (`add_scale`, `add_move`, `set_lut`, REQ-147, REQ-148).
/// Keys are read and edited on one clip (`Clip`); `Whole` reads as no keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameTarget {
    Whole,
    Clip(ClipId),
}

/// The Scale and Move keyframes of one clip, in SOURCE time of the clip's media (ADR-094):
/// a trim or split never deletes or shifts them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipFrames {
    pub clip: ClipId,
    #[serde(default)]
    pub scale: Vec<Key<Scale>>,
    #[serde(default)]
    pub moved: Vec<Key<Pos>>,
}

/// The Scale or the Move keyframes of a clip, copied in the clip's own time (REQ-204).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeysClip {
    Scale(Vec<Key<Scale>>),
    Move(Vec<Key<Pos>>),
}

/// The Apply LUT file of one clip (1.6.0, ADR-111): the path of a `.cube` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipLut {
    pub clip: ClipId,
    pub path: String,
    /// How much of the LUT is used, 0–100 % (REQ-289; absent = 100).
    #[serde(default = "full_volume", skip_serializing_if = "is_full")]
    pub strength: u8,
}

/// The order of the movable effects of one clip (REQ-304, format 12): the rows top first (the
/// top row is drawn last). Only a clip whose order differs from the older programs' is stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipOrder {
    pub clip: ClipId,
    pub rows: Vec<crate::effect_order::Row>,
}

/// Reads the stored orders without refusing the file for a damaged entry: it becomes an
/// entry of the clip 0 (which never exists) holding an unknown row, and the project check
/// drops it with a note (REQ-311).
fn lenient_orders<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<ClipOrder>, D::Error> {
    let raw: Vec<serde_json::Value> = Vec::deserialize(d)?;
    Ok(raw
        .into_iter()
        .map(|v| {
            serde_json::from_value(v).unwrap_or(ClipOrder {
                clip: ClipId(0),
                rows: vec![crate::effect_order::Row::Unknown],
            })
        })
        .collect())
}

/// The Change aspect of one clip (REQ-286): the clip is made in its own frame, which is then
/// placed in the project's frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipAspect {
    pub clip: ClipId,
    pub aspect: FrameAspect,
}

/// The volume keyframes of one clip, in percent, in the clip's own time (REQ-280).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipVolume {
    pub clip: ClipId,
    pub keys: Vec<Key<u8>>,
}

/// The overlap media of one clip (2.3.0, REQ-325): offsets are counted from the clip's start,
/// so the overlaps follow the clip through a ripple, a trim, a split and a delete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipOverlaps {
    pub clip: ClipId,
    #[serde(deserialize_with = "crate::overlap::lenient")]
    pub items: Vec<Overlap>,
}

/// The video track.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Timeline {
    /// The overlap media of the clips that have some (REQ-325), sorted by clip id; format 14.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clip_overlaps: Vec<ClipOverlaps>,
    /// The next id of an overlap (unique in the project; 0 and 1 both start at 1).
    #[serde(default, skip_serializing_if = "crate::base::skip::is_default")]
    pub next_overlap_id: u64,
    /// Change aspect of single clips (REQ-286), sorted by clip id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clip_aspects: Vec<ClipAspect>,
    /// Volume keyframes of the clips that have them (REQ-280).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clip_volume: Vec<ClipVolume>,
    pub clips: Vec<Clip>,
    /// Boundaries with a fade, as (left clip, right clip). Only adjacent pairs are kept.
    pub fades: BTreeSet<(ClipId, ClipId)>,
    /// How long the fades are when the user chose it (REQ-274); 0 = the usual 0.5 s. Read it
    /// with [`Timeline::fade_len`].
    #[serde(default, skip_serializing_if = "is_default_len")]
    pub fade_length: Micros,
    /// Fades that go through black on one side only (REQ-275), by boundary.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub fade_sides: std::collections::BTreeMap<(ClipId, ClipId), FadeSide>,
    pub next_clip_id: u64,
    /// Change aspect of the whole video (1.5.0, REQ-124); `None` = no effect.
    #[serde(
        default,
        deserialize_with = "frame::lenient_aspect",
        skip_serializing_if = "Option::is_none"
    )]
    pub frame_aspect: Option<FrameAspect>,
    /// Scale and Move keyframes of the clips, sorted by clip id; empty entries are removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clip_frames: Vec<ClipFrames>,
    /// Apply LUT of the clips, sorted by clip id; empty entries are removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clip_luts: Vec<ClipLut>,
    /// The order of the movable effects of the clips whose order was changed, sorted by clip
    /// id (REQ-304, format 12); a clip not listed has the order of the older versions.
    #[serde(
        default,
        deserialize_with = "lenient_orders",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub clip_order: Vec<ClipOrder>,
}

impl Timeline {
    /// The stored order of a clip, top first (empty: the older order).
    pub fn order_of(&self, id: ClipId) -> &[crate::effect_order::Row] {
        self.clip_order
            .iter()
            .find(|o| o.clip == id)
            .map_or(&[], |o| &o.rows)
    }

    /// Stores the order of a clip (an empty list removes the entry).
    pub fn set_order(&mut self, id: ClipId, rows: Vec<crate::effect_order::Row>) {
        self.clip_order.retain(|o| o.clip != id);
        if !rows.is_empty() && self.get(id).is_some() {
            self.clip_order.push(ClipOrder { clip: id, rows });
            self.clip_order.sort_by_key(|o| o.clip);
        }
    }

    fn new_id(&mut self) -> ClipId {
        self.next_clip_id += 1;
        ClipId(self.next_clip_id)
    }

    /// Every clip with its index, start and end on the timeline: each starts where the one
    /// before ends, earlier by the length of a cross dissolve between them (REQ-383).
    pub fn spans(&self) -> impl Iterator<Item = (usize, &Clip, Micros, Micros)> {
        let mut at = Micros::ZERO;
        self.clips.iter().enumerate().map(move |(i, c)| {
            if i > 0 {
                at = at - self.dissolve_at(i - 1);
            }
            let start = at;
            at = start + c.len();
            (i, c, start, at)
        })
    }

    /// How long the two clips of boundary `b` overlap: the fade length, at most half of the
    /// shorter clip, when the boundary is a cross dissolve; zero otherwise.
    pub fn dissolve_at(&self, b: usize) -> Micros {
        match (self.clips.get(b), self.clips.get(b + 1)) {
            (Some(a), Some(n))
                if n.dissolve_in
                    && self.fades.contains(&(a.id, n.id))
                    && self.fade_side(b) == FadeSide::Both =>
            {
                let len = self.fade_len();
                a.fade_len_of(len).min(n.fade_len_of(len))
            }
            _ => Micros::ZERO,
        }
    }

    /// Chooses the type of boundary `b`: a cross dissolve (`on`) or the fade through colour.
    /// A cross dissolve needs a fade on both sides (REQ-384).
    pub fn set_dissolve(&mut self, b: usize, on: bool) -> Result<(), EditError> {
        if !self.has_fade(b) || self.fade_side(b) != FadeSide::Both {
            return Err(EditError::NoDissolve);
        }
        self.clips[b + 1].dissolve_in = on;
        Ok(())
    }

    /// Chooses the colour of the fade at the start (`fade_in`) or the end of a clip.
    pub fn set_fade_colour(
        &mut self,
        id: ClipId,
        fade_in: bool,
        colour: Rgb,
    ) -> Result<(), EditError> {
        let i = self.index_of(id).ok_or(EditError::NoSuchClip)?;
        if fade_in {
            self.clips[i].fade_in_colour = colour;
        } else {
            self.clips[i].fade_out_colour = colour;
        }
        Ok(())
    }

    /// Forgets the cross dissolve of every boundary that cannot have one any more.
    pub fn tidy_dissolves(&mut self) {
        for i in 0..self.clips.len() {
            if self.clips[i].dissolve_in
                && !(i > 0 && self.has_fade(i - 1) && self.fade_side(i - 1) == FadeSide::Both)
            {
                self.clips[i].dissolve_in = false;
            }
        }
    }

    pub fn duration(&self) -> Micros {
        self.spans().last().map_or(Micros::ZERO, |(.., end)| end)
    }

    pub fn index_of(&self, id: ClipId) -> Option<usize> {
        self.clips.iter().position(|c| c.id == id)
    }

    pub fn get(&self, id: ClipId) -> Option<&Clip> {
        self.clips.iter().find(|c| c.id == id)
    }

    /// Timeline start of clip `index` (the end of the video past the last clip).
    pub fn start_of(&self, index: usize) -> Micros {
        self.spans()
            .nth(index)
            .map_or_else(|| self.duration(), |(_, _, start, _)| start)
    }

    /// Clip containing `t` (`start <= t < end`) and its start; during a cross dissolve the
    /// incoming clip.
    pub fn locate(&self, t: Micros) -> Option<(usize, Micros)> {
        self.spans()
            .take_while(|(_, _, start, _)| *start <= t)
            .filter(|(.., end)| t < *end)
            .last()
            .map(|(i, _, start, _)| (i, start))
    }

    /// Whether boundary `b` (between clips `b` and `b + 1`) has a fade.
    pub fn has_fade(&self, b: usize) -> bool {
        match (self.clips.get(b), self.clips.get(b + 1)) {
            (Some(a), Some(n)) => self.fades.contains(&(a.id, n.id)),
            _ => false,
        }
    }

    /// Fade-in and fade-out lengths for clip `index` (zero when absent). The first clip
    /// fades in when its own fade-in is set, the last one fades out when its fade-out is.
    pub fn fades_of(&self, index: usize) -> (Micros, Micros) {
        let Some(c) = self.clips.get(index) else {
            return (Micros::ZERO, Micros::ZERO);
        };
        let last = index + 1 == self.clips.len();
        let len = c.fade_len_of(self.fade_len());
        // a cross dissolve replaces the fade out and the fade in of its boundary
        let through = |b: usize, other: FadeSide| {
            self.has_fade(b) && self.fade_side(b) != other && self.dissolve_at(b) == Micros::ZERO
        };
        let fin =
            if (index > 0 && through(index - 1, FadeSide::OutOnly)) || (index == 0 && c.fade_in) {
                len
            } else {
                Micros::ZERO
            };
        let fout = if through(index, FadeSide::InOnly) || (last && c.fade_out) {
            len
        } else {
            Micros::ZERO
        };
        (fin, fout)
    }

    /// The length of the fades: the chosen one, or the usual 0.5 s.
    pub fn fade_len(&self) -> Micros {
        if self.fade_length == Micros::ZERO {
            MAX_FADE
        } else {
            self.fade_length
        }
    }

    /// The side of the fade at boundary `b` (Both when it has not been chosen).
    pub fn fade_side(&self, b: usize) -> FadeSide {
        match (self.clips.get(b), self.clips.get(b + 1)) {
            (Some(l), Some(r)) => self
                .fade_sides
                .get(&(l.id, r.id))
                .copied()
                .unwrap_or_default(),
            _ => FadeSide::Both,
        }
    }

    /// Chooses the length of every fade, from 0.1 s to 10 s (REQ-274). A clip still limits
    /// it to half its own length.
    pub fn set_fade_length(&mut self, len: Micros) -> Result<(), EditError> {
        if len < MIN_FADE_LEN || len > MAX_FADE_LEN {
            return Err(EditError::FadeLength);
        }
        self.fade_length = len;
        Ok(())
    }

    /// Chooses the side of the fade at boundary `b` (REQ-275).
    pub fn set_fade_side(&mut self, b: usize, side: FadeSide) -> Result<(), EditError> {
        let (Some(l), Some(r)) = (self.clips.get(b), self.clips.get(b + 1)) else {
            return Err(EditError::NoSuchBoundary);
        };
        let key = (l.id, r.id);
        if !self.fades.contains(&key) {
            return Err(EditError::NoSuchBoundary);
        }
        if side == FadeSide::Both {
            self.fade_sides.remove(&key);
        } else {
            self.fade_sides.insert(key, side);
        }
        self.tidy_dissolves();
        Ok(())
    }

    /// Drops fades whose clips are no longer adjacent.
    fn prune_fades(&mut self) {
        let pairs: BTreeSet<(ClipId, ClipId)> =
            self.clips.windows(2).map(|w| (w[0].id, w[1].id)).collect();
        self.fades.retain(|p| pairs.contains(p));
        let kept = self.fades.clone();
        self.fade_sides.retain(|p, _| kept.contains(p));
        self.tidy_dissolves();
    }

    fn rename_fade_left(&mut self, old: ClipId, new: ClipId) {
        let moved: Vec<_> = self.fades.iter().filter(|p| p.0 == old).copied().collect();
        for p in moved {
            self.fades.remove(&p);
            self.fades.insert((new, p.1));
            if let Some(side) = self.fade_sides.remove(&p) {
                self.fade_sides.insert((new, p.1), side);
            }
        }
    }

    /// Appends a whole media item at the end of the track.
    pub fn append(&mut self, media: &MediaItem) -> Result<ClipId, EditError> {
        if media.missing {
            return Err(EditError::MissingMedia(media.name.clone()));
        }
        if !media.has_video() {
            return Err(EditError::NoVideo(media.name.clone()));
        }
        if media.duration <= Micros::ZERO {
            return Err(EditError::InvalidRange);
        }
        let id = self.new_id();
        self.clips
            .push(Clip::new(id, media.id, Micros::ZERO, media.duration));
        Ok(id)
    }

    /// Splits the clip under `at` into two adjacent clips. Both halves must be at least
    /// `min_len` long. Returns the id of the right half.
    pub fn split(&mut self, at: Micros, min_len: Micros) -> Result<ClipId, EditError> {
        let (i, start) = self.locate(at).ok_or(EditError::NotInsideClip)?;
        let c = self.clips[i];
        let offset = at - start;
        if offset < min_len.max(Micros(1)) || c.len() - offset < min_len.max(Micros(1)) {
            return Err(EditError::NotInsideClip);
        }
        let cut = c.src_at(offset);
        // Reverse bullet time goes with the part that keeps all its footage; a cut inside
        // it is refused
        let mut keeps = [None, None];
        if let Some(m) = c.bullet_map() {
            let (from, to) = m.window();
            let b = m.bullet;
            if offset > from && offset < to {
                return Err(EditError::BulletFootage);
            }
            let side = if b.check_footage(c.src_in, cut).is_ok() {
                0
            } else if b.check_footage(cut, c.src_out).is_ok() {
                1
            } else {
                return Err(EditError::BulletFootage);
            };
            keeps[side] = Some(b);
        } else {
            keeps = [c.bullet, c.bullet];
        }
        let id = self.new_id();
        self.clips[i].src_out = cut;
        self.clips[i].bullet = keeps[0];
        // the right half keeps the clip's sound settings
        self.clips.insert(
            i + 1,
            Clip {
                id,
                src_in: cut,
                // the start fade stays with the left half, the end fade with the right one
                fade_in: false,
                dissolve_in: false,
                fade_in_colour: Rgb::BLACK,
                bullet: keeps[1],
                ..c
            },
        );
        self.clips[i].fade_out = false;
        self.clips[i].fade_out_colour = Rgb::BLACK;
        self.rename_fade_left(c.id, id);
        self.prune_fades();
        // both halves keep the whole path (ADR-101)
        if let Some(f) = self.frames_of(c.id).cloned() {
            self.put_frames(ClipFrames { clip: id, ..f });
        }
        // and the colour effect
        if let Some(p) = self.lut_of(FrameTarget::Clip(c.id)).map(str::to_string) {
            self.put_lut(id, Some(p));
        }
        // and the order of its effects
        let rows = self.order_of(c.id).to_vec();
        self.set_order(id, rows);
        // and each overlap is cut to the part of the clip it lies in (REQ-329); one that
        // spans the cut is in both parts, the right one under a new id
        let all = self.overlaps_of(c.id).to_vec();
        if !all.is_empty() {
            let left: Vec<Overlap> = all
                .iter()
                .filter_map(|o| o.kept_part(Micros::ZERO, offset))
                .collect();
            let mut right = Vec::new();
            for o in &all {
                if let Some(mut part) = o.kept_part(offset, c.len()) {
                    if left.iter().any(|l| l.id == o.id) {
                        part.id = self.new_overlap_id();
                    }
                    right.push(part);
                }
            }
            self.put_overlaps(c.id, left);
            self.put_overlaps(id, right);
        }
        Ok(id)
    }

    /// Removes a clip (cut / delete); following clips ripple left.
    pub fn remove(&mut self, id: ClipId) -> Result<Clip, EditError> {
        let i = self.index_of(id).ok_or(EditError::NoSuchClip)?;
        let c = self.clips.remove(i);
        self.prune_fades();
        self.clip_frames.retain(|f| f.clip != id);
        self.clip_luts.retain(|l| l.clip != id);
        self.clip_order.retain(|o| o.clip != id);
        // the overlaps go with their clip (REQ-329)
        self.clip_overlaps.retain(|o| o.clip != id);
        Ok(c)
    }

    /// Inserts a copy of `template` (fresh id) at `at`; a clip under `at` is split first.
    /// Everything after the insertion point ripples right.
    pub fn insert_at(
        &mut self,
        template: &Clip,
        at: Micros,
        min_len: Micros,
    ) -> Result<ClipId, EditError> {
        if template.is_empty() {
            return Err(EditError::InvalidRange);
        }
        let index = match self.locate(at) {
            None => self.clips.len(),
            Some((i, start)) if at == start => i,
            Some((i, start)) => {
                let c = self.clips[i];
                let offset = at - start;
                if offset < min_len || c.len() - offset < min_len {
                    // Too close to an edge to split: insert at the nearest boundary.
                    if offset.0 * 2 < c.len().0 { i } else { i + 1 }
                } else {
                    self.split(at, min_len)?;
                    i + 1
                }
            }
        };
        let id = self.new_id();
        self.clips.insert(
            index,
            Clip {
                id,
                fade_in: false,
                fade_out: false,
                dissolve_in: false,
                ..*template
            },
        );
        self.prune_fades();
        Ok(id)
    }

    /// True when clip `id` and the next one come from the same file, are contiguous in it
    /// and have the same sound settings.
    pub fn can_merge(&self, id: ClipId) -> bool {
        self.contiguous_with_next(id) && self.merge_block_reason(id).is_none()
    }

    fn contiguous_with_next(&self, id: ClipId) -> bool {
        match self.index_of(id) {
            Some(i) if i + 1 < self.clips.len() => {
                let (a, b) = (&self.clips[i], &self.clips[i + 1]);
                a.media == b.media && a.src_out == b.src_in
            }
            _ => false,
        }
    }

    /// Why two parts of the same file next to each other cannot be merged (their volumes
    /// differ); `None` otherwise.
    pub fn merge_block_reason(&self, id: ClipId) -> Option<&'static str> {
        if !self.contiguous_with_next(id) {
            return None;
        }
        let i = self.index_of(id)?;
        let (a, b) = (&self.clips[i], &self.clips[i + 1]);
        if a.bullet.is_some() || b.bullet.is_some() {
            Some(HAS_BULLET)
        } else if self.dissolve_at(i) > Micros::ZERO {
            Some(HAS_DISSOLVE)
        } else if a.added_tracks != b.added_tracks {
            Some(DIFFERENT_ADDED_TRACKS)
        } else if a.speed != b.speed {
            Some(DIFFERENT_SPEEDS)
        } else if (a.volume, a.muted) != (b.volume, b.muted) {
            Some(DIFFERENT_VOLUMES)
        } else if a.audio_track != b.audio_track {
            Some(DIFFERENT_AUDIO_TRACKS)
        } else if a.clean_audio != b.clean_audio
            || a.clean_strength != b.clean_strength
            || a.speech_enhance != b.speech_enhance
        {
            Some(DIFFERENT_CLEAN_AUDIO)
        } else if self.keys_of(a.id) != self.keys_of(b.id) {
            Some(DIFFERENT_FRAMES)
        } else if self.lut_of(FrameTarget::Clip(a.id)) != self.lut_of(FrameTarget::Clip(b.id)) {
            Some(DIFFERENT_LUTS)
        } else if a.vignette != b.vignette {
            Some(DIFFERENT_VIGNETTES)
        } else {
            None
        }
    }

    /// Merges clip `id` with the next one (see [`Self::can_merge`]).
    pub fn merge(&mut self, id: ClipId) -> Result<(), EditError> {
        if !self.can_merge(id) {
            return Err(EditError::NotMergeable);
        }
        let i = self.index_of(id).ok_or(EditError::NoSuchClip)?;
        // the overlaps of the second part move to the end of the first (REQ-329)
        let shift = self.clips[i].len();
        let mut items = self.overlaps_of(id).to_vec();
        items.extend(
            self.overlaps_of(self.clips[i + 1].id)
                .iter()
                .map(|o| Overlap {
                    from: o.from + shift,
                    ..o.clone()
                }),
        );
        let b = self.clips.remove(i + 1);
        self.clips[i].src_out = b.src_out;
        self.put_overlaps(id, items);
        self.clip_overlaps.retain(|o| o.clip != b.id);
        self.clips[i].fade_out = b.fade_out;
        self.clips[i].fade_out_colour = b.fade_out_colour;
        self.fades.remove(&(id, b.id));
        self.rename_fade_left(b.id, id);
        self.prune_fades();
        self.clip_frames.retain(|f| f.clip != b.id);
        self.clip_luts.retain(|l| l.clip != b.id);
        self.clip_order.retain(|o| o.clip != b.id);
        Ok(())
    }

    /// Sets the source in/out points, clamped to `[0, media_duration]`.
    pub fn trim(
        &mut self,
        id: ClipId,
        src_in: Micros,
        src_out: Micros,
        media_duration: Micros,
        min_len: Micros,
    ) -> Result<(), EditError> {
        let i = self.index_of(id).ok_or(EditError::NoSuchClip)?;
        let new_in = src_in.clamp(Micros::ZERO, media_duration);
        let new_out = src_out.clamp(Micros::ZERO, media_duration);
        let next = Clip {
            src_in: new_in,
            src_out: new_out,
            ..self.clips[i]
        };
        if let Some(b) = self.clips[i].bullet_map().map(|m| m.bullet)
            && b.check_footage(new_in, new_out).is_err()
        {
            return Err(EditError::BulletFootage);
        }
        let length = if new_out > new_in {
            next.len()
        } else {
            Micros::ZERO
        };
        if length < min_len.max(Micros(1)) {
            return Err(EditError::InvalidRange);
        }
        // the overlaps follow the kept part of the clip (REQ-329): the start of the clip moved
        // by the trimmed time, an overlap with nothing left in the new clip is removed
        let old = self.clips[i];
        let moved = old.to_timeline(new_in - old.src_in);
        self.clips[i].src_in = new_in;
        self.clips[i].src_out = new_out;
        if !self.overlaps_of(id).is_empty() {
            let len = self.clips[i].len();
            self.cut_overlaps(id, moved, moved + len);
        }
        Ok(())
    }

    /// The source range clip `id` gets when its `edge` is dragged by `delta` of timeline time
    /// (REQ-191): in whole frames of `frame`, kept inside `[0, media_duration]` and at least
    /// one frame long. `None` when there is no such clip.
    pub fn trimmed_by_edge(
        &self,
        id: ClipId,
        edge: ClipEdge,
        delta: Micros,
        media_duration: Micros,
        frame: Micros,
    ) -> Option<(Micros, Micros)> {
        let c = self.get(id)?;
        let frame = frame.max(Micros(1));
        // whole frames, to the nearest one
        let steps = (delta.0 as f64 / frame.0 as f64).round() as i64;
        let dragged = Micros(steps.saturating_mul(frame.0));
        // outside its Reverse bullet time a clip plays at normal speed
        let moved = if c.bullet_map().is_some() {
            dragged
        } else {
            c.to_src(dragged)
        };
        Some(match edge {
            ClipEdge::Start => {
                let hi = (c.src_out - frame).max(Micros::ZERO);
                ((c.src_in + moved).clamp(Micros::ZERO, hi), c.src_out)
            }
            ClipEdge::End => {
                let lo = (c.src_in + frame).min(media_duration);
                (c.src_in, (c.src_out + moved).clamp(lo, media_duration))
            }
        })
    }

    /// Moves the fade between clips `from` to the boundary `to` (REQ-193): the fade leaves
    /// its old boundary and a boundary keeps at most one fade. A boundary that has one, a
    /// pair that is not adjacent and a fade that is not there change nothing.
    pub fn move_fade(
        &mut self,
        from: (ClipId, ClipId),
        to: (ClipId, ClipId),
    ) -> Result<(), EditError> {
        if !self.fades.contains(&from) {
            return Err(EditError::NoSuchBoundary);
        }
        let adjacent = self.clips.windows(2).any(|w| (w[0].id, w[1].id) == to);
        if !adjacent {
            return Err(EditError::NoSuchBoundary);
        }
        if self.fades.contains(&to) {
            return Err(EditError::BoundaryTaken);
        }
        self.fades.remove(&from);
        self.fades.insert(to);
        if let Some(side) = self.fade_sides.remove(&from) {
            self.fade_sides.insert(to, side);
        }
        // the type of the boundary moves with its fade
        let was = self.get(from.1).is_some_and(|c| c.dissolve_in);
        for c in self.clips.iter_mut().filter(|c| c.id == to.1) {
            c.dissolve_in = was;
        }
        self.tidy_dissolves();
        Ok(())
    }

    /// Moves a clip to position `index` (clamped); the others ripple.
    pub fn move_to(&mut self, id: ClipId, index: usize) -> Result<(), EditError> {
        let i = self.index_of(id).ok_or(EditError::NoSuchClip)?;
        let c = self.clips.remove(i);
        let index = index.min(self.clips.len());
        self.clips.insert(index, c);
        self.prune_fades();
        Ok(())
    }

    /// Adds or removes the fade at boundary `b`. Returns whether the fade is now present.
    pub fn toggle_fade(&mut self, b: usize) -> Result<bool, EditError> {
        let (a, n) = match (self.clips.get(b), self.clips.get(b + 1)) {
            (Some(a), Some(n)) => (a.id, n.id),
            _ => return Err(EditError::NoSuchBoundary),
        };
        if self.fades.remove(&(a, n)) {
            self.fade_sides.remove(&(a, n));
            self.tidy_dissolves();
            Ok(false)
        } else {
            self.fades.insert((a, n));
            Ok(true)
        }
    }

    /// Applies (`on`) or removes "Fade IN/OUT" on a clip: the fades at both of its
    /// edges (the boundaries with its neighbours, the start fade when it is the first clip,
    /// the end fade when it is the last).
    pub fn set_clip_fades(&mut self, id: ClipId, on: bool) -> Result<(), EditError> {
        let i = self.index_of(id).ok_or(EditError::NoSuchClip)?;
        let mut set = |pair: (ClipId, ClipId)| {
            if on {
                self.fades.insert(pair);
            } else {
                self.fades.remove(&pair);
                self.fade_sides.remove(&pair);
            }
        };
        if i > 0 {
            set((self.clips[i - 1].id, id));
        }
        if i + 1 < self.clips.len() {
            set((id, self.clips[i + 1].id));
        }
        if i == 0 {
            self.clips[i].fade_in = on;
        }
        if i + 1 == self.clips.len() {
            self.clips[i].fade_out = on;
        }
        self.tidy_dissolves();
        Ok(())
    }

    /// True when every fade of [`Self::set_clip_fades`] is there for clip `id`.
    pub fn clip_has_fades(&self, id: ClipId) -> bool {
        let Some(i) = self.index_of(id) else {
            return false;
        };
        let left = if i == 0 {
            self.clips[i].fade_in
        } else {
            self.has_fade(i - 1)
        };
        let right = if i + 1 == self.clips.len() {
            self.clips[i].fade_out
        } else {
            self.has_fade(i)
        };
        left && right
    }

    /// The fade from black at the very start of the video: the first clip's own (REQ-083).
    pub fn start_fade(&self) -> bool {
        self.clips.first().is_some_and(|c| c.fade_in)
    }

    /// The fade to black at the very end of the video: the last clip's own.
    pub fn end_fade(&self) -> bool {
        self.clips.last().is_some_and(|c| c.fade_out)
    }

    /// Sets the fade from black of the first clip (its own fade-in).
    pub fn set_start_fade(&mut self, on: bool) -> Result<(), EditError> {
        self.clips
            .first_mut()
            .map(|c| c.fade_in = on)
            .ok_or(EditError::EmptyTimeline)
    }

    /// Sets the fade to black of the last clip (its own fade-out).
    pub fn set_end_fade(&mut self, on: bool) -> Result<(), EditError> {
        self.clips
            .last_mut()
            .map(|c| c.fade_out = on)
            .ok_or(EditError::EmptyTimeline)
    }

    /// Sets or removes the fade in of the first clip and the fade out of the last clip
    /// (the whole-video Fade IN/OUT, REQ-147).
    pub fn set_edge_fades(&mut self, on: bool) -> Result<(), EditError> {
        if self.clips.is_empty() {
            return Err(EditError::EmptyTimeline);
        }
        if let Some(c) = self.clips.first_mut() {
            c.fade_in = on;
        }
        if let Some(c) = self.clips.last_mut() {
            c.fade_out = on;
        }
        Ok(())
    }

    /// True when any fade (boundary, start or end) is set.
    pub fn has_any_fade(&self) -> bool {
        !self.fades.is_empty() || self.start_fade() || self.end_fade()
    }

    /// Removes every fade (boundaries, start and end flags of every clip).
    pub fn clear_fades(&mut self) {
        self.fades.clear();
        self.fade_sides.clear();
        for c in &mut self.clips {
            c.fade_in = false;
            c.fade_out = false;
            c.dissolve_in = false;
        }
    }

    /// Sets a clip's sound level (0–100 %, clamped) and mute.
    pub fn set_clip_volume(
        &mut self,
        id: ClipId,
        volume: u8,
        muted: bool,
    ) -> Result<(), EditError> {
        let i = self.index_of(id).ok_or(EditError::NoSuchClip)?;
        self.clips[i].volume = volume.min(FULL_VOLUME);
        self.clips[i].muted = muted;
        Ok(())
    }

    /// Chooses the audio track a clip plays (REQ-340); it is then no added track.
    pub fn set_audio_track(&mut self, id: ClipId, track: u8) -> Result<(), EditError> {
        let i = self.index_of(id).ok_or(EditError::NoSuchClip)?;
        self.clips[i].audio_track = track;
        self.clips[i].added_tracks.remove(track);
        Ok(())
    }

    /// Adds, changes or (`None` for `change`) removes the added track `ordinal` of a clip
    /// (REQ-386).
    pub fn set_added_track(
        &mut self,
        id: ClipId,
        ordinal: u8,
        change: Option<AddedTrack>,
    ) -> Result<(), EditError> {
        let i = self.index_of(id).ok_or(EditError::NoSuchClip)?;
        let c = &mut self.clips[i];
        match change {
            None => c.added_tracks.remove(ordinal),
            Some(t) => {
                let full = c.added_tracks.as_slice().len() == MAX_ADDED
                    && c.added_tracks.get(ordinal).is_none();
                if ordinal == c.audio_track || t.ordinal != ordinal || full {
                    return Err(EditError::AddedTrack);
                }
                c.added_tracks.set(t);
            }
        }
        Ok(())
    }

    /// Sets (`Some`) or removes the Reverse bullet time of a clip (REQ-378).
    pub fn set_bullet(&mut self, id: ClipId, bullet: Option<Bullet>) -> Result<(), EditError> {
        let i = self.index_of(id).ok_or(EditError::NoSuchClip)?;
        let c = self.clips[i];
        if let Some(b) = bullet {
            if c.speed != NORMAL_SPEED {
                return Err(EditError::BulletSpeed);
            }
            b.check(c.src_in, c.src_out).map_err(EditError::Bullet)?;
        }
        // the overlaps stay inside the clip when it gets shorter again (REQ-329)
        self.clips[i].bullet = bullet;
        let len = self.clips[i].len();
        if len < c.len() && !self.overlaps_of(id).is_empty() {
            self.cut_overlaps(id, Micros::ZERO, len);
        }
        Ok(())
    }

    /// True when any clip has Reverse bullet time.
    pub fn any_bullet(&self) -> bool {
        self.clips.iter().any(|c| c.bullet.is_some())
    }

    /// True when any clip plays added audio tracks.
    pub fn any_added_track(&self) -> bool {
        self.clips.iter().any(|c| !c.added_tracks.is_empty())
    }

    /// Switches Clean audio on or off for the clips `ids` (REQ-114).
    pub fn set_clean_audio(&mut self, ids: &[ClipId], on: bool) -> Result<(), EditError> {
        if ids.is_empty() {
            return Err(EditError::NothingSelected);
        }
        if ids.iter().any(|i| self.get(*i).is_none()) {
            return Err(EditError::NoSuchClip);
        }
        for c in self.clips.iter_mut().filter(|c| ids.contains(&c.id)) {
            c.clean_audio = on;
        }
        Ok(())
    }

    /// Chooses how strong Clean audio is on the clips `ids`, 0 to 100 % (REQ-278).
    pub fn set_clean_strength(&mut self, ids: &[ClipId], percent: u8) -> Result<(), EditError> {
        if ids.is_empty() {
            return Err(EditError::NothingSelected);
        }
        if ids.iter().any(|i| self.get(*i).is_none()) {
            return Err(EditError::NoSuchClip);
        }
        for c in self.clips.iter_mut().filter(|c| ids.contains(&c.id)) {
            c.clean_strength = percent.min(100);
        }
        Ok(())
    }

    /// Switches Normalise speech on or off for the clips `ids` (REQ-279).
    pub fn set_speech_enhance(&mut self, ids: &[ClipId], on: bool) -> Result<(), EditError> {
        if ids.is_empty() {
            return Err(EditError::NothingSelected);
        }
        if ids.iter().any(|i| self.get(*i).is_none()) {
            return Err(EditError::NoSuchClip);
        }
        for c in self.clips.iter_mut().filter(|c| ids.contains(&c.id)) {
            c.speech_enhance = on;
        }
        Ok(())
    }

    /// Adds or changes the volume key at clip time `at` (REQ-280): percent 0 to 100.
    pub fn set_volume_key(&mut self, id: ClipId, at: Micros, percent: u8) -> Result<(), EditError> {
        let c = self
            .clips
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or(EditError::NoSuchClip)?;
        if percent > 100 {
            return Err(EditError::VolumeKey);
        }
        let len = c.len();
        if at < Micros::ZERO || at > len {
            return Err(EditError::VolumeKey);
        }
        let entry = match self.clip_volume.iter().position(|v| v.clip == id) {
            Some(i) => i,
            None => {
                self.clip_volume.push(ClipVolume {
                    clip: id,
                    keys: Vec::new(),
                });
                self.clip_volume.len() - 1
            }
        };
        keyframes::set(&mut self.clip_volume[entry].keys, at, percent).map_err(EditError::Key)
    }

    /// The volume keys of a clip (empty when it has none).
    pub fn volume_keys(&self, id: ClipId) -> &[Key<u8>] {
        self.clip_volume
            .iter()
            .find(|v| v.clip == id)
            .map_or(&[], |v| v.keys.as_slice())
    }

    pub fn any_volume_keys(&self) -> bool {
        self.clip_volume.iter().any(|v| !v.keys.is_empty())
    }

    /// Removes the volume key at clip time `at`.
    pub fn remove_volume_key(&mut self, id: ClipId, at: Micros) -> Result<(), EditError> {
        self.get(id).ok_or(EditError::NoSuchClip)?;
        for v in &mut self.clip_volume {
            if v.clip == id {
                v.keys.retain(|k| k.t != at);
            }
        }
        self.clip_volume.retain(|v| !v.keys.is_empty());
        Ok(())
    }

    /// Sets how the volume moves on from the key at clip time `at` (REQ-282).
    pub fn set_volume_key_ease(
        &mut self,
        id: ClipId,
        at: Micros,
        ease: keyframes::Ease,
    ) -> Result<(), EditError> {
        self.get(id).ok_or(EditError::NoSuchClip)?;
        let v = self
            .clip_volume
            .iter_mut()
            .find(|v| v.clip == id)
            .ok_or(EditError::NoSuchClip)?;
        keyframes::set_ease(&mut v.keys, at, ease).map_err(EditError::Key)
    }

    /// Takes every volume key off a clip: the Volume effect is removed (REQ-280).
    pub fn clear_volume_keys(&mut self, id: ClipId) -> Result<(), EditError> {
        self.get(id).ok_or(EditError::NoSuchClip)?;
        self.clip_volume.retain(|v| v.clip != id);
        Ok(())
    }

    /// Sets the speed of a clip, in thousandths from 500 to 2000 (REQ-281); the clip's length
    /// on the timeline changes and what follows ripples. The times of its overlaps are
    /// rescaled with the speed, so each keeps its part of the clip (REQ-329).
    pub fn set_speed(&mut self, id: ClipId, speed: u16) -> Result<(), EditError> {
        if !(MIN_SPEED..=MAX_SPEED).contains(&speed) {
            return Err(EditError::SpeedRange);
        }
        let c = self
            .clips
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or(EditError::NoSuchClip)?;
        if c.bullet.is_some() && speed != NORMAL_SPEED {
            return Err(EditError::BulletSpeed);
        }
        let old = std::mem::replace(&mut c.speed, speed);
        if old != speed {
            for o in &mut self.clip_overlaps {
                if o.clip == id {
                    for x in &mut o.items {
                        *x = x.rescaled(old, speed);
                    }
                }
            }
        }
        Ok(())
    }

    /// True when any clip plays at another speed than normal.
    pub fn any_speed(&self) -> bool {
        self.clips.iter().any(|c| c.speed != NORMAL_SPEED)
    }

    /// The overlaps of clip `id`, in the order they were added (REQ-325).
    pub fn overlaps_of(&self, id: ClipId) -> &[Overlap] {
        self.clip_overlaps
            .iter()
            .find(|o| o.clip == id)
            .map_or(&[], |o| &o.items)
    }

    /// The ids of every overlap of the project.
    pub fn overlap_ids(&self) -> Vec<u64> {
        self.clip_overlaps
            .iter()
            .flat_map(|o| o.items.iter().map(|x| x.id))
            .collect()
    }

    /// True when any clip has an overlap.
    pub fn any_overlap(&self) -> bool {
        self.clip_overlaps.iter().any(|o| !o.items.is_empty())
    }

    /// The clip that holds overlap `id` and the overlap.
    pub fn find_overlap(&self, id: u64) -> Option<(ClipId, &Overlap)> {
        self.clip_overlaps
            .iter()
            .find_map(|o| o.items.iter().find(|x| x.id == id).map(|x| (o.clip, x)))
    }

    /// Reserves a new overlap id (unique in the project).
    pub fn new_overlap_id(&mut self) -> u64 {
        self.next_overlap_id = self.next_overlap_id.max(1);
        let id = self.next_overlap_id;
        self.next_overlap_id += 1;
        id
    }

    /// Replaces the overlaps of a clip (an empty list removes the entry); entries stay sorted
    /// by clip id.
    pub fn put_overlaps(&mut self, id: ClipId, items: Vec<Overlap>) {
        self.clip_overlaps.retain(|o| o.clip != id);
        if !items.is_empty() {
            self.clip_overlaps.push(ClipOverlaps { clip: id, items });
            self.clip_overlaps.sort_by_key(|o| o.clip);
        }
    }

    /// Adds an overlap to clip `id`, kept inside the clip; its id comes from
    /// [`Self::new_overlap_id`].
    pub fn add_overlap(&mut self, id: ClipId, o: Overlap) -> Result<(), EditError> {
        let len = self.get(id).ok_or(EditError::NoSuchClip)?.len();
        let mut items = self.overlaps_of(id).to_vec();
        items.push(o.clamped(len));
        self.put_overlaps(id, items);
        Ok(())
    }

    /// Changes overlap `id` with `f` (the result is kept inside its clip).
    pub fn change_overlap(
        &mut self,
        id: u64,
        f: impl FnOnce(&mut Overlap),
    ) -> Result<(), EditError> {
        let (clip, _) = self.find_overlap(id).ok_or(EditError::NoSuchOverlap)?;
        let len = self.get(clip).ok_or(EditError::NoSuchClip)?.len();
        let mut items = self.overlaps_of(clip).to_vec();
        if let Some(x) = items.iter_mut().find(|x| x.id == id) {
            f(x);
            *x = x.clone().clamped(len);
        }
        self.put_overlaps(clip, items);
        Ok(())
    }

    /// Removes overlap `id`.
    pub fn remove_overlap(&mut self, id: u64) -> Result<(), EditError> {
        let (clip, _) = self.find_overlap(id).ok_or(EditError::NoSuchOverlap)?;
        let mut items = self.overlaps_of(clip).to_vec();
        items.retain(|x| x.id != id);
        self.put_overlaps(clip, items);
        Ok(())
    }

    /// The overlaps of a clip after its time window changed to `[keep_from, keep_to)` of its old
    /// offsets, counted from `keep_from` (a trim, REQ-329); the ones with no part left are gone.
    fn cut_overlaps(&mut self, id: ClipId, keep_from: Micros, keep_to: Micros) {
        let items: Vec<Overlap> = self
            .overlaps_of(id)
            .iter()
            .filter_map(|o| o.kept_part(keep_from, keep_to))
            .collect();
        self.put_overlaps(id, items);
    }

    /// Sets or removes the vignette of one clip (REQ-409).
    pub fn set_vignette(
        &mut self,
        clip: ClipId,
        vignette: Option<crate::vignette::Vignette>,
    ) -> Result<(), EditError> {
        let i = self.index_of(clip).ok_or(EditError::NoSuchClip)?;
        self.clips[i].vignette = vignette.map(crate::vignette::Vignette::clamped);
        Ok(())
    }

    /// Gives every clip that has none its own copy of `vignette` (REQ-409, REQ-147).
    pub fn add_vignette_everywhere(&mut self, vignette: crate::vignette::Vignette) {
        for c in &mut self.clips {
            c.vignette.get_or_insert(vignette);
        }
    }

    /// True when a clip's picture is changed by a vignette.
    pub fn any_vignette(&self) -> bool {
        self.clips
            .iter()
            .any(|c| c.vignette.is_some_and(|v| !v.is_neutral()))
    }

    /// True when any clip has Clean audio.
    pub fn any_clean_audio(&self) -> bool {
        self.clips.iter().any(|c| c.clean_audio || c.speech_enhance)
    }

    /// Boundary closest to `t` (index and time), if any.
    pub fn nearest_boundary(&self, t: Micros) -> Option<(usize, Micros)> {
        let mut best: Option<(usize, Micros)> = None;
        // every clip but the first starts on a boundary
        for (i, _, start, _) in self.spans().skip(1) {
            let better = best.is_none_or(|(_, bt)| (start - t).0.abs() < (bt - t).0.abs());
            if better {
                best = Some((i - 1, start));
            }
        }
        best
    }
}

mod frames;

#[cfg(test)]
mod v33_tests;

#[cfg(test)]
pub(crate) mod tests;
