// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The picture side of a clip on the timeline: its LUT, its Scale and Move keyframes and
//! its own aspect (REQ-124..137, REQ-147).

use super::*;

impl Timeline {
    /// The LUT file path of a clip; for the whole video, the first clip's (REQ-147).
    pub fn lut_of(&self, t: FrameTarget) -> Option<&str> {
        let id = match t {
            FrameTarget::Whole => self.clips.first()?.id,
            FrameTarget::Clip(id) => id,
        };
        self.clip_luts
            .iter()
            .find(|l| l.clip == id)
            .map(|l| l.path.as_str())
    }

    /// Sets (`Some`) or removes (`None`) the LUT of a clip, or of every clip for the whole
    /// video; an unknown clip is refused.
    pub fn set_lut(&mut self, t: FrameTarget, path: Option<String>) -> Result<(), EditError> {
        match t {
            FrameTarget::Clip(id) => {
                self.get(id).ok_or(EditError::NoSuchClip)?;
                self.put_lut(id, path);
            }
            FrameTarget::Whole => {
                if self.clips.is_empty() {
                    return Err(EditError::EmptyTimeline);
                }
                let ids: Vec<ClipId> = self.clips.iter().map(|c| c.id).collect();
                for id in ids {
                    self.put_lut(id, path.clone());
                }
            }
        }
        Ok(())
    }

    pub(super) fn put_lut(&mut self, id: ClipId, path: Option<String>) {
        let path = path.filter(|p| !p.is_empty());
        let strength = self
            .clip_luts
            .iter()
            .find(|l| l.clip == id)
            .map_or(FULL_VOLUME, |l| l.strength);
        self.clip_luts.retain(|l| l.clip != id);
        if let Some(path) = path {
            self.clip_luts.push(ClipLut {
                clip: id,
                path,
                strength,
            });
            self.clip_luts.sort_by_key(|l| l.clip);
        }
    }

    /// The strength of the LUT of `t` (the first clip's for the whole video), 100 when none.
    pub fn lut_strength_of(&self, t: FrameTarget) -> u8 {
        let id = match t {
            FrameTarget::Clip(id) => Some(id),
            FrameTarget::Whole => self.clips.first().map(|c| c.id),
        };
        id.and_then(|id| self.clip_luts.iter().find(|l| l.clip == id))
            .map_or(FULL_VOLUME, |l| l.strength)
    }

    /// Chooses how much of the LUT is used, 0 to 100 % (REQ-289); the target must have one.
    pub fn set_lut_strength(&mut self, t: FrameTarget, percent: u8) -> Result<(), EditError> {
        let ids: Vec<ClipId> = match t {
            FrameTarget::Clip(id) => {
                self.get(id).ok_or(EditError::NoSuchClip)?;
                vec![id]
            }
            FrameTarget::Whole => self.clips.iter().map(|c| c.id).collect(),
        };
        let mut any = false;
        for l in self.clip_luts.iter_mut().filter(|l| ids.contains(&l.clip)) {
            l.strength = percent.min(100);
            any = true;
        }
        if any {
            Ok(())
        } else {
            Err(EditError::NoSuchClip)
        }
    }

    /// True when any Apply LUT exists (the export is then a re-encode, REQ-136).
    pub fn any_lut(&self) -> bool {
        !self.clip_luts.is_empty()
    }

    // ---- Change aspect, Scale and Move (1.5.0) ----

    /// The keyframes of a clip, if it has any.
    pub fn frames_of(&self, id: ClipId) -> Option<&ClipFrames> {
        self.clip_frames.iter().find(|f| f.clip == id)
    }

    /// The (scale, move) keys of a clip, empty when it has none.
    pub(super) fn keys_of(&self, id: ClipId) -> (&[Key<Scale>], &[Key<Pos>]) {
        match self.frames_of(id) {
            Some(f) => (&f.scale, &f.moved),
            None => (&[], &[]),
        }
    }

    /// Stores the keyframes of a clip (replacing its entry; an empty entry is dropped).
    pub fn put_frames(&mut self, f: ClipFrames) {
        self.clip_frames.retain(|x| x.clip != f.clip);
        if !f.scale.is_empty() || !f.moved.is_empty() {
            self.clip_frames.push(f);
            self.clip_frames.sort_by_key(|x| x.clip);
        }
    }

    /// The Scale keys of a clip (source time of its media); none for `Whole`.
    pub fn scale_keys(&self, t: FrameTarget) -> &[Key<Scale>] {
        match t {
            FrameTarget::Whole => &[],
            FrameTarget::Clip(id) => self.keys_of(id).0,
        }
    }

