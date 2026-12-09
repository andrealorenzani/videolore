// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The vignette of a clip (4.1.0, REQ-409 to REQ-411): applying it to a clip or to every
//! clip, changing its settings and removing it. Each change is one undo step.

use super::*;
use crate::effect_order::Row;
use crate::vignette::Vignette;

impl AppState {
    /// The size of the picture a vignette is laid on: the output's.
    pub fn vignette_frame(&self) -> (u32, u32) {
        self.output_size().unwrap_or((1920, 1080))
    }

    /// Gives the clip, or every clip that has none, a vignette with the default settings and
    /// opens its popup (REQ-409).
    pub(super) fn apply_vignette(
        &mut self,
        clip: Option<ClipId>,
        now: Instant,
    ) -> Result<(), String> {
        let new = Vignette::new(self.vignette_frame());
        let tl = &self.project.timeline;
        let needed = match clip {
            Some(id) => tl.get(id).is_some_and(|c| c.vignette.is_none()),
            None => tl.clips.iter().any(|c| c.vignette.is_none()),
        };
        if needed {
            self.edit(now, EffectKind::Vignette.undo_name(), |e| {
                match clip {
                    Some(id) => e.timeline.set_vignette(id, Some(new)).map_err(err)?,
                    None => e.timeline.add_vignette_everywhere(new),
                }
                Ok(())
            })?;
        }
        if let Some(id) = clip.or_else(|| self.clip_at_playhead_or_first()) {
            self.show_instance(Instance::Vignette(id));
        }
        Ok(())
    }

    /// New settings or a new shape of a clip's vignette: one undo step.
    pub(super) fn set_vignette(
        &mut self,
        clip: ClipId,
        vignette: Vignette,
        now: Instant,
    ) -> Result<(), String> {
        let vignette = vignette.clamped();
        let current = self.project.timeline.get(clip).and_then(|c| c.vignette);
        let current = current.ok_or("That clip has no vignette")?;
        if current == vignette {
            return Ok(());
        }
        self.edit(now, "Vignette settings", |e| {
            e.timeline.set_vignette(clip, Some(vignette)).map_err(err)
        })
    }

    pub(super) fn remove_vignette(&mut self, clip: ClipId, now: Instant) -> Result<(), String> {
        self.edit(now, "Remove vignette", |e| {
            e.timeline.set_vignette(clip, None).map_err(err)
        })?;
        // its place in a changed order goes with it
        let rows = self
            .project
            .timeline
            .order_of(clip)
            .iter()
            .copied()
            .filter(|r| *r != Row::Vignette)
            .collect();
        self.project.timeline.set_order(clip, rows);
        if self.popups.instance == Some(Instance::Vignette(clip)) {
            self.popups.close(Popup::Instance);
        }
        Ok(())
    }

    /// The clip whose vignette circle the preview shows: the one of the open popup, while it
    /// is under the playhead (REQ-410).
    pub fn vignette_handles(&self) -> Option<(ClipId, Vignette)> {
        let Some(Instance::Vignette(id)) = self.popups.instance else {
            return None;
        };
        if !self.popups.is_open(Popup::Instance) {
            return None;
        }
        let tl = &self.project.timeline;
        let (i, _) = tl.locate(self.playhead)?;
        let c = &tl.clips[i];
        (c.id == id).then_some(())?;
        Some((id, c.vignette?))
    }
}
