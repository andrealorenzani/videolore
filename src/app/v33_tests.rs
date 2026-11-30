// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! 3.3.0 in the application: Reverse bullet time (REQ-378..380), the type and colour of
//! the fades (REQ-383..385) and the added audio tracks (REQ-386, REQ-387).

use super::clip_effects::ONLY_360;
use super::effects_tests::{ids, three};
use super::tests::{FakeDialogs, state};
use super::*;
use crate::added::AddedTrack;
use crate::bullet::{Bullet, Rotation};
use crate::frame::Rgb;
use crate::media::AudioTrack;
use crate::render::{self, Plan, Source};

fn s(v: f64) -> Micros {
    Micros::from_secs_f64(v)
}

/// Three clips; the media of the first is a 360 video.
fn loaded() -> (tempfile::TempDir, AppState, Vec<ClipId>) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = state(FakeDialogs::default());
    three(&mut app, dir.path());
    let f = &mut app.project.media[0].format;
    f.spherical = Some(true);
    let c = ids(&app);
    (dir, app, c)
}

fn go(app: &mut AppState, cmd: Command) -> Result<(), String> {
    app.dispatch(cmd, Instant::now())
}

fn two_tracks(app: &mut AppState, media: usize) {
    app.project.media[media].format.audio_tracks = Some(
        (0..2)
            .map(|ordinal| AudioTrack {
                ordinal,
                language: (ordinal == 1).then(|| "ita".to_string()),
                title: (ordinal == 1).then(|| "Voice".to_string()),
                channels: 2,
            })
            .collect(),
    );
}

fn apply(target: Target) -> Command {
    Command::ApplyEffect {
        effect: EffectKind::BulletTime,
        target,
    }
}

// covers: REQ-378
#[test]
fn bullet_time_is_offered_for_360_clips_only_and_opens_with_the_defaults() {
    let (_d, mut app, c) = loaded();
    let flat = apply(Target::Clip(c[1]));
    assert!(!app.is_enabled(&flat));
    assert_eq!(app.disabled_reason(&flat), Some(ONLY_360));
    assert_eq!(go(&mut app, flat).unwrap_err(), ONLY_360);
    assert_eq!(
        app.bullet_target(Target::Clip(ClipId(99))),
        Err(effects::SELECT_A_CLIP)
    );
    // on the 360 clip: nothing changes until Apply, and the popup has the playhead's frame
    go(&mut app, Command::Seek(s(1.5))).unwrap();
    app.selected_clip = None;
    let n = app.history.undo_len();
    go(&mut app, apply(Target::WholeVideo)).unwrap();
    assert_eq!(app.history.undo_len(), n);
    assert_eq!(app.popups.instance, Some(Instance::Bullet(c[0])));
    assert!(
        app.popup_title(Popup::Instance)
            .starts_with("Reverse bullet time")
    );
    assert_eq!(
        app.instance_start(Instance::Bullet(c[0])),
        Some(Micros::ZERO)
    );
    let b = app.bullet_default(c[0]).unwrap();
    assert_eq!(
        (b.frame, b.initial, b.rotation, b.turn, b.last),
        (s(1.5), s(1.0), Rotation::Horizontal, s(4.0), s(1.0))
    );
    // with the playhead elsewhere: the middle of the clip
    let second = app.project.timeline.start_of(1);
    go(&mut app, Command::Seek(second)).unwrap();
    let other = app.bullet_default(c[0]).unwrap();
    let clip = app.project.timeline.clips[0];
    assert_eq!(other.frame, Micros(clip.src_len().0 / 2));
}

