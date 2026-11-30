// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Interface tests of 3.3.0: the Reverse bullet time popup (REQ-378), the Type and Colour
//! of the fades (REQ-383..385) and the Add track list (REQ-386).

use super::clip_popups as popups;
use super::ux_tests::Harness;
use super::*;
use crate::app::clip_effects::ONLY_360;
use crate::app::tests::{FakeDialogs, files, import, state};
use crate::app::{Instance, Popup, Target};
use crate::bullet::Rotation;
use crate::media::AudioTrack;

fn s(n: i64) -> Micros {
    Micros(n * 1_000_000)
}

/// Two clips; the media of the first is a 360 video.
fn loaded() -> (tempfile::TempDir, AppState) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = state(FakeDialogs::default());
    import(&mut app, files(dir.path()));
    let now = Instant::now();
    for i in [0, 1] {
        app.dispatch(Command::Append(Some(app.project.media[i].id)), now)
            .unwrap();
    }
    app.project.media[0].format.spherical = Some(true);
    app.dispatch(Command::Seek(s(2)), now).unwrap();
    app.frame = Some(crate::preview::Frame {
        pts: Micros::ZERO,
        width: 64,
        height: 36,
        rgba: vec![0; 64 * 36 * 4],
    });
    app.frame_serial += 1;
    (dir, app)
}

fn open(app: &mut AppState, i: Instance) {
    app.popups.instance = Some(i);
    app.popups.show(Popup::Instance);
}

// covers: REQ-378
#[test]
fn the_effects_list_greys_bullet_time_out_on_a_flat_clip() {
    let (_d, mut app) = loaded();
    let (full, flat) = (
        app.project.timeline.clips[0].id,
        app.project.timeline.clips[1].id,
    );
    app.selected_clip = Some(flat);
    // a tall window shows the whole Effects section
    let mut h = Harness::new(app, 1280.0, 1000.0);
    let row = h.find("Reverse bullet time").expect("the row");
    h.click(row.rect.center());
    assert_eq!(h.app.popups.instance, None, "greyed out");
    let drop = Command::ApplyEffect {
        effect: crate::app::EffectKind::BulletTime,
        target: Target::Selected,
    };
    assert_eq!(h.app.disabled_reason(&drop), Some(ONLY_360));
    h.app.selected_clip = Some(full);
    h.idle(2);
    let row = h.find("Reverse bullet time").expect("the row");
    h.click(row.rect.center());
    assert_eq!(h.app.popups.instance, Some(Instance::Bullet(full)));
}

// covers: REQ-378, REQ-380
#[test]
fn the_popup_has_the_five_fields_with_their_defaults_and_apply_sets_the_effect() {
    let (_d, mut app) = loaded();
    let c = app.project.timeline.clips[0].id;
    open(&mut app, Instance::Bullet(c));
    let mut h = Harness::new(app, 1280.0, 800.0);
    for label in [
        popups::FRAME,
        popups::INITIAL,
        popups::ROTATION,
        popups::DURATION,
        popups::FINAL,
        popups::AT_PLAYHEAD,
        "Horizontal",
        "Vertical",
    ] {
        assert!(h.has(label), "{label}: {:?}", h.labels());
    }
    assert!(!h.has(popups::REMOVE));
    h.click_label("Vertical");
    h.click_label(popups::APPLY);
    let b = h.app.project.timeline.clips[0].bullet.expect("set");
    assert_eq!(
        (b.frame, b.initial, b.rotation, b.turn, b.last),
        (s(2), s(1), Rotation::Vertical, s(4), s(1))
    );
    assert_eq!(h.app.history.undo_label(), Some("Reverse bullet time"));
    h.click_label(popups::REMOVE);
    assert_eq!(h.app.project.timeline.clips[0].bullet, None);
    // a clip that is not 360 says why it has no fields
    let flat = h.app.project.timeline.clips[1].id;
    open(&mut h.app, Instance::Bullet(flat));
    h.idle(2);
    assert!(h.has(ONLY_360), "{:?}", h.labels());
}

