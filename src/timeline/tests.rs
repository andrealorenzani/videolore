// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use super::*;
use crate::media::{MediaFormat, MediaItem};
use std::path::PathBuf;

pub fn media(id: u64, secs: i64, video: bool) -> MediaItem {
    MediaItem {
        id: MediaId(id),
        path: PathBuf::from(format!("/m/{id}.mp4")),
        name: format!("{id}.mp4"),
        duration: Micros(secs * 1_000_000),
        format: MediaFormat {
            container: "mp4".into(),
            vcodec: video.then(|| "h264".into()),
            acodec: Some("aac".into()),
            width: 1280,
            height: 720,
            fps: crate::time::Fps::new(30, 1),
            ..Default::default()
        },
        stat: None,
        missing: false,
        status: Default::default(),
        proxy: Default::default(),
        from: None,
    }
}

const F: Micros = Micros(33_333);

fn s(n: i64) -> Micros {
    Micros(n * 1_000_000)
}

fn neg(n: i64) -> Micros {
    Micros(-n * 1_000_000)
}

fn track() -> Timeline {
    let mut t = Timeline::default();
    t.append(&media(1, 4, true)).unwrap();
    t.append(&media(2, 6, true)).unwrap();
    t
}

// covers: REQ-005
#[test]
fn append_places_clips_end_to_end() {
    let t = track();
    assert_eq!(t.clips.len(), 2);
    assert_eq!(t.duration(), s(10));
    assert_eq!(t.start_of(1), s(4));
    assert_eq!(t.locate(s(4)), Some((1, s(4))));
    assert_eq!(t.locate(s(10)), None);
    // contiguous: each clip starts where the previous ends
    let mut end = Micros::ZERO;
    for (i, c) in t.clips.iter().enumerate() {
        assert_eq!(t.start_of(i), end);
        end = end + c.len();
    }
}

// covers: REQ-002
#[test]
fn audio_only_cannot_be_placed() {
    let mut t = Timeline::default();
    let e = t.append(&media(3, 2, false)).unwrap_err();
    assert_eq!(e, EditError::NoVideo("3.mp4".into()));
    let mut m = media(4, 2, true);
    m.missing = true;
    assert!(matches!(t.append(&m), Err(EditError::MissingMedia(_))));
    let mut z = media(5, 0, true);
    z.duration = Micros::ZERO;
    assert_eq!(t.append(&z), Err(EditError::InvalidRange));
}

// covers: REQ-006
#[test]
fn split_keeps_total_length() {
    let mut t = track();
    let right = t.split(s(5), F).unwrap();
    assert_eq!(t.clips.len(), 3);
    assert_eq!(t.duration(), s(10));
    assert_eq!(t.clips[1].src_out, s(1));
    assert_eq!(t.clips[2].id, right);
    assert_eq!(t.clips[2].src_in, s(1));
    assert_eq!(t.split(s(4), F), Err(EditError::NotInsideClip));
    assert_eq!(t.split(s(99), F), Err(EditError::NotInsideClip));
    assert_eq!(t.split(Micros(10), F), Err(EditError::NotInsideClip));
}

// covers: REQ-007
#[test]
fn cut_and_paste_ripple() {
    let mut t = track();
    let first = t.clips[0].id;
    let c = t.remove(first).unwrap();
    assert_eq!(t.duration(), s(6));
    assert_eq!(t.remove(first), Err(EditError::NoSuchClip));
    // paste at the end
    let id = t.insert_at(&c, s(6), F).unwrap();
    assert_eq!(t.clips.last().unwrap().id, id);
    // paste at a boundary (start)
    t.insert_at(&c, Micros::ZERO, F).unwrap();
    assert_eq!(t.clips[0].media, MediaId(1));
    assert_eq!(t.duration(), s(14));
    // paste in the middle of a clip splits it and ripples right
    let before = t.duration();
    let id = t.insert_at(&c, s(6), F).unwrap();
    assert_eq!(t.duration(), before + c.len());
    let i = t.index_of(id).unwrap();
    assert_eq!(t.start_of(i), s(6));
    // too close to an edge: snaps to the nearest boundary
    let n = t.clips.len();
    t.insert_at(&c, Micros(10), F).unwrap();
    assert_eq!(t.clips.len(), n + 1);
    assert_eq!(t.clips[0].media, MediaId(1));
    let end_of_first = t.start_of(1);
    t.insert_at(&c, end_of_first - Micros(10), F).unwrap();
    let empty = Clip::new(ClipId(0), MediaId(1), s(1), s(1));
    assert_eq!(t.insert_at(&empty, s(0), F), Err(EditError::InvalidRange));
}