// covers: REQ-378, REQ-379
#[test]
fn setting_the_effect_is_one_undo_step_and_a_refusal_changes_nothing() {
    let (_d, mut app, c) = loaded();
    let before = app.project.timeline.duration();
    let b = Bullet::new(s(2.0));
    let set = |bullet| Command::SetBullet { clip: c[0], bullet };
    // an initial length of 3 s on a frame 2 s into the clip
    let long = Bullet {
        initial: s(3.0),
        ..b
    };
    let n = app.history.undo_len();
    let e = go(&mut app, set(Some(long))).unwrap_err();
    assert!(e.contains("before the frame"), "{e}");
    assert_eq!(app.history.undo_len(), n);
    go(&mut app, set(Some(b))).unwrap();
    assert_eq!(app.history.undo_label(), Some("Reverse bullet time"));
    assert_eq!(app.project.timeline.duration(), before + s(6.0));
    go(&mut app, set(Some(b))).unwrap();
    assert_eq!(app.history.undo_len(), n + 1, "no change, no step");
    // the column lists it in the picture group, and a click opens its popup
    app.selected_clip = Some(c[0]);
    let rows = app.applied().unwrap().rows;
    let row = rows
        .iter()
        .find(|r| r.name == "Reverse bullet time")
        .unwrap();
    assert_eq!(row.row, None);
    assert!(
        row.open
            .contains(&Command::OpenInstance(Instance::Bullet(c[0])))
    );
    let turned = Bullet {
        rotation: Rotation::Vertical,
        turn: s(2.0),
        ..b
    };
    go(&mut app, set(Some(turned))).unwrap();
    go(&mut app, Command::Undo).unwrap();
    assert_eq!(
        app.project.timeline.clips[0].bullet,
        Some(b),
        "the old settings"
    );
    go(&mut app, set(None)).unwrap();
    assert_eq!(app.history.undo_label(), Some("Remove Reverse bullet time"));
    assert_eq!(app.project.timeline.duration(), before);
    // never on a flat clip
    let flat = Command::SetBullet {
        clip: c[1],
        bullet: Some(b),
    };
    assert_eq!(go(&mut app, flat).unwrap_err(), ONLY_360);
}

// covers: REQ-380, REQ-381
#[test]
fn the_still_of_the_preview_turns_the_camera_during_the_hold() {
    let (_d, mut app, c) = loaded();
    let b = Bullet {
        initial: s(1.0),
        turn: s(4.0),
        ..Bullet::new(s(2.0))
    };
    go(
        &mut app,
        Command::SetBullet {
            clip: c[0],
            bullet: Some(b),
        },
    )
    .unwrap();
    let g = render::output_geometry(&app.project, &Default::default()).unwrap();
    let key = |t: f64| render::frame_key(&app.project, s(t), Source::Export, &g).unwrap();
    let yaw = |t: f64| key(t).camera.unwrap().yaw_cd;
    // the hold runs from 3 s to 7 s
    assert_eq!(yaw(3.0), 0);
    assert_eq!(yaw(4.0), 9000, "a quarter of the turn: to the right");
    assert_eq!(yaw(6.0), -9000);
    assert_eq!(yaw(7.0), 0);
    assert_eq!(key(4.0).frame, key(6.0).frame, "the frame is held");
    assert_ne!(key(1.0).frame, key(8.0).frame);
}

// covers: REQ-378
#[test]
fn a_file_analysed_again_as_flat_keeps_the_effect_without_drawing_it() {
    let (_d, mut app, c) = loaded();
    two_tracks(&mut app, 0);
    go(
        &mut app,
        Command::SetBullet {
            clip: c[0],
            bullet: Some(Bullet::new(s(2.0))),
        },
    )
    .unwrap();
    let media = app.project.media[0].id;
    app.project
        .timeline
        .set_added_track(
            c[0],
            1,
            Some(AddedTrack {
                ordinal: 1,
                ..Default::default()
            }),
        )
        .unwrap();
    app.project.media[0].format.spherical = Some(false);
    app.project.media[0].format.audio_tracks = Some(vec![]);
    app.refit_clip_effects(media);
    let clip = app.project.timeline.clips[0];
    assert!(clip.bullet.is_some() && clip.bullet_map().is_none());
    assert!(clip.added_tracks.is_empty());
    assert!(app.status.contains("not a 360 video"), "{}", app.status);
    // and drawn again when it is 360 again
    app.project.media[0].format.spherical = Some(true);
    app.refit_clip_effects(media);
    assert!(app.project.timeline.clips[0].bullet_map().is_some());
}