    pub fn move_keys(&self, t: FrameTarget) -> &[Key<Pos>] {
        match t {
            FrameTarget::Whole => &[],
            FrameTarget::Clip(id) => self.keys_of(id).1,
        }
    }

    fn check_target(&self, t: FrameTarget) -> Result<(), EditError> {
        match t {
            FrameTarget::Whole if self.clips.is_empty() => Err(EditError::EmptyTimeline),
            FrameTarget::Clip(id) if self.get(id).is_none() => Err(EditError::NoSuchClip),
            _ => Ok(()),
        }
    }

    /// Runs `f` on the scale keys of `t` (an entry of a clip is made when missing and
    /// dropped again when it ends up empty).
    fn with_scale<R>(
        &mut self,
        t: FrameTarget,
        f: impl FnOnce(&mut Vec<Key<Scale>>) -> R,
    ) -> Result<R, EditError> {
        self.check_target(t)?;
        let FrameTarget::Clip(id) = t else {
            return Err(EditError::NoSuchClip);
        };
        let mut e = self.frames_of(id).cloned().unwrap_or(ClipFrames {
            clip: id,
            scale: vec![],
            moved: vec![],
        });
        let r = f(&mut e.scale);
        self.put_frames(e);
        Ok(r)
    }

    fn with_move<R>(
        &mut self,
        t: FrameTarget,
        f: impl FnOnce(&mut Vec<Key<Pos>>) -> R,
    ) -> Result<R, EditError> {
        self.check_target(t)?;
        let FrameTarget::Clip(id) = t else {
            return Err(EditError::NoSuchClip);
        };
        let mut e = self.frames_of(id).cloned().unwrap_or(ClipFrames {
            clip: id,
            scale: vec![],
            moved: vec![],
        });
        let r = f(&mut e.moved);
        self.put_frames(e);
        Ok(r)
    }

    /// Where a new Scale or Move of a clip starts: its first source instant.
    pub fn frame_start(&self, t: FrameTarget) -> Micros {
        match t {
            FrameTarget::Whole => Micros::ZERO,
            FrameTarget::Clip(id) => self.get(id).map_or(Micros::ZERO, |c| c.src_in),
        }
    }

    /// The time of a key of a clip at timeline position `at`: the clip's source time; none
    /// for `Whole`.
    pub fn key_time(&self, t: FrameTarget, at: Micros) -> Option<Micros> {
        match t {
            FrameTarget::Whole => None,
            FrameTarget::Clip(id) => {
                let i = self.index_of(id)?;
                let c = &self.clips[i];
                Some(c.src_at((at - self.start_of(i)).clamp(Micros::ZERO, c.len())))
            }
        }
    }

    /// Adds Scale (100 %, one keyframe at the start) to a clip, or to every clip that has
    /// none for the whole video (one copy per clip, REQ-148); false when nothing was added.
    pub fn add_scale(&mut self, t: FrameTarget) -> Result<bool, EditError> {
        self.add_normal(
            t,
            |c| c.scale.is_empty(),
            |c, at| {
                c.scale.push(Key {
                    t: at,
                    v: Scale::NORMAL,
                    ease: Default::default(),
                })
            },
        )
    }

    /// Adds Move (centred, one keyframe at the start); false when it is there.
    pub fn add_move(&mut self, t: FrameTarget) -> Result<bool, EditError> {
        self.add_normal(
            t,
            |c| c.moved.is_empty(),
            |c, at| {
                c.moved.push(Key {
                    t: at,
                    v: frame::CENTRE,
                    ease: Default::default(),
                })
            },
        )
    }

    fn add_normal(
        &mut self,
        t: FrameTarget,
        lacks: impl Fn(&ClipFrames) -> bool,
        push: impl Fn(&mut ClipFrames, Micros),
    ) -> Result<bool, EditError> {
        self.check_target(t)?;
        let ids: Vec<(ClipId, Micros)> = match t {
            FrameTarget::Whole => self.clips.iter().map(|c| (c.id, c.src_in)).collect(),
            FrameTarget::Clip(id) => vec![(id, self.frame_start(t))],
        };
        let mut any = false;
        for (id, at) in ids {
            let mut e = self.frames_of(id).cloned().unwrap_or(ClipFrames {
                clip: id,
                scale: vec![],
                moved: vec![],
            });
            if lacks(&e) {
                push(&mut e, at);
                self.put_frames(e);
                any = true;
            }
        }
        Ok(any)
    }