// covers: REQ-008
#[test]
fn merge_only_contiguous_same_source() {
    let mut t = track();
    let a = t.clips[0].id;
    assert!(!t.can_merge(a));
    assert_eq!(t.merge(a), Err(EditError::NotMergeable));
    let right = t.split(s(2), F).unwrap();
    assert!(t.can_merge(a));
    assert!(!t.can_merge(right)); // next clip is another file
    t.toggle_fade(0).unwrap();
    t.toggle_fade(1).unwrap();
    t.merge(a).unwrap();
    assert_eq!(t.clips.len(), 2);
    assert_eq!(t.clips[0].src_out, s(4));
    assert!(t.has_fade(0)); // fade after the merged clip survives
    assert!(!t.can_merge(ClipId(999)));
    // not contiguous in source: trim makes a gap
    let r = t.split(s(2), F).unwrap();
    t.trim(r, s(3), s(4), s(4), F).unwrap();
    assert!(!t.can_merge(a));
}

// covers: REQ-009
#[test]
fn trim_is_clamped_to_source() {
    let mut t = track();
    let a = t.clips[0].id;
    t.trim(a, Micros(-5), s(99), s(4), F).unwrap();
    assert_eq!((t.clips[0].src_in, t.clips[0].src_out), (s(0), s(4)));
    t.trim(a, s(1), s(3), s(4), F).unwrap();
    assert_eq!(t.clips[0].len(), s(2));
    assert_eq!(t.duration(), s(8));
    assert_eq!(t.trim(a, s(3), s(3), s(4), F), Err(EditError::InvalidRange));
    assert_eq!(
        t.trim(ClipId(77), s(0), s(1), s(4), F),
        Err(EditError::NoSuchClip)
    );
}

// covers: REQ-191
#[test]
fn dragging_an_edge_trims_in_whole_frames_inside_the_source() {
    let mut t = Timeline::default();
    t.append(&media(1, 4, true)).unwrap();
    let a = t.clips[0].id;
    let at = |t: &Timeline, e, d| t.trimmed_by_edge(a, e, d, s(4), F);
    // the right edge 1 s to the left: 1 s shorter, within one frame
    let (i, o) = at(&t, ClipEdge::End, neg(1)).unwrap();
    assert_eq!(i, s(0));
    assert!(((s(4) - o) - s(1)).0.abs() <= F.0, "{o:?}");
    assert_eq!(((s(4) - o).0 % F.0), 0, "whole frames");
    // the left edge 0.5 s to the right
    let (i, o) = at(&t, ClipEdge::Start, Micros(500_000)).unwrap();
    assert!((i - Micros(500_000)).0.abs() <= F.0 && o == s(4));
    // limits: the source, and one frame at least
    assert_eq!(at(&t, ClipEdge::End, s(9)).unwrap().1, s(4));
    assert_eq!(at(&t, ClipEdge::Start, neg(9)).unwrap().0, s(0));
    assert_eq!(at(&t, ClipEdge::End, neg(99)).unwrap(), (s(0), F));
    assert_eq!(at(&t, ClipEdge::Start, s(99)).unwrap(), (s(4) - F, s(4)));
    assert!(
        t.trimmed_by_edge(ClipId(9), ClipEdge::End, s(1), s(4), F)
            .is_none()
    );
    // the same trim as the clip details make
    let (i, o) = at(&t, ClipEdge::End, neg(1)).unwrap();
    let mut u = t.clone();
    u.trim(a, i, o, s(4), F).unwrap();
    assert_eq!(u.duration(), o);
    // a clip already trimmed moves from its own edges
    t.trim(a, s(1), s(3), s(4), F).unwrap();
    assert_eq!(at(&t, ClipEdge::End, s(5)).unwrap(), (s(1), s(4)));
    assert_eq!(at(&t, ClipEdge::Start, neg(5)).unwrap(), (s(0), s(3)));
}

// covers: REQ-193
#[test]
fn a_fade_moves_to_an_empty_boundary_only() {
    let mut t = Timeline::default();
    for i in 1..=4 {
        t.append(&media(i, 2, true)).unwrap();
    }
    let ids: Vec<ClipId> = t.clips.iter().map(|c| c.id).collect();
    let (b0, b1, b2) = ((ids[0], ids[1]), (ids[1], ids[2]), (ids[2], ids[3]));
    t.toggle_fade(0).unwrap();
    t.toggle_fade(2).unwrap();
    // boundary 1 -> 2 (indexes 0 and 1)
    t.move_fade(b0, b1).unwrap();
    assert!(!t.has_fade(0) && t.has_fade(1) && t.has_fade(2));
    // a boundary keeps at most one fade
    assert_eq!(t.move_fade(b1, b2), Err(EditError::BoundaryTaken));
    // no fade to move, no such boundary: nothing changes
    assert_eq!(t.move_fade(b0, b1), Err(EditError::NoSuchBoundary));
    assert_eq!(
        t.move_fade(b1, (ids[0], ids[3])),
        Err(EditError::NoSuchBoundary)
    );
    assert!(!t.has_fade(0) && t.has_fade(1) && t.has_fade(2));
    assert!(EditError::BoundaryTaken.to_string().contains("already"));
}