// covers: REQ-383, REQ-384
#[test]
fn the_type_of_a_boundary_is_one_undo_step_and_needs_a_fade_on_both_sides() {
    let (_d, mut app, c) = loaded();
    let dissolve = |on| Command::SetDissolve {
        left: c[0],
        right: c[1],
        on,
    };
    let e = go(&mut app, dissolve(true)).unwrap_err();
    assert_eq!(e, crate::timeline::NO_DISSOLVE);
    go(&mut app, Command::ToggleFade(0)).unwrap();
    let before = app.project.timeline.duration();
    let n = app.history.undo_len();
    go(&mut app, dissolve(false)).unwrap();
    assert_eq!(
        app.history.undo_len(),
        n,
        "it is the fade through colour already"
    );
    go(&mut app, Command::Seek(before)).unwrap();
    go(&mut app, dissolve(true)).unwrap();
    assert_eq!(app.history.undo_label(), Some("Cross dissolve"));
    assert_eq!(app.project.timeline.duration(), before - s(0.5));
    assert!(app.playhead <= app.project.timeline.duration());
    go(&mut app, Command::Undo).unwrap();
    assert!(!app.project.timeline.clips[1].dissolve_in);
    assert_eq!(app.project.timeline.duration(), before);
    go(&mut app, dissolve(true)).unwrap();
    go(&mut app, dissolve(false)).unwrap();
    assert_eq!(app.history.undo_label(), Some("Fade through colour"));
    let gone = Command::SetDissolve {
        left: c[0],
        right: c[2],
        on: true,
    };
    assert!(!app.is_enabled(&gone));
}

// covers: REQ-385
#[test]
fn fade_colours_are_chosen_per_edge_or_for_the_whole_video() {
    let (_d, mut app, c) = loaded();
    let red = Rgb(255, 0, 0);
    let set = Command::SetFadeColour {
        clip: c[1],
        fade_in: true,
        colour: red,
    };
    let n = app.history.undo_len();
    go(&mut app, set.clone()).unwrap();
    go(&mut app, set).unwrap();
    assert_eq!(app.history.undo_len(), n + 1);
    assert_eq!(app.history.undo_label(), Some("Fade colour"));
    assert_eq!(app.project.timeline.clips[1].fade_in_colour, red);
    go(&mut app, Command::Undo).unwrap();
    assert_eq!(app.project.timeline.clips[1].fade_in_colour, Rgb::BLACK);
    let white = Rgb(255, 255, 255);
    go(&mut app, Command::SetVideoFadeColour(white)).unwrap();
    go(&mut app, Command::SetVideoFadeColour(white)).unwrap();
    assert_eq!(app.history.undo_len(), n + 1);
    let clips = &app.project.timeline.clips;
    assert_eq!(
        (clips[0].fade_in_colour, clips[2].fade_out_colour),
        (white, white)
    );
    assert_eq!(clips[1].fade_in_colour, Rgb::BLACK);
    app.project.timeline.clips.clear();
    assert!(go(&mut app, Command::SetVideoFadeColour(white)).is_err());
}

// covers: REQ-386
#[test]
fn added_tracks_are_one_undo_step_each() {
    let (_d, mut app, c) = loaded();
    let change = |change| Command::SetAddedTrack {
        clip: c[0],
        ordinal: 1,
        change,
    };
    let mix = AddedTrack {
        ordinal: 1,
        separate: false,
        volume: 100,
    };
    let e = go(&mut app, change(Some(mix))).unwrap_err();
    assert!(e.contains("no such audio track"), "{e}");
    two_tracks(&mut app, 0);
    let n = app.history.undo_len();
    go(&mut app, change(Some(mix))).unwrap();
    go(&mut app, change(Some(mix))).unwrap();
    assert_eq!(app.history.undo_len(), n + 1);
    assert_eq!(app.history.undo_label(), Some("Added audio track"));
    go(&mut app, change(Some(AddedTrack { volume: 40, ..mix }))).unwrap();
    go(&mut app, Command::Undo).unwrap();
    assert_eq!(app.project.timeline.clips[0].added_tracks.get(1), Some(mix));
    go(&mut app, change(None)).unwrap();
    assert!(app.project.timeline.clips[0].added_tracks.is_empty());
}

