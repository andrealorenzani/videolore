// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The timeline of 3.3.0: cross dissolve (REQ-383, REQ-384), fade colour (REQ-385), added
//! tracks (REQ-386) and Reverse bullet time (REQ-378, REQ-379).

use super::tests::media;
use super::*;
use crate::added::AddedTrack;
use crate::bullet::{Bullet, BulletError};

fn s(v: f64) -> Micros {
    Micros::from_secs_f64(v)
}

fn overlap(from: f64, len: f64) -> Overlap {
    Overlap {
        id: 1,
        path: "/m/logo.png".into(),
        kind: crate::overlap::Kind::Still,
        from: s(from),
        len: s(len),
        place: crate::frame::CENTRE,
        width: 200,
        height: 200,
        reshaped: false,
        src_w: 10,
        src_h: 10,
    }
}

/// Clips of 4, 6 and 8 s.
fn three() -> Timeline {
    let mut t = Timeline::default();
    for (id, secs) in [(1, 4), (2, 6), (3, 8)] {
        t.append(&media(id, secs, true)).unwrap();
    }
    t
}

fn dissolved() -> Timeline {
    let mut t = three();
    t.set_fade_length(s(1.0)).unwrap();
    for b in [0, 1] {
        t.toggle_fade(b).unwrap();
        t.set_dissolve(b, true).unwrap();
    }
    t
}

fn starts(t: &Timeline) -> Vec<Micros> {
    t.spans().map(|(_, _, start, _)| start).collect()
}

// covers: REQ-383
#[test]
fn a_cross_dissolve_overlaps_the_clips_and_the_later_ones_move_earlier() {
    let t = dissolved();
    assert_eq!(starts(&t), [s(0.0), s(3.0), s(8.0)]);
    assert_eq!(t.duration(), s(16.0), "18 s less two dissolves of 1 s");
    assert_eq!(t.start_of(2), s(8.0));
    assert_eq!(t.start_of(3), t.duration());
    // no fade through black at those boundaries
    for i in 0..3 {
        assert_eq!(t.fades_of(i), (Micros::ZERO, Micros::ZERO), "{i}");
    }
    // during the overlap the incoming clip is the one at the instant
    assert_eq!(t.locate(s(2.9)).unwrap().0, 0);
    assert_eq!(t.locate(s(3.0)), Some((1, s(3.0))));
    assert_eq!(t.locate(s(3.9)), Some((1, s(3.0))));
    assert_eq!(t.locate(s(16.0)), None);
    assert_eq!(t.nearest_boundary(s(7.5)), Some((1, s(8.0))));
    // no footage is cut
    assert_eq!(t.clips.iter().fold(0, |a, c| a + c.src_len().0), 18_000_000);
}

// covers: REQ-383
#[test]
fn the_dissolve_is_clamped_to_half_of_the_shorter_clip() {
    let mut t = dissolved();
    t.set_fade_length(s(10.0)).unwrap();
    assert_eq!(t.dissolve_at(0), s(2.0), "half of the 4 s clip");
    assert_eq!(t.dissolve_at(1), s(3.0));
    // a trim below the dissolve length clamps it
    let id = t.clips[0].id;
    t.trim(id, s(0.0), s(1.0), s(4.0), Micros(1)).unwrap();
    assert_eq!(t.dissolve_at(0), s(0.5));
    assert_eq!(t.duration(), s(1.0 + 6.0 + 8.0 - 0.5 - 3.0));
}

// covers: REQ-384
#[test]
fn only_a_boundary_with_a_fade_on_both_sides_can_dissolve() {
    let mut t = three();
    assert_eq!(t.set_dissolve(0, true), Err(EditError::NoDissolve));
    t.toggle_fade(0).unwrap();
    for side in [FadeSide::OutOnly, FadeSide::InOnly] {
        t.set_fade_side(0, side).unwrap();
        assert_eq!(t.set_dissolve(0, true), Err(EditError::NoDissolve));
    }
    t.set_fade_side(0, FadeSide::Both).unwrap();
    t.set_dissolve(0, true).unwrap();
    assert!(EditError::NoDissolve.to_string().contains("both sides"));
    // choosing one side takes the dissolve away
    t.set_fade_side(0, FadeSide::OutOnly).unwrap();
    assert!(!t.clips[1].dissolve_in);
    assert_eq!(t.duration(), s(18.0));
    assert_eq!(t.set_dissolve(5, true), Err(EditError::NoDissolve));
}