// covers: REQ-010
#[test]
fn move_reorders_with_ripple() {
    let mut t = track();
    let a = t.clips[0].id;
    t.toggle_fade(0).unwrap();
    t.move_to(a, 5).unwrap();
    assert_eq!(t.clips[1].id, a);
    assert_eq!(t.start_of(1), s(6));
    assert!(t.fades.is_empty()); // the boundary no longer exists
    assert_eq!(t.move_to(ClipId(42), 0), Err(EditError::NoSuchClip));
}

// covers: REQ-011
#[test]
fn fade_toggle_and_lengths() {
    let mut t = track();
    assert!(t.toggle_fade(0).unwrap());
    assert!(t.has_fade(0));
    assert_eq!(t.fades_of(0), (Micros::ZERO, MAX_FADE));
    assert_eq!(t.fades_of(1), (MAX_FADE, Micros::ZERO));
    assert_eq!(t.fades_of(9), (Micros::ZERO, Micros::ZERO));
    assert_eq!(t.duration(), s(10)); // clips are not shortened
    assert!(!t.toggle_fade(0).unwrap());
    assert!(!t.has_fade(0));
    assert_eq!(t.toggle_fade(1), Err(EditError::NoSuchBoundary));
    let short = Clip::new(ClipId(1), MediaId(1), s(0), Micros(600_000));
    assert_eq!(short.fade_len(), Micros(300_000));
    // split keeps the fade on the right half's boundary
    t.toggle_fade(0).unwrap();
    let right = t.split(s(2), F).unwrap();
    assert!(t.fades.contains(&(right, t.clips[2].id)));
}

#[test]
fn nearest_boundary() {
    let t = track();
    assert_eq!(t.nearest_boundary(s(1)), Some((0, s(4))));
    let mut t3 = track();
    t3.append(&media(3, 2, true)).unwrap();
    assert_eq!(t3.nearest_boundary(s(9)), Some((1, s(10))));
    assert_eq!(Timeline::default().nearest_boundary(s(1)), None);
}

fn three() -> Timeline {
    let mut t = track();
    t.append(&media(3, 5, true)).unwrap();
    t
}

// covers: REQ-083, REQ-011
#[test]
fn fade_on_a_clip_sets_both_of_its_edges() {
    // (a) the middle clip: its two boundaries, nothing at the start or end
    let mut t = three();
    let ids: Vec<ClipId> = t.clips.iter().map(|c| c.id).collect();
    t.set_clip_fades(ids[1], true).unwrap();
    assert!(t.has_fade(0) && t.has_fade(1));
    assert!(!t.start_fade() && !t.end_fade());
    assert!(t.clip_has_fades(ids[1]));
    assert!(!t.clip_has_fades(ids[0]));
    // removing it from the clip removes both edges
    t.set_clip_fades(ids[1], false).unwrap();
    assert!(!t.has_any_fade());
    // (b) the first clip: fade from black at the start + its boundary
    t.set_clip_fades(ids[0], true).unwrap();
    assert!(t.start_fade() && t.has_fade(0) && !t.has_fade(1) && !t.end_fade());
    assert_eq!(t.fades_of(0), (MAX_FADE, MAX_FADE));
    // the last clip: its boundary + fade to black at the end
    t.set_clip_fades(ids[2], true).unwrap();
    assert!(t.end_fade() && t.has_fade(1));
    assert_eq!(t.fades_of(2), (MAX_FADE, MAX_FADE));
    assert_eq!(
        t.set_clip_fades(ClipId(99), true),
        Err(EditError::NoSuchClip)
    );
    assert!(!t.clip_has_fades(ClipId(99)));
    t.clear_fades();
    assert!(!t.has_any_fade());
}

// covers: REQ-083, REQ-011
#[test]
fn whole_video_fades_stay_at_the_video_edges() {
    let mut t = three();
    assert_eq!(
        Timeline::default().set_edge_fades(true),
        Err(EditError::EmptyTimeline)
    );
    t.set_edge_fades(true).unwrap();
    assert!(t.fades.is_empty(), "no boundary fades");
    assert_eq!(t.fades_of(0), (MAX_FADE, Micros::ZERO));
    assert_eq!(t.fades_of(2), (Micros::ZERO, MAX_FADE));
    // deleting the first clip removes its start fade (REQ-083): it belongs to the clip
    let first = t.clips[0].id;
    t.remove(first).unwrap();
    assert_eq!(t.fades_of(0).0, Micros::ZERO);
    assert_eq!(t.fades_of(1), (Micros::ZERO, MAX_FADE));
    // moving the first clip to the end: its start fade moves with it (a boundary fade
    // is not there, so nothing shows at the start)
    let mut u = three();
    u.set_edge_fades(true).unwrap();
    let first = u.clips[0].id;
    u.move_to(first, 9).unwrap();
    assert_eq!(u.fades_of(0).0, Micros::ZERO);
    assert_eq!(u.fades_of(2), (Micros::ZERO, Micros::ZERO));
    assert!(u.clips[2].fade_in && !u.start_fade());
    // a clip shorter than 1 s fades over half its length
    let mut short = Timeline::default();
    short.append(&media(1, 4, true)).unwrap();
    let id = short.clips[0].id;
    short.trim(id, s(0), Micros(600_000), s(4), F).unwrap();
    short.set_edge_fades(true).unwrap();
    assert_eq!(short.fades_of(0), (Micros(300_000), Micros(300_000)));
    t.set_edge_fades(false).unwrap();
    assert!(!t.start_fade() && !t.end_fade());
}

