// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use super::*;
use crate::app::tests::{FakeDialogs, files, import, runner, settle, state_with};
use crate::ffmpeg::CmdOutput;
use crate::handoff::inbox;
use std::sync::Mutex;

fn now() -> Instant {
    Instant::now()
}

struct Setup {
    dir: tempfile::TempDir,
    app: AppState,
    generator: Link,
    /// The arguments of the pictures drawn.
    drawn: Arc<Mutex<Vec<Vec<String>>>>,
}

/// Three clips, a LUT and a vignette on the second one, the playhead on it.
fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let drawn: Arc<Mutex<Vec<Vec<String>>>> = Default::default();
    let seen = Arc::clone(&drawn);
    // the responder asked first answers every raw picture
    let mut fake = runner();
    fake.responders.insert(
        0,
        Box::new(move |_, a| {
            a.iter().any(|x| x == "rawvideo").then(|| {
                seen.lock().unwrap().push(a.to_vec());
                CmdOutput {
                    success: true,
                    stdout: vec![120; 2000 * 1200 * 4],
                    stderr: String::new(),
                }
            })
        }),
    );
    let mut app = state_with(FakeDialogs::default(), fake);
    import(&mut app, files(dir.path()));
    for i in [0, 1, 0] {
        let m = app.project.media[i].id;
        app.dispatch(Command::Append(Some(m)), now()).unwrap();
    }
    settle(&mut app);
    let lut = dir.path().join("old.cube");
    std::fs::write(&lut, crate::lut::tests::identity(2)).unwrap();
    let c = app.project.timeline.clips[1].id;
    app.dispatch(
        Command::SetLut {
            target: FrameTarget::Clip(c),
            path: lut,
        },
        now(),
    )
    .unwrap();
    app.dispatch(
        Command::ApplyEffect {
            effect: EffectKind::Vignette,
            target: Target::Clip(c),
        },
        now(),
    )
    .unwrap();
    app.dispatch(Command::Seek(Micros(6_000_000)), now())
        .unwrap();
    let root = dir.path().join("handoff");
    let bin = dir.path().join("bin");
    app.handoff.link = Some(Link::open(root.clone(), Program::Editor, bin.clone()));
    let generator = Link::open(root, Program::Generator, bin);
    Setup {
        dir,
        app,
        generator,
        drawn,
    }
}

fn wait(app: &mut AppState, done: impl Fn(&AppState) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    let mut at = Instant::now();
    while !done(app) {
        assert!(Instant::now() < end, "{}", app.status);
        std::thread::sleep(Duration::from_millis(5));
        // each tick is late enough to look at the inbox
        at += EVERY;
        app.tick(at);
    }
}

/// The generator sends back a LUT for `token`.
fn send_back(s: &mut Setup, token: &str, cube: &[u8]) {
    let m = Message::new(Kind::Lut, token.into());
    s.generator.send(Program::Editor, &m, cube).unwrap();
}

fn lut_of(app: &AppState, i: usize) -> Option<String> {
    let c = app.project.timeline.clips[i].id;
    app.project
        .timeline
        .lut_of(FrameTarget::Clip(c))
        .map(str::to_string)
}

// covers: REQ-403
// covers: REQ-404
#[test]
fn the_frame_goes_without_the_clips_lut_and_the_lut_comes_back_to_that_clip() {
    let mut s = setup();
    let before = s.app.project.doc();
    let old = lut_of(&s.app, 1);
    s.app
        .dispatch(Command::SendFrameToGenerator, now())
        .unwrap();
    wait(&mut s.app, |a| !a.handoff.busy());
    assert_eq!(s.app.status, SENT);
    assert!(s.app.project.doc() == before, "the project is unchanged");
    // the picture was drawn with the other effect and without the clip's LUT
    let args = s.drawn.lock().unwrap().last().unwrap().join(" ");
    assert!(args.contains("blend=") && !args.contains("lut3d"), "{args}");

    let got = s.generator.receive();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0.kind, Kind::Picture);
    let picture = image::open(&got[0].1).unwrap().into_rgb8();
    assert_eq!(picture.get_pixel(0, 0).0, [120, 120, 120]);

    let token = got[0].0.token.clone();
    let cube = crate::lut::tests::identity(3);
    let steps = s.app.history.undo_len();
    send_back(&mut s, &token, cube.as_bytes());
    wait(&mut s.app, |a| a.history.undo_len() > steps);
    assert_eq!(s.app.history.undo_len(), steps + 1);
    let new = lut_of(&s.app, 1).unwrap();
    assert!(new.contains("generator-"), "{new}");
    assert_eq!(std::fs::read_to_string(&new).unwrap(), cube);
    assert_eq!(lut_of(&s.app, 0), None);
    assert!(s.app.settings.favourite_luts.is_empty());
    s.app.dispatch(Command::Undo, now()).unwrap();
    assert_eq!(lut_of(&s.app, 1), old);

    // the clip removed meanwhile: a message and no change
    let c = s.app.project.timeline.clips[1].id;
    s.app.selected_clip = Some(c);
    s.app.dispatch(Command::Delete, now()).unwrap();
    let after = s.app.project.doc();
    send_back(&mut s, &token, cube.as_bytes());
    wait(&mut s.app, |a| a.status == CLIP_GONE);
    assert!(s.app.project.doc() == after);
}

// covers: REQ-404
// covers: REQ-405
#[test]
fn a_lut_of_no_clip_is_kept_in_the_favourites_and_a_bad_one_is_refused() {
    let mut s = setup();
    let before = s.app.project.doc();
    let token = message::new_token();
    send_back(&mut s, &token, b"not a LUT");
    wait(&mut s.app, |a| a.status.contains("cannot be used"));
    assert!(s.app.settings.favourite_luts.is_empty());
    send_back(&mut s, &token, crate::lut::tests::identity(2).as_bytes());
    wait(&mut s.app, |a| a.status == KEPT);
    assert_eq!(s.app.settings.favourite_luts.len(), 1);
    assert!(s.app.project.doc() == before, "no clip changed");
    // the payload is not left behind
    let inbox = inbox::dir(&s.dir.path().join("handoff"), Program::Editor);
    assert_eq!(std::fs::read_dir(inbox).unwrap().count(), 0);
}

// covers: REQ-403
// covers: REQ-405
#[test]
fn without_a_generator_a_message_names_it_and_nothing_happens() {
    let mut s = setup();
    drop(s.generator);
    let before = s.app.project.doc();
    let e = s
        .app
        .dispatch(Command::SendFrameToGenerator, now())
        .unwrap_err();
    assert!(e.contains("LUT generator"), "{e}");
    assert!(!s.app.handoff.busy() && s.app.project.doc() == before);
    assert!(!inbox::dir(&s.dir.path().join("handoff"), Program::Generator).exists());
    // and without the protocol at all
    s.app.handoff.link = None;
    assert!(
        s.app
            .dispatch(Command::SendFrameToGenerator, now())
            .is_err()
    );
}