// covers: REQ-383, REQ-384
#[test]
fn edits_keep_the_dissolve_only_while_its_boundary_exists() {
    // removing, reordering and inserting break the pair
    let mut t = dissolved();
    let (a, b, c) = (t.clips[0].id, t.clips[1].id, t.clips[2].id);
    t.remove(a).unwrap();
    assert!(!t.clips[0].dissolve_in && t.clips[1].dissolve_in);
    let mut t = dissolved();
    t.move_to(c, 0).unwrap();
    assert!(t.clips.iter().all(|x| !x.dissolve_in || x.id == b));
    assert_eq!(t.dissolve_at(0), Micros::ZERO);
    // a split of the incoming clip keeps it on the left part; the right part has none
    let mut t = dissolved();
    t.split(s(5.0), Micros(1)).unwrap();
    assert!(t.clips[1].dissolve_in && !t.clips[2].dissolve_in);
    assert_eq!(t.dissolve_at(0), s(1.0));
    assert_eq!(
        t.dissolve_at(2),
        s(1.0),
        "the dissolve to the third clip stays"
    );
    // a pasted copy has none
    let template = t.clips[1];
    let id = t.insert_at(&template, t.duration(), Micros(1)).unwrap();
    assert!(!t.get(id).unwrap().dissolve_in);
    // the type moves with its fade
    let mut t = three();
    t.toggle_fade(0).unwrap();
    t.set_dissolve(0, true).unwrap();
    t.move_fade((a, b), (b, c)).unwrap();
    assert!(t.clips[2].dissolve_in && !t.clips[1].dissolve_in);
    // removing the fade removes it
    t.toggle_fade(1).unwrap();
    assert!(!t.clips[2].dissolve_in);
    let mut t = dissolved();
    t.clear_fades();
    assert!(t.clips.iter().all(|x| !x.dissolve_in));
    let mut t = dissolved();
    t.set_clip_fades(b, false).unwrap();
    assert!(t.clips.iter().all(|x| !x.dissolve_in));
}

// covers: REQ-383
#[test]
fn clips_joined_by_a_dissolve_are_not_merged_and_the_clips_items_move_with_them() {
    let mut t = Timeline::default();
    t.append(&media(1, 10, true)).unwrap();
    t.split(s(5.0), Micros(1)).unwrap();
    let (a, b) = (t.clips[0].id, t.clips[1].id);
    assert!(t.can_merge(a));
    t.toggle_fade(0).unwrap();
    t.set_dissolve(0, true).unwrap();
    assert_eq!(t.merge_block_reason(a), Some(HAS_DISSOLVE));
    // an overlap of the second clip starts with its clip, earlier than before
    t.add_overlap(b, overlap(1.0, 1.0)).unwrap();
    assert_eq!(t.start_of(1) + t.overlaps_of(b)[0].from, s(5.5));
}