// covers: REQ-084, REQ-020, REQ-008
#[test]
fn clip_volume_follows_split_copy_and_reorder_and_blocks_merge() {
    let mut t = track();
    let a = t.clips[0].id;
    assert!(!t.clips[0].has_volume());
    t.set_clip_volume(a, 250, false).unwrap();
    assert_eq!(t.clips[0].volume, 100, "never above 100%");
    t.set_clip_volume(a, 50, true).unwrap();
    assert!(t.clips[0].has_volume());
    assert_eq!(
        t.set_clip_volume(ClipId(77), 1, false),
        Err(EditError::NoSuchClip)
    );
    // (c) split keeps the level on both halves; the halves can be merged back
    let right = t.split(s(2), F).unwrap();
    assert_eq!((t.clips[0].volume, t.clips[0].muted), (50, true));
    let r = *t.get(right).unwrap();
    assert_eq!((r.volume, r.muted), (50, true));
    assert!(t.can_merge(a));
    // a copy keeps it, so does a move
    let id = t.insert_at(&r, t.duration(), F).unwrap();
    assert_eq!(t.get(id).unwrap().volume, 50);
    t.move_to(id, 0).unwrap();
    assert_eq!(t.clips[0].volume, 50);
    // different volumes: no merge, with the reason
    t.set_clip_volume(right, 80, true).unwrap();
    assert!(!t.can_merge(a));
    assert_eq!(t.merge_block_reason(a), Some(DIFFERENT_VOLUMES));
    assert_eq!(t.merge(a), Err(EditError::NotMergeable));
    assert_eq!(
        t.merge_block_reason(right),
        None,
        "not contiguous: other reason"
    );
    t.set_clip_volume(right, 50, true).unwrap();
    t.merge(a).unwrap();
}

// covers: REQ-135
#[test]
fn lut_rules_set_remove_split_merge_and_remove_clip() {
    let mut t = track();
    let a = t.clips[0].id;
    assert!(!t.any_lut());
    assert_eq!(
        t.set_lut(FrameTarget::Clip(ClipId(99)), Some("x.cube".into())),
        Err(EditError::NoSuchClip)
    );
    t.set_lut(FrameTarget::Clip(a), Some("/l/a.cube".into()))
        .unwrap();
    t.set_lut(FrameTarget::Whole, Some("/l/w.cube".into()))
        .unwrap();
    assert!(t.any_lut());
    // the whole-video LUT is a copy on each clip and replaces the clip's own (REQ-147)
    assert_eq!(t.lut_of(FrameTarget::Clip(a)), Some("/l/w.cube"));
    assert_eq!(t.lut_of(FrameTarget::Whole), Some("/l/w.cube"));
    t.set_lut(FrameTarget::Clip(a), Some("/l/a.cube".into()))
        .unwrap();
    // split: both halves have it, and can merge back
    let right = t.split(s(2), F).unwrap();
    assert_eq!(t.lut_of(FrameTarget::Clip(right)), Some("/l/a.cube"));
    assert!(t.can_merge(a));
    // different files block the merge, with the reason
    t.set_lut(FrameTarget::Clip(right), Some("/l/b.cube".into()))
        .unwrap();
    assert_eq!(t.merge_block_reason(a), Some(DIFFERENT_LUTS));
    t.set_lut(FrameTarget::Clip(right), None).unwrap();
    assert_eq!(t.merge_block_reason(a), Some(DIFFERENT_LUTS));
    t.set_lut(FrameTarget::Whole, None).unwrap();
    t.merge(a).unwrap();
    assert!(t.clip_luts.is_empty(), "empty entries are removed");
    // removing a clip drops its entry; an empty path removes
    t.set_lut(FrameTarget::Clip(a), Some("/l/a.cube".into()))
        .unwrap();
    t.set_lut(FrameTarget::Clip(a), Some(String::new()))
        .unwrap();
    assert!(t.clip_luts.is_empty());
    t.set_lut(FrameTarget::Clip(a), Some("/l/a.cube".into()))
        .unwrap();
    t.remove(a).unwrap();
    assert!(t.clip_luts.is_empty());
    t.set_lut(FrameTarget::Whole, None).unwrap();
    assert!(!t.any_lut());
}

