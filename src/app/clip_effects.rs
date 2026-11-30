// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The commands of Reverse bullet time (REQ-378), the type and colour of the fades
//! (REQ-383, REQ-385) and the added audio tracks (REQ-386): one undo step each, none when
//! nothing changes.

use super::*;
use crate::added::AddedTrack;
use crate::bullet::Bullet;
use crate::frame::Rgb;

/// Why Reverse bullet time is not offered on a flat clip (REQ-378).
pub const ONLY_360: &str = "Only for 360 videos";

impl AppState {
    /// True when the video of the clip is a 360 video.
    pub fn is_360_clip(&self, id: ClipId) -> bool {
        self.project
            .timeline
            .get(id)
            .and_then(|c| self.project.media(c.media))
            .is_some_and(|m| m.format.is_360())
    }

    /// The clip Reverse bullet time would go to: the clip named by the target, and for the
    /// whole video the selected clip or the one under the playhead (it is an effect of one
    /// clip). The error says why there is none.
    pub fn bullet_target(&self, target: Target) -> Result<ClipId, &'static str> {
        let id = match target {
            Target::Clip(id) => self.project.timeline.get(id).map(|c| c.id),
            Target::Selected | Target::WholeVideo => self.target_clip(),
        };
        let id = id.ok_or(effects::SELECT_A_CLIP)?;
        if self.is_360_clip(id) {
            Ok(id)
        } else {
            Err(ONLY_360)
        }
    }

    /// After a file was analysed again: added tracks it does not have any more are left
    /// out, and Reverse bullet time is not drawn while the file is not a 360 video (it is
    /// kept, with a message).
    pub(super) fn refit_clip_effects(&mut self, media: crate::media::MediaId) {
        let tracks = self.audio_track_count(media);
        let Some(m) = self.project.media(media) else {
            return;
        };
        let (flat, name) = (!m.format.is_360(), m.name.clone());
        let mut off = false;
        for c in &mut self.project.timeline.clips {
            if c.media != media {
                continue;
            }
            c.added_tracks.retain(|t| usize::from(t.ordinal) < tracks);
            if let Some(b) = &mut c.bullet {
                b.off = flat;
                off |= flat;
            }
        }
        self.rows_serial += 1;
        if off {
            self.status = format!("Reverse bullet time is not drawn: {name} is not a 360 video");
        }
    }

    /// The effect a clip would get when the popup opens: its own, or a new one on the frame
    /// under the playhead (the middle of the clip when the playhead is elsewhere).
    pub fn bullet_default(&self, clip: ClipId) -> Option<Bullet> {
        let tl = &self.project.timeline;
        let i = tl.index_of(clip)?;
        let c = tl.clips[i];
        if let Some(b) = c.bullet {
            return Some(b);
        }
        let offset = self.playhead - tl.start_of(i);
        let frame = if offset >= Micros::ZERO && offset < c.len() {
            c.src_at(offset)
        } else {
            c.src_in + Micros(c.src_len().0 / 2)
        };
        Some(Bullet::new(frame))
    }

    /// Sets or removes the Reverse bullet time of a clip; a refusal changes nothing.
    pub(super) fn set_bullet(
        &mut self,
        clip: ClipId,
        bullet: Option<Bullet>,
        label: &'static str,
        now: Instant,
    ) -> Result<(), String> {
        let c = *self
            .project
            .timeline
            .get(clip)
            .ok_or(EditError::NoSuchClip.to_string())?;
        if bullet.is_some() && !self.is_360_clip(clip) {
            return Err(ONLY_360.into());
        }
        if c.bullet == bullet {
            return Ok(());
        }
        self.edit(now, label, |e| {
            e.timeline.set_bullet(clip, bullet).map_err(err)
        })
    }

    /// The type of the boundary between two clips: cross dissolve or fade through colour.
    pub(super) fn set_dissolve(
        &mut self,
        (left, right): (ClipId, ClipId),
        on: bool,
        label: &'static str,
        now: Instant,
    ) -> Result<(), String> {
        let b = self
            .boundary_of(left, right)
            .ok_or(EditError::NoSuchBoundary.to_string())?;
        let was = self.project.timeline.clips[b + 1].dissolve_in;
        if was == on {
            return Ok(());
        }
        self.edit(now, label, |e| e.timeline.set_dissolve(b, on).map_err(err))
    }

    /// The colour of the fade at the start (`fade_in`) or the end of a clip.
    pub(super) fn set_fade_colour(
        &mut self,
        clip: ClipId,
        fade_in: bool,
        colour: Rgb,
        label: &'static str,
        now: Instant,
    ) -> Result<(), String> {
        let c = self
            .project
            .timeline
            .get(clip)
            .ok_or(EditError::NoSuchClip.to_string())?;
        let was = if fade_in {
            c.fade_in_colour
        } else {
            c.fade_out_colour
        };
        if was == colour {
            return Ok(());
        }
        self.edit(now, label, |e| {
            e.timeline
                .set_fade_colour(clip, fade_in, colour)
                .map_err(err)
        })
    }

    /// The colour of the fades at the two ends of the video (REQ-083): the first clip's
    /// fade in and the last clip's fade out.
    pub(super) fn set_video_fade_colour(
        &mut self,
        colour: Rgb,
        label: &'static str,
        now: Instant,
    ) -> Result<(), String> {
        let tl = &self.project.timeline;
        let (Some(first), Some(last)) = (tl.clips.first(), tl.clips.last()) else {
            return Err(EditError::EmptyTimeline.to_string());
        };
        let (first, last, same) = (
            first.id,
            last.id,
            first.fade_in_colour == colour && last.fade_out_colour == colour,
        );
        if same {
            return Ok(());
        }
        self.edit(now, label, |e| {
            e.timeline
                .set_fade_colour(first, true, colour)
                .map_err(err)?;
            e.timeline.set_fade_colour(last, false, colour).map_err(err)
        })
    }

    /// Adds, changes or removes an added audio track of a clip (REQ-386).
    pub(super) fn set_added_track(
        &mut self,
        clip: ClipId,
        ordinal: u8,
        change: Option<AddedTrack>,
        label: &'static str,
        now: Instant,
    ) -> Result<(), String> {
        let c = *self
            .project
            .timeline
            .get(clip)
            .ok_or(EditError::NoSuchClip.to_string())?;
        if change.is_some() && usize::from(ordinal) >= self.audio_track_count(c.media) {
            return Err("The file has no such audio track".into());
        }
        let mut after = self.project.timeline.clone();
        after.set_added_track(clip, ordinal, change).map_err(err)?;
        if after.get(clip) == Some(&c) {
            return Ok(());
        }
        self.edit(now, label, |e| {
            e.timeline
                .set_added_track(clip, ordinal, change)
                .map_err(err)
        })
    }
}