// covers: REQ-385
#[test]
fn fade_colours_belong_to_the_clip_edges() {
    let mut t = three();
    let red = crate::frame::Rgb(255, 0, 0);
    let (a, b) = (t.clips[0].id, t.clips[1].id);
    assert_eq!(t.clips[0].fade_in_colour, crate::frame::Rgb::BLACK);
    t.set_fade_colour(a, true, red).unwrap();
    t.set_fade_colour(a, false, red).unwrap();
    assert_eq!(
        t.set_fade_colour(ClipId(99), true, red),
        Err(EditError::NoSuchClip)
    );
    // a split: each outer edge keeps its colour, the new boundary is black
    let right = t.split(s(2.0), Micros(1)).unwrap();
    let (left, right) = (*t.get(a).unwrap(), *t.get(right).unwrap());
    assert_eq!(
        (left.fade_in_colour, left.fade_out_colour),
        (red, crate::frame::Rgb::BLACK)
    );
    assert_eq!(
        (right.fade_in_colour, right.fade_out_colour),
        (crate::frame::Rgb::BLACK, red)
    );
    // merging gives the colours back
    t.merge(a).unwrap();
    assert_eq!(t.get(a).unwrap().fade_out_colour, red);
    // default colours are not written
    let json = serde_json::to_string(t.get(b).unwrap()).unwrap();
    assert!(!json.contains("colour") && !json.contains("dissolve") && !json.contains("bullet"));
    assert!(!json.contains("added_tracks"), "{json}");
}

fn track(ordinal: u8) -> Option<AddedTrack> {
    Some(AddedTrack {
        ordinal,
        separate: false,
        volume: 50,
    })
}

// covers: REQ-386
#[test]
fn added_tracks_are_set_removed_and_block_merging() {
    let mut t = Timeline::default();
    t.append(&media(1, 10, true)).unwrap();
    t.split(s(5.0), Micros(1)).unwrap();
    let (a, b) = (t.clips[0].id, t.clips[1].id);
    assert_eq!(
        t.set_added_track(a, 0, track(0)),
        Err(EditError::AddedTrack)
    );
    assert_eq!(
        t.set_added_track(a, 1, track(2)),
        Err(EditError::AddedTrack)
    );
    t.set_added_track(a, 1, track(1)).unwrap();
    assert!(t.any_added_track());
    assert_eq!(t.merge_block_reason(a), Some(DIFFERENT_ADDED_TRACKS));
    t.set_added_track(b, 1, track(1)).unwrap();
    assert!(t.can_merge(a));
    // the track chosen as the main one is no added track any more
    t.set_audio_track(a, 1).unwrap();
    assert!(t.get(a).unwrap().added_tracks.is_empty());
    t.set_added_track(b, 1, None).unwrap();
    assert!(!t.any_added_track());
    for i in 1..=8 {
        t.set_added_track(b, i, track(i)).unwrap();
    }
    assert_eq!(
        t.set_added_track(b, 9, track(9)),
        Err(EditError::AddedTrack)
    );
    assert_eq!(
        t.set_added_track(ClipId(99), 1, None),
        Err(EditError::NoSuchClip)
    );
}

fn bullet() -> Bullet {
    Bullet {
        initial: s(1.0),
        turn: s(2.0),
        last: s(1.0),
        ..Bullet::new(s(4.0))
    }
}

/// A 10 s clip with the effect on the frame at 4 s, then a 4 s clip.
fn with_bullet() -> (Timeline, ClipId) {
    let mut t = Timeline::default();
    t.append(&media(1, 10, true)).unwrap();
    t.append(&media(2, 4, true)).unwrap();
    let id = t.clips[0].id;
    t.set_bullet(id, Some(bullet())).unwrap();
    (t, id)
}

// covers: REQ-379
#[test]
fn the_clip_grows_by_the_three_lengths_and_what_follows_moves() {
    let (mut t, id) = with_bullet();
    assert_eq!(t.get(id).unwrap().len(), s(14.0));
    assert_eq!(t.duration(), s(18.0));
    assert_eq!(t.start_of(1), s(14.0));
    let c = *t.get(id).unwrap();
    // before the effect, on the held frame, after it
    assert_eq!(c.src_at(s(2.0)), s(2.0));
    assert_eq!(c.src_at(s(6.0)), s(4.0));
    assert_eq!(c.to_timeline(s(8.0)), s(12.0));
    assert!(t.any_bullet());
    t.set_bullet(id, None).unwrap();
    assert_eq!(t.duration(), s(14.0));
}