// covers: REQ-114
#[test]
fn clean_audio_follows_split_copy_and_move_and_blocks_merge() {
    let mut t = track();
    let a = t.clips[0].id;
    assert!(!t.any_clean_audio());
    assert_eq!(
        t.set_clean_audio(&[], true),
        Err(EditError::NothingSelected)
    );
    assert_eq!(
        t.set_clean_audio(&[ClipId(77)], true),
        Err(EditError::NoSuchClip)
    );
    t.set_clean_audio(&[a], true).unwrap();
    assert!(t.any_clean_audio());
    let right = t.split(s(2), F).unwrap();
    assert!(t.clips[0].clean_audio && t.get(right).unwrap().clean_audio);
    assert!(t.can_merge(a));
    let r = *t.get(right).unwrap();
    let id = t.insert_at(&r, t.duration(), F).unwrap();
    assert!(t.get(id).unwrap().clean_audio);
    t.move_to(id, 0).unwrap();
    assert!(t.clips[0].clean_audio);
    t.set_clean_audio(&[right], false).unwrap();
    assert!(!t.can_merge(a));
    assert_eq!(t.merge_block_reason(a), Some(DIFFERENT_CLEAN_AUDIO));
    assert_eq!(t.merge(a), Err(EditError::NotMergeable));
    t.set_clean_audio(&[right], true).unwrap();
    t.merge(a).unwrap();
    // old files have it off
    let c: Clip = serde_json::from_str(r#"{"id":1,"media":2,"src_in":0,"src_out":5}"#).unwrap();
    assert!(!c.clean_audio);
}

// covers: REQ-094
#[test]
fn clips_and_timelines_of_1_1_read_with_defaults() {
    let c: Clip = serde_json::from_str(r#"{"id":1,"media":2,"src_in":0,"src_out":5}"#).unwrap();
    assert_eq!((c.volume, c.muted), (100, false));
    let t: Timeline = serde_json::from_str(r#"{"clips":[],"fades":[],"next_clip_id":0}"#).unwrap();
    assert!(!t.start_fade() && !t.end_fade());
}

fn one() -> (Timeline, ClipId) {
    let mut t = Timeline::default();
    let id = t.append(&media(1, 8, true)).unwrap();
    (t, id)
}

fn sc(p: u16) -> Scale {
    Scale {
        permille: p,
        dx: 0,
        dy: 0,
    }
}

// covers: REQ-129
// covers: REQ-130
#[test]
fn scale_and_move_start_with_one_key_and_a_second_add_does_nothing() {
    let (mut t, id) = one();
    let c = FrameTarget::Clip(id);
    assert!(t.add_scale(c).unwrap());
    assert!(!t.add_scale(c).unwrap());
    assert!(t.add_move(FrameTarget::Whole).unwrap());
    assert_eq!(
        t.scale_keys(c),
        &[Key {
            t: Micros::ZERO,
            v: Scale::NORMAL,
            ease: Default::default(),
        }]
    );
    // the copy is the clip's own (2.2.0): the whole video has no keys to read
    assert_eq!(t.move_keys(c).len(), 1);
    assert!(t.move_keys(FrameTarget::Whole).is_empty());
    assert!(t.has_frame_effect());
    t.remove_scale(c).unwrap();
    assert_eq!(t.remove_scale(c), Err(EditError::NoSuchEffect));
    assert_eq!(
        t.remove_move(FrameTarget::Whole),
        Err(EditError::NoSuchEffect)
    );
    t.remove_move(c).unwrap();
    assert!(t.clip_frames.is_empty(), "empty entries are removed");
    assert_eq!(
        t.add_scale(FrameTarget::Clip(ClipId(99))),
        Err(EditError::NoSuchClip)
    );
    assert_eq!(
        Timeline::default().add_move(FrameTarget::Whole),
        Err(EditError::EmptyTimeline)
    );
}

// covers: REQ-147, REQ-148
#[test]
fn a_whole_video_scale_is_a_copy_on_each_clip_each_edited_alone() {
    let mut t = track(); // clips of 4 s and 6 s
    let (a, b) = (t.clips[0].id, t.clips[1].id);
    let (ca, cb) = (FrameTarget::Clip(a), FrameTarget::Clip(b));
    let w = FrameTarget::Whole;
    assert!(t.add_scale(w).unwrap());
    assert!(!t.add_scale(w).unwrap(), "no second copy");
    assert_eq!(t.scale_keys(ca).len(), 1);
    assert_eq!(t.scale_keys(cb).len(), 1);
    // there is no whole-video state to read or edit any more (REQ-200)
    assert!(t.scale_keys(w).is_empty());
    assert_eq!(
        t.add_scale_key(w, s(2), sc(1500)),
        Err(EditError::NoSuchEffect)
    );
    // a key on clip 2 changes clip 2 only
    t.add_scale_key(cb, s(5), sc(2000)).unwrap();
    t.add_scale_key(cb, s(2), sc(1500)).unwrap();
    t.set_scale_key(cb, s(2), sc(700)).unwrap();
    assert_eq!(t.scale_keys(ca).len(), 1);
    assert_eq!(t.scale_keys(cb).len(), 3);
    assert_eq!(t.scale_keys(cb)[1].v.permille, 700);
    // removing clip 2's copy leaves clip 1's
    t.remove_scale(cb).unwrap();
    assert_eq!(t.scale_keys(ca).len(), 1);
    assert!(t.scale_keys(cb).is_empty());
    // deleting a clip takes its copy; a clip added later has none (REQ-147)
    t.remove(a).unwrap();
    assert!(t.frames_of(a).is_none());
    let c = t.append(&media(9, 3, true)).unwrap();
    assert!(t.frames_of(c).is_none());
    assert!(t.clip_frames.is_empty());
}

// covers: REQ-147
#[test]
fn a_whole_video_move_and_lut_are_one_copy_per_clip_and_fades_stay_with_clips() {
    let mut t = track();
    let (a, b) = (t.clips[0].id, t.clips[1].id);
    let w = FrameTarget::Whole;
    // a clip that has a Move keeps its own and gets no second copy
    t.add_move(FrameTarget::Clip(b)).unwrap();
    t.set_move_key(FrameTarget::Clip(b), t.clips[1].src_in, Pos { x: 1, y: 2 })
        .unwrap();
    assert!(t.add_move(w).unwrap());
    assert_eq!(t.move_keys(FrameTarget::Clip(b))[0].v, Pos { x: 1, y: 2 });
    assert_eq!(t.move_keys(FrameTarget::Clip(a))[0].v, frame::CENTRE);
    // the Apply LUT: one copy per clip, later clips have none
    t.set_lut(w, Some("/l/a.cube".into())).unwrap();
    let c = t.append(&media(9, 3, true)).unwrap();
    assert_eq!(t.lut_of(FrameTarget::Clip(a)), Some("/l/a.cube"));
    assert_eq!(t.lut_of(FrameTarget::Clip(c)), None);
    // the whole-video fade sits on the first and the last clip
    t.set_edge_fades(true).unwrap();
    assert!(t.clips[0].fade_in && t.clips[2].fade_out && !t.clips[1].fade_in);
    assert!(!t.clips[0].fade_out && !t.clips[2].fade_in);
    // a split keeps the start fade on the left half and the end fade on the right one
    let right = t.split(s(1), F).unwrap();
    assert!(t.get(a).unwrap().fade_in && !t.get(a).unwrap().fade_out);
    assert!(!t.get(right).unwrap().fade_in);
}

// covers: REQ-129
#[test]
fn keys_are_added_set_removed_and_clamped() {
    let (mut t, id) = one();
    let c = FrameTarget::Clip(id);
    assert_eq!(
        t.set_scale_key(c, s(1), sc(500)),
        Err(EditError::NoSuchEffect)
    );
    t.add_scale(c).unwrap();
    t.add_scale_key(c, s(4), sc(2000)).unwrap();
    assert_eq!(
        t.add_scale_key(c, s(4), sc(1)),
        Err(EditError::Key(KeyError::SameTime))
    );
    t.set_scale_key(c, s(4), sc(9000)).unwrap();
    assert_eq!(t.scale_keys(c)[1].v.permille, 4000);
    t.set_scale_key(c, s(2), sc(1)).unwrap();
    assert_eq!(t.scale_keys(c)[1].v.permille, 100);
    t.remove_scale_key(c, s(2)).unwrap();
    t.remove_scale_key(c, s(4)).unwrap();
    assert_eq!(
        t.remove_scale_key(c, Micros::ZERO),
        Err(EditError::Key(KeyError::LastKey))
    );
    t.add_move(c).unwrap();
    t.add_move_key(c, s(1), Pos { x: 60000, y: 1 }).unwrap();
    t.set_move_key(c, s(1), Pos { x: 65000, y: 2 }).unwrap();
    assert_eq!(t.move_keys(c)[1].v, Pos { x: 10000, y: 2 });
    t.remove_move_key(c, s(1)).unwrap();
    t.remove_move(c).unwrap();
    assert_eq!(
        t.add_move_key(c, s(1), frame::CENTRE),
        Err(EditError::NoSuchEffect)
    );
    assert_eq!(t.key_time(c, s(3)), Some(s(3)));
    assert_eq!(t.key_time(FrameTarget::Whole, s(3)), None);
    assert_eq!(t.key_time(FrameTarget::Clip(ClipId(9)), s(3)), None);
}

// covers: REQ-129
#[test]
fn split_gives_both_halves_the_path_and_trim_keeps_keys() {
    let (mut t, id) = one();
    let c = FrameTarget::Clip(id);
    t.add_scale(c).unwrap();
    t.add_scale_key(c, s(8), sc(2000)).unwrap();
    let right = t.split(s(4), F).unwrap();
    assert_eq!(t.scale_keys(c), t.scale_keys(FrameTarget::Clip(right)));
    // the value at the new edge is the one the path had there
    let st = t.frame_stack(1);
    let p = st.at(Micros::ZERO);
    assert!((p.factor - 1.5).abs() < 1e-9);
    t.trim(right, s(6), s(8), s(8), F).unwrap();
    assert_eq!(t.scale_keys(FrameTarget::Clip(right)).len(), 2);
    t.remove(right).unwrap();
    assert!(t.frames_of(right).is_none());
}

// covers: REQ-129
#[test]
fn merge_needs_equal_keys() {
    let (mut t, id) = one();
    let right = t.split(s(4), F).unwrap();
    assert!(t.can_merge(id));
    t.add_scale(FrameTarget::Clip(right)).unwrap();
    assert!(!t.can_merge(id));
    assert_eq!(t.merge_block_reason(id), Some(DIFFERENT_FRAMES));
    t.add_scale(FrameTarget::Clip(id)).unwrap();
    assert!(!t.can_merge(id));
    t.add_scale_key(FrameTarget::Clip(id), s(4), Scale::NORMAL)
        .unwrap();
    t.add_scale_key(FrameTarget::Clip(right), Micros::ZERO, Scale::NORMAL)
        .unwrap();
    t.merge(id).unwrap();
    assert!(t.frames_of(right).is_none());
    assert_eq!(t.scale_keys(FrameTarget::Clip(id)).len(), 2);
}

// covers: REQ-124
// covers: REQ-131
#[test]
fn change_aspect_is_one_effect_of_the_whole_video() {
    let (mut t, _) = one();
    assert!(!t.has_frame_effect());
    t.set_frame_aspect(Some(FrameAspect::default())).unwrap();
    assert!(t.has_frame_effect());
    t.set_frame_aspect(None).unwrap();
    assert!(!t.has_frame_effect());
    assert_eq!(
        Timeline::default().set_frame_aspect(None),
        Err(EditError::EmptyTimeline)
    );
}

// covers: REQ-131
#[test]
fn the_stack_of_a_clip_has_the_whole_video_first() {
    let (mut t, id) = one();
    let right = t.split(s(4), F).unwrap();
    t.add_scale(FrameTarget::Whole).unwrap();
    t.add_move(FrameTarget::Clip(right)).unwrap();
    let st = t.frame_stack(1);
    assert_eq!(st.scale.len(), 1);
    assert_eq!(st.scale[0].offset, s(4));
    assert_eq!(st.moved[0].offset, s(4));
    assert!(t.frame_stack(0).moved.is_empty());
    assert!(t.frame_stack(7).is_empty());
    let _ = id;
}

// covers: REQ-132
#[test]
fn frame_fields_round_trip_and_old_timelines_have_none() {
    let (mut t, id) = one();
    t.add_scale(FrameTarget::Clip(id)).unwrap();
    t.add_move(FrameTarget::Whole).unwrap();
    t.set_frame_aspect(Some(FrameAspect::default())).unwrap();
    let j = serde_json::to_string(&t).unwrap();
    assert_eq!(serde_json::from_str::<Timeline>(&j).unwrap(), t);
    let old = Timeline::default();
    let j = serde_json::to_string(&old).unwrap();
    assert!(!j.contains("frame_aspect") && !j.contains("clip_frames"));
}

// covers: REQ-274
#[test]
fn the_fade_length_is_chosen_within_limits_and_a_short_clip_caps_it() {
    let mut t = three();
    t.toggle_fade(0).unwrap();
    // the usual length until chosen, and not written then
    assert_eq!(t.fades_of(0).1, Micros(500_000));
    assert!(!serde_json::to_string(&t).unwrap().contains("fade_length"));
    t.set_fade_length(Micros(1_500_000)).unwrap();
    assert_eq!(
        (t.fades_of(0).1, t.fades_of(1).0),
        (Micros(1_500_000), Micros(1_500_000))
    );
    assert!(serde_json::to_string(&t).unwrap().contains("fade_length"));
    let back: Timeline = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
    assert_eq!(back.fade_length, Micros(1_500_000));
    // a clip of 2 s allows half of its length
    let mut short = Timeline::default();
    short.append(&media(1, 2, true)).unwrap();
    short.append(&media(2, 5, true)).unwrap();
    short.toggle_fade(0).unwrap();
    short.set_fade_length(Micros(5_000_000)).unwrap();
    assert_eq!(short.fades_of(0).1, Micros(1_000_000));
    // limits: 0.1 s to 10 s
    assert_eq!(
        t.set_fade_length(Micros(99_999)),
        Err(EditError::FadeLength)
    );
    assert_eq!(
        t.set_fade_length(Micros(10_000_001)),
        Err(EditError::FadeLength)
    );
    assert!(t.set_fade_length(Micros(100_000)).is_ok());
}

// covers: REQ-275
#[test]
fn a_fade_can_go_through_black_on_one_side_only() {
    let mut t = three();
    t.toggle_fade(0).unwrap();
    let none = Micros::ZERO;
    let usual = Micros(500_000);
    assert_eq!((t.fades_of(0).1, t.fades_of(1).0), (usual, usual));
    t.set_fade_side(0, FadeSide::OutOnly).unwrap();
    assert_eq!(
        (t.fades_of(0).1, t.fades_of(1).0),
        (usual, none),
        "only the clip before"
    );
    t.set_fade_side(0, FadeSide::InOnly).unwrap();
    assert_eq!(
        (t.fades_of(0).1, t.fades_of(1).0),
        (none, usual),
        "only the clip after"
    );
    // the choice goes with the boundary when the left clip is split, and goes when the fade does
    t.split(s(2), Micros(100_000)).unwrap();
    assert_eq!(t.fade_side(1), FadeSide::InOnly);
    t.toggle_fade(1).unwrap();
    assert!(t.fade_sides.is_empty());
    assert_eq!(
        t.set_fade_side(1, FadeSide::OutOnly),
        Err(EditError::NoSuchBoundary)
    );
    t.toggle_fade(1).unwrap();
    assert_eq!(
        t.fade_side(1),
        FadeSide::Both,
        "a new fade starts with both"
    );
}

// covers: REQ-281
#[test]
fn a_clip_at_200_percent_lasts_half_and_the_timeline_ripples() {
    let mut t = track();
    let (a, b) = (t.clips[0].id, t.clips[1].id);
    assert_eq!(t.set_speed(a, 100), Err(EditError::SpeedRange));
    assert_eq!(t.set_speed(a, 2001), Err(EditError::SpeedRange));
    assert_eq!(t.set_speed(ClipId(99), 1000), Err(EditError::NoSuchClip));
    assert!(!t.any_speed());
    t.set_speed(a, 2000).unwrap();
    assert!(t.any_speed());
    assert_eq!(t.clips[0].len(), s(2), "4 s at 200 % occupy 2 s");
    assert_eq!(t.clips[0].src_len(), s(4));
    assert_eq!(t.start_of(1), s(2), "the next clip ripples");
    assert_eq!(t.duration(), s(8));
    t.set_speed(a, 500).unwrap();
    assert_eq!(t.clips[0].len(), s(8), "50 % doubles the length");
    assert_eq!(t.clips[0].src_at(s(2)), s(1));
    assert_eq!(t.clips[0].to_src(s(2)), s(1));
    // a split cuts the source where the timeline position is
    t.set_speed(a, 2000).unwrap();
    let right = t.split(s(1), Micros(100_000)).unwrap();
    assert_eq!(t.clips[0].src_out, s(2));
    assert_eq!(t.get(right).unwrap().src_in, s(2));
    assert_eq!(
        t.get(right).unwrap().speed,
        2000,
        "the halves keep the speed"
    );
    // merge needs the same speed
    assert_eq!(t.merge_block_reason(a), None);
    assert!(t.can_merge(a));
    t.set_speed(right, 1000).unwrap();
    assert_eq!(t.merge_block_reason(a), Some(DIFFERENT_SPEEDS));
    assert!(!t.can_merge(a));
    let _ = b;
}

// covers: REQ-281
#[test]
fn the_speed_is_saved_only_when_it_is_not_normal_and_keys_follow_it() {
    let mut t = track();
    let a = t.clips[0].id;
    let normal = serde_json::to_string(&t.clips[0]).unwrap();
    assert!(!normal.contains("speed"));
    t.set_speed(a, 1500).unwrap();
    let json = serde_json::to_string(&t.clips[0]).unwrap();
    assert!(json.contains("\"speed\":1500"));
    let back: Clip = serde_json::from_str(&json).unwrap();
    assert_eq!(back.speed, 1500);
    // keys stay in source time; the picture effects see them on the timeline's clock
    t.add_scale(FrameTarget::Clip(a)).unwrap();
    t.add_scale_key(FrameTarget::Clip(a), s(3), Scale::NORMAL)
        .unwrap();
    let st = t.frame_stack(0);
    let last = st.scale[0].keys.last().unwrap().t;
    let first = st.scale[0].keys.first().unwrap().t;
    assert_eq!(first, Micros::ZERO);
    assert_eq!(last, s(2), "3 s of source at 150 % is 2 s of timeline");
    // trimming by an edge drag moves the source by the timeline distance times the speed
    let (i, _) = t
        .trimmed_by_edge(a, ClipEdge::Start, s(1), s(4), Micros(100_000))
        .unwrap();
    assert_eq!(i, Micros(1_500_000));
}