// covers: REQ-383, REQ-387
#[test]
fn the_export_names_the_separate_streams_and_refuses_a_container_without_room() {
    let (_d, mut app, c) = loaded();
    two_tracks(&mut app, 1);
    let own = AddedTrack {
        ordinal: 1,
        separate: true,
        volume: 100,
    };
    app.project
        .timeline
        .set_added_track(c[1], 1, Some(own))
        .unwrap();
    let enc: std::collections::BTreeSet<String> =
        ["libx264", "aac", "libmp3lame"].map(String::from).into();
    let plan = render::plan_export(&app.project, &enc, |_, _| true).unwrap();
    let Plan::Reencode { graph, .. } = &plan else {
        panic!("a separate track is never stream copied")
    };
    assert_eq!(graph.separate.len(), 1);
    assert_eq!(
        (
            graph.separate[0].language.as_str(),
            graph.separate[0].title.as_str()
        ),
        ("ita", "Voice")
    );
    assert!(
        graph
            .graph
            .contains("concat=n=3:v=1:a=2[outv][outa][outs0]"),
        "{}",
        graph.graph
    );
    let dir = tempfile::tempdir().unwrap();
    let paths = render::ExportPaths {
        output: &dir.path().join("o.mp4"),
        concat_list: &dir.path().join("c"),
        graph_script: &dir.path().join("g"),
    };
    let version = crate::ffmpeg::FfVersion::Release(7, 0, 0);
    let args: Vec<String> = render::export_args(&plan, &paths, version, None, None)
        .unwrap()
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let line = args.join(" ");
    assert!(
        line.contains(
            "-map [outa] -map [outs0] -metadata:s:a:1 language=ita -metadata:s:a:1 title=Voice"
        ),
        "{line}"
    );
    // MP3 holds one stream only
    let mp3 = crate::format::AudioChoice::Mp3;
    let e = render::plan_audio_only(&app.project, &enc, mp3).unwrap_err();
    assert!(matches!(e, render::RenderError::SeparateTracks(_)), "{e}");
    let m4a = crate::format::AudioChoice::Aac;
    assert_eq!(
        render::plan_audio_only(&app.project, &enc, m4a)
            .unwrap()
            .graph
            .separate
            .len(),
        1
    );
    // the preview does not play it
    let preview = render::preview_audio_args(
        &app.project,
        Micros::ZERO,
        48_000,
        2,
        version,
        &dir.path().join("a"),
        Source::Export,
    )
    .unwrap();
    assert!(
        preview
            .iter()
            .all(|a| !a.to_string_lossy().contains("outs0"))
    );
    // a cross dissolve joins the two clips in the graph
    go(&mut app, Command::ToggleFade(0)).unwrap();
    go(
        &mut app,
        Command::SetDissolve {
            left: c[0],
            right: c[1],
            on: true,
        },
    )
    .unwrap();
    let g = render::output_geometry(&app.project, &enc).unwrap();
    let Plan::Reencode { graph, .. } =
        render::plan_export(&app.project, &enc, |_, _| true).unwrap()
    else {
        panic!()
    };
    assert!(
        graph.graph.contains("xfade=transition=fade"),
        "{}",
        graph.graph
    );
    assert_eq!(
        graph.graph.matches("acrossfade=").count(),
        2,
        "main and separate"
    );
    assert!(graph.graph.contains("concat=n=2:v=1:a=2"));
    // the frame of the dissolve knows the outgoing picture
    let at = app.project.timeline.start_of(1) + s(0.1);
    let key = render::frame_key(&app.project, at, Source::Export, &g).unwrap();
    assert!(key.dissolve.is_some());
    assert_eq!(key.background_name(), None);
    let expected = render::expected_frames(&app.project, g.fps);
    let length = (app.project.timeline.duration().as_secs_f64() * g.fps.as_f64()).round();
    assert!(
        (expected as f64 - length).abs() <= 2.0,
        "{expected} {length}"
    );
}