// covers: REQ-378
#[test]
fn the_effect_needs_footage_normal_speed_and_one_per_clip() {
    let (mut t, id) = with_bullet();
    let early = Bullet {
        initial: s(3.0),
        ..Bullet::new(s(2.0))
    };
    assert_eq!(
        t.set_bullet(id, Some(early)),
        Err(EditError::Bullet(BulletError::Before))
    );
    assert_eq!(t.get(id).unwrap().bullet, Some(bullet()), "unchanged");
    assert_eq!(t.set_speed(id, 1500), Err(EditError::BulletSpeed));
    t.set_speed(id, 1000).unwrap();
    let other = t.clips[1].id;
    t.set_speed(other, 1500).unwrap();
    assert_eq!(
        t.set_bullet(other, Some(Bullet::new(s(2.0)))),
        Err(EditError::BulletSpeed)
    );
    assert_eq!(t.set_bullet(ClipId(99), None), Err(EditError::NoSuchClip));
    // a second effect replaces the first
    let again = Bullet {
        turn: s(3.0),
        ..bullet()
    };
    t.set_bullet(id, Some(again)).unwrap();
    assert_eq!(t.get(id).unwrap().bullet, Some(again));
}

// covers: REQ-379
#[test]
fn splits_trims_and_merges_respect_the_footage_of_the_effect() {
    // a split inside the effect (3 s to 9 s on the timeline) is refused
    for at in [3.5, 6.0, 8.5] {
        let (mut t, _) = with_bullet();
        assert_eq!(
            t.split(s(at), Micros(1)),
            Err(EditError::BulletFootage),
            "{at}"
        );
        assert_eq!(t.clips.len(), 2);
    }
    // outside it, the part with the footage keeps the effect
    let (mut t, id) = with_bullet();
    let right = t.split(s(2.0), Micros(1)).unwrap();
    assert_eq!(t.get(id).unwrap().bullet, None);
    assert_eq!(t.get(right).unwrap().bullet, Some(bullet()));
    assert_eq!(t.merge_block_reason(id), Some(HAS_BULLET));
    let (mut t, id) = with_bullet();
    let right = t.split(s(10.0), Micros(1)).unwrap();
    assert_eq!(t.get(id).unwrap().bullet, Some(bullet()));
    assert_eq!(t.get(right).unwrap().bullet, None);
    assert_eq!(t.get(right).unwrap().src_in, s(6.0));
    // a trim may not cut into it
    let (mut t, id) = with_bullet();
    assert_eq!(
        t.trim(id, s(3.5), s(10.0), s(10.0), Micros(1)),
        Err(EditError::BulletFootage)
    );
    assert_eq!(
        t.trim(id, s(0.0), s(4.5), s(10.0), Micros(1)),
        Err(EditError::BulletFootage)
    );
    t.trim(id, s(3.0), s(5.0), s(10.0), Micros(1)).unwrap();
    assert_eq!(t.get(id).unwrap().len(), s(6.0));
    // dragging an edge moves by timeline time outside the effect
    let (t, id) = with_bullet();
    let frame = s(0.1);
    assert_eq!(
        t.trimmed_by_edge(id, ClipEdge::End, s(-1.0), s(10.0), frame),
        Some((s(0.0), s(9.0)))
    );
}

// covers: REQ-378
#[test]
fn an_effect_that_is_off_or_does_not_fit_draws_nothing() {
    let (t, id) = with_bullet();
    let mut c = *t.get(id).unwrap();
    c.bullet = Some(Bullet {
        off: true,
        ..bullet()
    });
    assert_eq!((c.bullet_map(), c.len()), (None, s(10.0)));
    c.bullet = Some(bullet());
    c.src_out = s(4.5);
    assert_eq!(c.len(), s(4.5));
}

// covers: REQ-379
#[test]
fn removing_the_effect_cuts_the_overlaps_back_inside_the_clip() {
    let (mut t, id) = with_bullet();
    t.add_overlap(id, overlap(9.0, 4.0)).unwrap();
    t.set_bullet(id, None).unwrap();
    assert_eq!(t.overlaps_of(id)[0].len, s(1.0));
}
