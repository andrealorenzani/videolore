// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Tests of 4.1.0 through the application: the timer (REQ-406 to REQ-408) and the vignette
//! (REQ-409 to REQ-411).

use super::tests::{FakeDialogs, files, import, settle, state};
use super::*;
use crate::effect_order::Row;
use crate::text::TextItem;
use crate::timer::{self, TimerMode, TimerSpec};
use crate::vignette::Vignette;

fn now() -> Instant {
    Instant::now()
}

/// Three clips of 5 s each.
fn three() -> (tempfile::TempDir, AppState) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = state(FakeDialogs::default());
    import(&mut app, files(dir.path()));
    for i in [0, 1, 0] {
        let m = app.project.media[i].id;
        app.dispatch(Command::Append(Some(m)), now()).unwrap();
    }
    settle(&mut app);
    (dir, app)
}

fn run(app: &mut AppState, c: Command) {
    app.dispatch(c, now()).unwrap();
}

fn draft(mode: TimerMode, set_secs: u32) -> TextItem {
    let spec = TimerSpec {
        mode,
        set_secs,
        fade_out_at_zero: false,
    };
    TextItem::new_timer(crate::text::TextId(0), spec, Micros::ZERO)
}

// covers: REQ-406
// covers: REQ-407
// covers: REQ-408
#[test]
fn add_timer_places_a_centred_box_at_the_playhead_and_every_change_is_one_step() {
    let (_dir, mut app) = three();
    run(&mut app, Command::Seek(Micros(2_000_000)));
    run(&mut app, Command::OpenNewTimer);
    assert!(app.popups.new_timer && app.timer_popup());
    let steps = app.history.undo_len();
    run(&mut app, Command::AddTimer(draft(TimerMode::Countdown, 90)));
    assert_eq!(app.history.undo_len(), steps + 1);
    assert_eq!(app.undo_text(), "Undo Add timer");
    let item = app.project.texts.items[0].clone();
    assert_eq!(item.start, Micros(2_000_000));
    assert_eq!(item.timer.unwrap().set_secs, 90);
    assert_eq!((item.place.x, item.place.y), (5000, 5000));
    assert!(item.ttl > Micros::ZERO && item.end() <= app.project.timeline.duration());
    // moving, resizing and new settings
    run(
        &mut app,
        Command::MoveText {
            id: item.id,
            start: Micros(1_000_000),
            ttl: Micros(4_000_000),
        },
    );
    run(
        &mut app,
        Command::ResizeTextBox {
            ids: vec![item.id],
            edge: TextEdge::Bottom,
            value: 600,
        },
    );
    let mut changed = app.project.texts.items[0].clone();
    changed.timer = Some(TimerSpec {
        mode: TimerMode::Growing,
        ..Default::default()
    });
    let before = app.history.undo_len();
    run(&mut app, Command::EditText(changed));
    assert_eq!(app.history.undo_len(), before + 1);
    let stored = app.project.texts.items[0].clone();
    assert_eq!(stored.timer.unwrap().mode, TimerMode::Growing);
    // the text the box is measured with is the widest label of the new settings
    assert_eq!(stored.text, stored.timer.unwrap().widest(stored.ttl));
    // a timer cannot last longer than two hours
    let mut long = stored.clone();
    long.ttl = timer::MAX_LEN + Micros::SECOND;
    let e = app.project.texts.clone().replace(long).unwrap_err();
    assert!(e.to_string().contains(timer::TOO_LONG), "{e}");
    for _ in 0..4 {
        run(&mut app, Command::Undo);
    }
    assert_eq!(app.history.undo_len(), steps);
}

#[test]
fn a_timer_needs_the_playhead_inside_the_video() {
    let mut app = state(FakeDialogs::default());
    assert!(
        app.dispatch(Command::AddTimer(draft(TimerMode::Growing, 0)), now())
            .is_err()
    );
    assert!(app.project.texts.items.is_empty());
}

fn vignette(app: &AppState, i: usize) -> Option<Vignette> {
    app.project.timeline.clips[i].vignette
}

// covers: REQ-409
// covers: REQ-410
// covers: REQ-411
#[test]
fn the_vignette_goes_on_one_clip_or_on_all_and_each_change_is_one_step() {
    let (_dir, mut app) = three();
    let c = app.project.timeline.clips[1].id;
    let steps = app.history.undo_len();
    run(
        &mut app,
        Command::ApplyEffect {
            effect: EffectKind::Vignette,
            target: Target::Clip(c),
        },
    );
    assert_eq!(app.history.undo_len(), steps + 1);
    assert_eq!(app.popups.instance, Some(Instance::Vignette(c)));
    assert!(vignette(&app, 0).is_none() && vignette(&app, 2).is_none());
    let mine = vignette(&app, 1).unwrap();
    assert_eq!(mine, Vignette::new(app.vignette_frame()));
    // the circle is on screen while the popup is open and the clip is under the playhead
    run(&mut app, Command::Seek(Micros(6_000_000)));
    assert_eq!(app.vignette_handles(), Some((c, mine)));
    let other = Vignette {
        dark: 80,
        cx: 300,
        ..mine
    };
    run(
        &mut app,
        Command::SetVignette {
            clip: c,
            vignette: other,
        },
    );
    assert_eq!(app.history.undo_len(), steps + 2);
    // the same settings again are no step
    run(
        &mut app,
        Command::SetVignette {
            clip: c,
            vignette: other,
        },
    );
    assert_eq!(app.history.undo_len(), steps + 2);
    // the whole video: the clips without one get it, the changed one keeps its own
    run(
        &mut app,
        Command::ApplyEffect {
            effect: EffectKind::Vignette,
            target: Target::WholeVideo,
        },
    );
    assert_eq!(app.history.undo_len(), steps + 3);
    assert_eq!(vignette(&app, 1), Some(other));
    assert!(vignette(&app, 0).is_some() && vignette(&app, 2).is_some());
    app.selected_clip = Some(c);
    assert!(
        app.applied()
            .unwrap()
            .rows
            .iter()
            .any(|r| r.row == Some(Row::Vignette))
    );
    run(&mut app, Command::RemoveVignette(c));
    assert_eq!(vignette(&app, 1), None);
    assert!(vignette(&app, 0).is_some());
    assert!(
        app.disabled_reason(&Command::RemoveVignette(c)).is_some(),
        "nothing to remove"
    );
    run(&mut app, Command::Undo);
    assert_eq!(vignette(&app, 1), Some(other));
}