// covers: REQ-383, REQ-384, REQ-385
#[test]
fn the_fade_popup_has_the_type_and_the_colours() {
    let (_d, mut app) = loaded();
    let (l, r) = (
        app.project.timeline.clips[0].id,
        app.project.timeline.clips[1].id,
    );
    app.dispatch(Command::ToggleFade(0), Instant::now())
        .unwrap();
    open(&mut app, Instance::Fade(l, r));
    let mut h = Harness::new(app, 1280.0, 800.0);
    for label in [
        popups::THROUGH_COLOUR,
        popups::CROSS_DISSOLVE,
        popups::OUT_COLOUR,
        popups::IN_COLOUR,
    ] {
        assert!(h.has(label), "{label}: {:?}", h.labels());
    }
    h.click_label(popups::CROSS_DISSOLVE);
    assert!(h.app.project.timeline.clips[1].dissolve_in);
    h.idle(2);
    assert!(!h.has(popups::OUT_COLOUR), "a dissolve has no colour");
    h.click_label(popups::THROUGH_COLOUR);
    assert!(!h.app.project.timeline.clips[1].dissolve_in);
    // with one side only the dissolve is greyed out
    h.app
        .dispatch(
            Command::SetFadeSide {
                left: l,
                right: r,
                side: crate::timeline::FadeSide::OutOnly,
            },
            Instant::now(),
        )
        .unwrap();
    h.idle(2);
    h.click_label(popups::CROSS_DISSOLVE);
    assert!(!h.app.project.timeline.clips[1].dissolve_in);
    assert!(h.has(crate::timeline::NO_DISSOLVE), "{:?}", h.labels());
    assert!(h.has(popups::OUT_COLOUR) && !h.has(popups::IN_COLOUR));
    // the edges of the video and the Fades window have a colour too
    h.app
        .dispatch(
            Command::SetEdgeFade {
                edge: crate::app::Edge::Start,
                on: true,
            },
            Instant::now(),
        )
        .unwrap();
    open(&mut h.app, Instance::FadeStart);
    h.idle(2);
    assert!(h.has(popups::IN_COLOUR), "{:?}", h.labels());
    h.app.popups.show(Popup::Fades);
    h.idle(2);
    assert!(h.has(popups::VIDEO_COLOUR), "{:?}", h.labels());
}

// covers: REQ-386
#[test]
fn add_track_is_shown_only_for_a_file_with_several_tracks() {
    let (_d, mut app) = loaded();
    let c = app.project.timeline.clips[0].id;
    app.selected_clip = Some(c);
    open(&mut app, Instance::ClipVolume(c));
    let mut h = Harness::new(app, 1280.0, 800.0);
    assert!(!h.has(popups::ADD_TRACK), "one track: {:?}", h.labels());
    h.app.project.media[0].format.audio_tracks = Some(
        (0..2)
            .map(|ordinal| AudioTrack {
                ordinal,
                language: (ordinal == 1).then(|| "eng".to_string()),
                title: None,
                channels: 2,
            })
            .collect(),
    );
    h.idle(2);
    assert!(h.has(popups::ADD_TRACK), "{:?}", h.labels());
    h.click_label(popups::OFF);
    assert!(
        h.has(popups::MIX) && h.has(popups::SEPARATE),
        "{:?}",
        h.labels()
    );
    h.click_label(popups::SEPARATE);
    let t = h.app.project.timeline.clips[0].added_tracks.get(1);
    assert!(t.is_some_and(|t| t.separate && t.volume == 100), "{t:?}");
    h.click_label(popups::SEPARATE);
    h.click_label(popups::MIX);
    let t = h.app.project.timeline.clips[0].added_tracks.get(1);
    assert!(t.is_some_and(|t| !t.separate), "{t:?}");
}