    /// Removes the Scale of one clip (its copy, REQ-148); `Whole` has none.
    pub fn remove_scale(&mut self, t: FrameTarget) -> Result<(), EditError> {
        if self.scale_keys(t).is_empty() {
            return Err(EditError::NoSuchEffect);
        }
        self.remove_kind(t, true)
    }

    pub fn remove_move(&mut self, t: FrameTarget) -> Result<(), EditError> {
        if self.move_keys(t).is_empty() {
            return Err(EditError::NoSuchEffect);
        }
        self.remove_kind(t, false)
    }

    fn remove_kind(&mut self, t: FrameTarget, scale: bool) -> Result<(), EditError> {
        self.check_target(t)?;
        let FrameTarget::Clip(id) = t else {
            return Err(EditError::NoSuchClip);
        };
        if let Some(mut e) = self.frames_of(id).cloned() {
            if scale {
                e.scale.clear();
            } else {
                e.moved.clear();
            }
            self.put_frames(e);
        }
        Ok(())
    }

    /// Sets the Scale key at `at` (adds it when there is none); limits are applied.
    pub fn set_scale_key(
        &mut self,
        t: FrameTarget,
        at: Micros,
        mut v: Scale,
    ) -> Result<(), EditError> {
        v.clamp();
        if self.scale_keys(t).is_empty() {
            return Err(EditError::NoSuchEffect);
        }
        self.with_scale(t, |k| keyframes::set(k, at, v))?
            .map_err(EditError::Key)
    }

    pub fn set_move_key(&mut self, t: FrameTarget, at: Micros, v: Pos) -> Result<(), EditError> {
        let v = Pos {
            x: v.x.min(crate::base::pos::POS_MAX),
            y: v.y.min(crate::base::pos::POS_MAX),
        };
        if self.move_keys(t).is_empty() {
            return Err(EditError::NoSuchEffect);
        }
        self.with_move(t, |k| keyframes::set(k, at, v))?
            .map_err(EditError::Key)
    }

    /// Adds a Scale key (never replaces one).
    pub fn add_scale_key(
        &mut self,
        t: FrameTarget,
        at: Micros,
        mut v: Scale,
    ) -> Result<(), EditError> {
        v.clamp();
        if self.scale_keys(t).is_empty() {
            return Err(EditError::NoSuchEffect);
        }
        self.with_scale(t, |k| keyframes::add(k, at, v))?
            .map_err(EditError::Key)
    }

    pub fn add_move_key(&mut self, t: FrameTarget, at: Micros, v: Pos) -> Result<(), EditError> {
        if self.move_keys(t).is_empty() {
            return Err(EditError::NoSuchEffect);
        }
        self.with_move(t, |k| keyframes::add(k, at, v))?
            .map_err(EditError::Key)
    }

    /// Removes the Scale key at `at`; the last key stays.
    pub fn remove_scale_key(&mut self, t: FrameTarget, at: Micros) -> Result<(), EditError> {
        self.with_scale(t, |k| keyframes::remove(k, at))?
            .map_err(EditError::Key)
    }

    /// Chooses how the Scale or Move value moves on from the key at `at` (REQ-282).
    pub fn set_key_ease(
        &mut self,
        t: FrameTarget,
        scale: bool,
        at: Micros,
        ease: keyframes::Ease,
    ) -> Result<(), EditError> {
        let done = if scale {
            self.with_scale(t, |k| keyframes::set_ease(k, at, ease))?
        } else {
            self.with_move(t, |k| keyframes::set_ease(k, at, ease))?
        };
        done.map_err(EditError::Key)
    }

    /// The easing of the Scale or Move key at `at`.
    pub fn key_ease(&self, t: FrameTarget, scale: bool, at: Micros) -> keyframes::Ease {
        if scale {
            keyframes::ease_at(self.scale_keys(t), at)
        } else {
            keyframes::ease_at(self.move_keys(t), at)
        }
    }

    pub fn remove_move_key(&mut self, t: FrameTarget, at: Micros) -> Result<(), EditError> {
        self.with_move(t, |k| keyframes::remove(k, at))?
            .map_err(EditError::Key)
    }

    /// The Scale keys of a clip in the clip's own time (REQ-204); `None` without any.
    pub fn copy_scale_keys(&self, id: ClipId) -> Option<KeysClip> {
        let c = self.get(id)?;
        let keys = self.keys_of(id).0;
        (!keys.is_empty()).then(|| KeysClip::Scale(keyframes::relative(keys, c.src_in)))
    }

    /// The Move keys of a clip in the clip's own time (REQ-204).
    pub fn copy_move_keys(&self, id: ClipId) -> Option<KeysClip> {
        let c = self.get(id)?;
        let keys = self.keys_of(id).1;
        (!keys.is_empty()).then(|| KeysClip::Move(keyframes::relative(keys, c.src_in)))
    }

    /// Puts copied keys on clip `id` at the same clip times, replacing the keys of that
    /// effect only (REQ-204); the clip's other effects are not touched.
    pub fn paste_keys(&mut self, id: ClipId, keys: &KeysClip) -> Result<(), EditError> {
        let c = *self.get(id).ok_or(EditError::NoSuchClip)?;
        let mut e = self.frames_of(id).cloned().unwrap_or(ClipFrames {
            clip: id,
            scale: vec![],
            moved: vec![],
        });
        match keys {
            KeysClip::Scale(k) => e.scale = keyframes::place(k, c.src_in, c.src_len()),
            KeysClip::Move(k) => e.moved = keyframes::place(k, c.src_in, c.src_len()),
        }
        self.put_frames(e);
        Ok(())
    }

    /// Moves the Scale key of a clip from `from` to `to` (source time, inside the clip).
    pub fn move_scale_key(
        &mut self,
        id: ClipId,
        from: Micros,
        to: Micros,
    ) -> Result<Micros, EditError> {
        let c = *self.get(id).ok_or(EditError::NoSuchClip)?;
        self.with_scale(FrameTarget::Clip(id), |k| {
            keyframes::retime(k, from, to, c.src_in, c.src_out)
        })?
        .map_err(EditError::Key)
    }

    /// Moves the Move key of a clip from `from` to `to` (source time, inside the clip).
    pub fn move_move_key(
        &mut self,
        id: ClipId,
        from: Micros,
        to: Micros,
    ) -> Result<Micros, EditError> {
        let c = *self.get(id).ok_or(EditError::NoSuchClip)?;
        self.with_move(FrameTarget::Clip(id), |k| {
            keyframes::retime(k, from, to, c.src_in, c.src_out)
        })?
        .map_err(EditError::Key)
    }

    /// Sets or removes Change aspect.
    pub fn set_frame_aspect(&mut self, a: Option<FrameAspect>) -> Result<(), EditError> {
        if self.clips.is_empty() {
            return Err(EditError::EmptyTimeline);
        }
        self.frame_aspect = a;
        Ok(())
    }

    /// True when Change aspect, Scale or Move changes the picture (REQ-131: such a project
    /// is always re-encoded).
    pub fn has_frame_effect(&self) -> bool {
        self.frame_aspect.is_some()
            || !self.clip_aspects.is_empty()
            || self.clips.iter().any(|c| {
                let (s, m) = self.keys_of(c.id);
                !s.is_empty() || !m.is_empty()
            })
    }

    /// The clip's own Change aspect (REQ-286), if it has one.
    pub fn own_aspect(&self, id: ClipId) -> Option<FrameAspect> {
        self.clip_aspects
            .iter()
            .find(|a| a.clip == id)
            .map(|a| a.aspect)
    }

    /// Gives a clip its own Change aspect, or takes it away (`None`).
    pub fn set_clip_aspect(
        &mut self,
        id: ClipId,
        aspect: Option<FrameAspect>,
    ) -> Result<(), EditError> {
        self.get(id).ok_or(EditError::NoSuchClip)?;
        self.clip_aspects.retain(|a| a.clip != id);
        if let Some(aspect) = aspect {
            self.clip_aspects.push(ClipAspect { clip: id, aspect });
            self.clip_aspects.sort_by_key(|a| a.clip);
        }
        Ok(())
    }

    /// The Scale and Move keys that act on the clip at `index`: its own copy only, since a
    /// clip has at most one Scale and one Move (REQ-130, REQ-131).
    pub fn frame_stack(&self, index: usize) -> Stack {
        let mut st = Stack::default();
        let Some(c) = self.clips.get(index) else {
            return st;
        };
        let (s, m) = self.keys_of(c.id);
        if !s.is_empty() {
            st.scale.push(Track {
                keys: c.keys_to_timeline(s),
                offset: c.src_in,
            });
        }
        if !m.is_empty() {
            st.moved.push(Track {
                keys: c.keys_to_timeline(m),
                offset: c.src_in,
            });
        }
        st
    }
}
