// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use super::*;
use crate::ffmpeg::CmdOutput;
use crate::ffmpeg::fake::FakeRunner;
use crate::jobs::{Priority, Scheduler};
use crate::time::Fps;
use crate::timeline::tests::media;

const W: u32 = 64;
const H: u32 = 36;

fn project() -> Project {
    let mut p = Project::default();
    let id = p.new_media_id();
    let mut m = media(id.0, 2, true);
    m.format.width = W;
    m.format.height = H;
    m.format.fps = Fps::new(25, 1);
    p.add_media(m.clone());
    p.timeline.append(&m).unwrap();
    p
}

fn fake(frames: usize) -> FakeRunner {
    FakeRunner::default().on(move |_, a| {
        let joined = a.join(" ");
        let stdout = if joined.contains("rawvideo") {
            (0..frames)
                .flat_map(|i| vec![i as u8; (W * H * 4) as usize])
                .collect()
        } else {
            // 0.1 s of stereo 48 kHz s16le plus an odd trailing byte
            let mut v = vec![1u8; 48_000 / 10 * 4];
            v.push(7);
            v
        };
        Some(CmdOutput {
            success: true,
            stdout,
            stderr: String::new(),
        })
    })
}

fn config_with(runner: FakeRunner) -> (Option<PreviewConfig>, Arc<FakeRunner>) {
    let fake = Arc::new(runner);
    let sched = Scheduler::new(3);
    let cfg = PreviewConfig {
        runner: sched.runner(Priority::Preview, fake.clone()),
        ffmpeg: "ffmpeg".into(),
        version: FfVersion::Release(6, 1, 0),
        encoders: ["libx264", "aac"].iter().map(|s| s.to_string()).collect(),
    };
    (Some(cfg), fake)
}

fn config(frames: usize) -> Option<PreviewConfig> {
    config_with(fake(frames)).0
}

#[derive(Default)]
struct FakeSink {
    ok: bool,
    buf: Arc<Mutex<Option<Arc<AudioBuffer>>>>,
}

impl AudioSink for FakeSink {
    fn format(&self) -> (u32, u16) {
        (48_000, 2)
    }
    fn play(&mut self, buffer: Arc<AudioBuffer>) -> bool {
        *self.buf.lock().unwrap() = Some(buffer);
        self.ok
    }
    fn stop(&mut self) {}
}

fn poll_until(
    p: &mut Preview,
    at: Instant,
    f: impl Fn(&Preview, &Option<Frame>) -> bool,
) -> Option<Frame> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut last = None;
    while Instant::now() < deadline {
        let fr = p.poll(at);
        if fr.is_some() {
            last = fr.clone();
        }
        if f(p, &fr) {
            return last;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timeout");
}

// covers: REQ-013
#[test]
fn plays_from_playhead_and_stops_at_end() {
    let mut p = Preview::new(config(3), Box::new(NullSink));
    let t0 = Instant::now();
    p.play(&project(), Micros(1_000_000), t0).unwrap();
    assert!(p.is_playing());
    assert!(p.busy());
    // At t0 only the first frame (pts == start) is due.
    let first = poll_until(&mut p, t0, |_, f| f.is_some()).unwrap();
    assert_eq!(first.pts, Micros(1_000_000));
    assert_eq!(first.rgba.len(), (W * H * 4) as usize);
    assert_eq!((first.width, first.height), (W, H));
    // A second later everything is due and the stream ends.
    let later = t0 + Duration::from_secs(1);
    let last = poll_until(&mut p, later, |p, _| !p.is_playing()).unwrap();
    assert_eq!(last.pts, Micros(1_080_000));
    assert_eq!(p.state(), PlayState::Paused);
    assert_eq!(p.position(later), Micros(2_000_000));
}

// covers: REQ-013
#[test]
fn paused_seek_shows_a_still_frame_and_pause_keeps_position() {
    let mut p = Preview::new(config(5), Box::new(NullSink));
    let t0 = Instant::now();
    let proj = project();
    p.seek(&proj, Micros(520_000), t0).unwrap();
    // nothing before the quiet period, then the frame
    assert!(p.poll(t0).is_none());
    let later = t0 + STILL_DEBOUNCE;
    let f = poll_until(&mut p, later, |_, f| f.is_some()).unwrap();
    assert_eq!(f.pts, Micros(520_000));
    assert_eq!(p.still_renders(), 1);
    assert_eq!(p.position(t0), Micros(520_000));
    p.seek(&proj, Micros(99_000_000), t0).unwrap(); // clamped to the end: nothing to show
    assert_eq!(p.position(t0), Micros(2_000_000));
    // playing from the end restarts from zero
    p.play(&proj, Micros(2_000_000), t0).unwrap();
    assert_eq!(p.position(t0), Micros::ZERO);
    p.seek(&proj, Micros(300_000), t0).unwrap(); // seek while playing restarts there
    assert!(p.is_playing());
    p.pause(t0 + Duration::from_millis(100));
    assert_eq!(p.position(t0 + Duration::from_secs(9)), Micros(400_000));
    p.invalidate(t0);
    assert!(!p.is_playing());
}

// covers: REQ-034
#[test]
fn still_frames_render_only_when_the_picture_changes() {
    let (cfg, fake) = config_with(fake(1));
    let mut p = Preview::new(cfg, Box::new(NullSink));
    let t0 = Instant::now();
    let mut proj = project();
    let m = proj.media[0].clone();
    proj.timeline.append(&m).unwrap();
    p.request_still(&proj, Micros(200_000), t0).unwrap();
    let due = t0 + STILL_DEBOUNCE;
    poll_until(&mut p, due, |_, f| f.is_some());
    assert_eq!(p.still_renders(), 1);
    // an edit after the playhead does not change the picture: no render
    let id = proj.timeline.clips[1].id;
    proj.timeline
        .trim(
            id,
            Micros(500_000),
            Micros(2_000_000),
            m.duration,
            Micros(1),
        )
        .unwrap();
    p.request_still(&proj, Micros(200_000), due).unwrap();
    assert!(!p.busy());
    for i in 0..5 {
        assert!(p.poll(due + Duration::from_secs(i)).is_none());
    }
    assert_eq!(p.still_renders(), 1);
    // 10 rapid edits that each change the picture: at most one render
    let mut now = due + Duration::from_secs(10);
    for i in 0..10 {
        let id = proj.timeline.clips[0].id;
        proj.timeline
            .trim(
                id,
                Micros(40_000 * (i + 1)),
                Micros(2_000_000),
                m.duration,
                Micros(1),
            )
            .unwrap();
        p.request_still(&proj, Micros(200_000), now).unwrap();
        assert!(p.poll(now).is_none());
        now += Duration::from_millis(10);
    }
    let f = poll_until(&mut p, now + STILL_DEBOUNCE, |_, f| f.is_some()).unwrap();
    assert_eq!(f.pts, Micros(200_000));
    assert_eq!(p.still_renders(), 2);
    // the one render used one input
    let calls = fake.calls.lock().unwrap();
    let last = calls.last().unwrap();
    assert_eq!(last.iter().filter(|a| *a == "-i").count(), 1);
    assert!(last.iter().any(|a| a == "-frames:v"));
    drop(calls);
    // forgetting the frame forces a new render of the same picture
    p.forget_frame();
    p.request_still(&proj, Micros(200_000), now).unwrap();
    assert!(p.busy());
}

// covers: REQ-223
#[test]
fn a_change_of_scale_draws_the_picture_again_but_not_the_blurred_background() {
    use crate::frame::{Fill, Fit, FrameAspect, Scale, Shape};
    use crate::timeline::FrameTarget;
    let (cfg, fake) = config_with(fake(1));
    let mut p = Preview::new(cfg, Box::new(NullSink));
    let mut proj = project();
    proj.timeline
        .set_frame_aspect(Some(FrameAspect {
            shape: Shape::Tall9x16,
            fit: Fit::Height,
            fill: Fill::Blur,
            blur: Default::default(),
        }))
        .unwrap();
    proj.timeline.add_scale(FrameTarget::Whole).unwrap();
    let mut now = Instant::now();
    let still = |p: &mut Preview, proj: &Project, at: i64, now: &mut Instant| {
        p.request_still(proj, Micros(at), *now).unwrap();
        *now += STILL_DEBOUNCE;
        let f = poll_until(p, *now, |_, f| f.is_some()).unwrap();
        *now += Duration::from_millis(1);
        f
    };
    let scale = |proj: &mut Project, permille: u16| {
        proj.timeline
            .set_scale_key(
                FrameTarget::Clip(proj.timeline.clips[0].id),
                Micros::ZERO,
                Scale {
                    permille,
                    dx: 0,
                    dy: 0,
                },
            )
            .unwrap();
    };
    scale(&mut proj, 500);
    still(&mut p, &proj, 200_000, &mut now);
    assert_eq!((p.background_renders(), p.still_renders()), (1, 1));
    // ten changes of Scale at one playhead: the picture ten times, the background not
    for k in 1..=10 {
        scale(&mut proj, 500 + 50 * k as u16);
        still(&mut p, &proj, 200_000, &mut now);
    }
    assert_eq!(p.background_renders(), 1, "the background was drawn once");
    assert_eq!(p.still_renders(), 11, "the picture every time");
    // the run that drew the picture read the kept background and had no blur of its own
    let calls = fake.calls.lock().unwrap().clone();
    let last = calls.last().unwrap().join(" ");
    assert!(
        last.contains("-f rawvideo -pixel_format rgba -video_size"),
        "{last}"
    );
    assert!(last.contains("bg-") && !last.contains("boxblur"), "{last}");
    // the run that made it drew the background alone: no picture, no overlay
    let made = calls
        .iter()
        .find(|c| c.iter().any(|a| a.contains("boxblur")))
        .unwrap()
        .join(" ");
    assert!(!made.contains("overlay"), "{made}");
    // a move of the playhead to another source frame needs another background
    still(&mut p, &proj, 600_000, &mut now);
    assert_eq!(p.background_renders(), 2);
    // and so does another shape of the frame
    proj.timeline
        .set_frame_aspect(Some(FrameAspect {
            shape: Shape::Wide4x3,
            fit: Fit::Height,
            fill: Fill::Blur,
            blur: Default::default(),
        }))
        .unwrap();
    still(&mut p, &proj, 600_000, &mut now);
    assert_eq!(p.background_renders(), 3);
    // one file at a time in the still folder
    let kept: Vec<_> = std::fs::read_dir(p.dir("still"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("bg-"))
        .collect();
    assert_eq!(kept.len(), 1);
    // a plain colour fill keeps nothing: every still is one run
    proj.timeline
        .set_frame_aspect(Some(FrameAspect {
            shape: Shape::Wide4x3,
            fit: Fit::Height,
            fill: Fill::Colour(crate::frame::Rgb(0, 0, 0)),
            blur: Default::default(),
        }))
        .unwrap();
    let before = p.background_renders();
    still(&mut p, &proj, 900_000, &mut now);
    assert_eq!(p.background_renders(), before);
}

/// The key of the picture at `at`, as the preview computes it.
fn key_at(p: &Preview, proj: &Project, at: Micros) -> FrameKey {
    let cfg = p.config.clone().unwrap();
    let eg = render::output_geometry(proj, &cfg.encoders).unwrap();
    render::frame_key(proj, at, p.source(), &eg).unwrap()
}

// covers: REQ-144
#[test]
fn a_still_is_rendered_again_after_a_superseded_request() {
    let mut p = Preview::new(config(1), Box::new(NullSink));
    let t0 = Instant::now();
    let proj = project();
    // K0 is shown
    p.request_still(&proj, Micros::ZERO, t0).unwrap();
    poll_until(&mut p, t0 + STILL_DEBOUNCE, |p, _| p.shown_key.is_some());
    // K1 is posted, then K2 supersedes it, then K0 (shown) is asked again
    let due = t0 + Duration::from_secs(1);
    p.request_still(&proj, Micros(400_000), due).unwrap();
    p.poll(due + STILL_DEBOUNCE);
    p.request_still(&proj, Micros(800_000), due).unwrap();
    p.request_still(&proj, Micros::ZERO, due).unwrap();
    // the old K1 render may finish now and is dropped; asking K1 again must render it
    std::thread::sleep(Duration::from_millis(100));
    p.request_still(&proj, Micros(400_000), due).unwrap();
    let k1 = key_at(&p, &proj, Micros(400_000));
    // (on a loaded machine the K1 render can finish before the supersede and is already
    // shown: then no new frame is due, and K1 is on screen all the same)
    let f = poll_until(&mut p, due + STILL_DEBOUNCE * 2, |p, _| {
        p.shown_key.as_ref() == Some(&k1)
    });
    if let Some(f) = f {
        assert_eq!(f.pts, Micros(400_000));
    }
}

// covers: REQ-144
#[test]
fn a_still_is_rendered_after_playing_and_pausing_on_a_posted_key() {
    let mut p = Preview::new(config(1), Box::new(NullSink));
    let t0 = Instant::now();
    let proj = project();
    // a render for 1 s is posted, then playback starts before its result is taken
    p.request_still(&proj, Micros(1_000_000), t0).unwrap();
    p.poll(t0 + STILL_DEBOUNCE);
    p.play(&proj, Micros(1_000_000), t0).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    p.pause(t0);
    p.request_still(&proj, Micros(1_000_000), t0).unwrap();
    let k = key_at(&p, &proj, Micros(1_000_000));
    let later = t0 + STILL_DEBOUNCE * 2;
    poll_until(&mut p, later, |p, _| p.shown_key.as_ref() == Some(&k));
}

// covers: REQ-035
#[test]
fn video_follows_the_wall_clock_when_audio_stalls() {
    let sink = FakeSink {
        ok: true,
        ..Default::default()
    };
    let shared = Arc::clone(&sink.buf);
    let mut p = Preview::new(config(1), Box::new(sink));
    let t0 = Instant::now();
    p.play(&project(), Micros::ZERO, t0).unwrap();
    let buf = shared.lock().unwrap().clone().unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while buf.len() < 9_600 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(buf.len(), 9_600, "0.1 s of stereo audio decoded");
    // The audio device stalls (nothing is pulled) for 1.2 s: the video clock goes on.
    let t1 = t0 + Duration::from_millis(1_200);
    assert_eq!(p.position(t1), Micros(1_200_000));
    // When polled, the audio is moved to the wall clock: the backlog is dropped.
    let _ = p.poll(t1);
    let wall = 48_000 * 12 / 10;
    let drift = buf.position_frames().abs_diff(wall);
    assert!(drift <= 4_800, "drift {drift} frames > 100 ms");
    assert!(buf.is_empty());
    // The device resumes: it plays from the corrected position.
    let mut out = vec![0i16; 960];
    buf.pull(&mut out, |s| s);
    assert_eq!(buf.device_frames(), 480);
    assert!(buf.position_frames().abs_diff(wall) <= 4_800);
    p.pause(t1);
}

// covers: REQ-035
#[test]
fn audio_correction_drops_or_pads() {
    assert_eq!(audio_correction(48_000, 48_000, 48_000), Correction::None);
    assert_eq!(audio_correction(48_000, 49_000, 48_000), Correction::None);
    assert_eq!(
        audio_correction(0, 48_000, 48_000),
        Correction::Drop(48_000)
    );
    assert_eq!(
        audio_correction(10_000, 4_000, 48_000),
        Correction::Pad(6_000)
    );
    // padding plays silence first, then the samples
    let b = AudioBuffer::new(2);
    b.push(&[5, 5, 6, 6]);
    b.correct(Correction::Pad(1));
    assert_eq!(b.position_frames(), 0);
    let mut out = vec![9i16; 6];
    b.pull(&mut out, |s| s);
    assert_eq!(out, vec![0, 0, 5, 5, 6, 6]);
    assert_eq!(b.position_frames(), 2);
    // a drop larger than the buffer is paid by the next data
    b.push(&[1, 1]);
    b.correct(Correction::Drop(3));
    assert!(b.is_empty());
    assert_eq!(b.position_frames(), 5);
    b.push(&[2, 2, 3, 3, 4, 4]);
    assert_eq!(b.len(), 2);
    let mut out = vec![0i16; 2];
    b.pull(&mut out, |s| s);
    assert_eq!(out, vec![4, 4]);
    b.correct(Correction::None);
    // starved: silence, the stream position does not move
    let mut out = vec![9i16; 4];
    b.pull(&mut out, |s| s);
    assert_eq!(out, vec![0; 4]);
    assert_eq!(b.position_frames(), 6);
    assert_eq!(AudioBuffer::default().channels, 2);
}

// covers: REQ-039
#[test]
fn buffers_are_bounded_whatever_the_source_size() {
    // frames in flight: FRAME_BUFFER frames of at most 360p preview size
    let g = Geometry {
        width: 7680,
        height: 4320,
        fps: Fps::new(30, 1).unwrap(),
    }
    .preview();
    let frame_bytes = (g.width * g.height * 4) as usize;
    assert!(FRAME_BUFFER * frame_bytes < 32 * 1024 * 1024);
    // audio buffer: about one second
    assert_eq!(AudioBuffer::CAP, 96_000);
    assert_eq!(crate::ffmpeg::RUN_STDOUT_LIMIT, 16 * 1024 * 1024);
}

#[test]
fn errors_are_reported() {
    let mut p = Preview::new(None, Box::new(NullSink));
    let t0 = Instant::now();
    assert!(p.play(&project(), Micros::ZERO, t0).is_err());
    assert!(!p.is_playing());
    assert!(p.error.is_some());
    assert!(p.seek(&project(), Micros(10), t0).is_err());
    let mut p = Preview::new(config(1), Box::new(FakeSink::default()));
    assert!(p.play(&Project::default(), Micros::ZERO, t0).is_err());
    assert!(p.seek(&Project::default(), Micros::ZERO, t0).is_ok());
    // a sink that refuses to play: silent, wall clock
    p.play(&project(), Micros::ZERO, t0).unwrap();
    assert_eq!(p.position(t0 + Duration::from_millis(250)), Micros(250_000));
    let n = NullSink;
    assert_eq!(n.format(), (48_000, 2));
    let _ = default_sink().format();
    // a missing source: the still frame cannot be prepared
    let mut proj = project();
    proj.media[0].missing = true;
    let mut p = Preview::new(config(1), Box::new(NullSink));
    assert!(p.request_still(&proj, Micros(10), t0).is_err());
    // ffmpeg that cannot be started: the error reaches the UI and playback stops
    let (cfg, _) = config_with(FakeRunner::default());
    let mut p = Preview::new(cfg, Box::new(NullSink));
    p.play(&project(), Micros::ZERO, t0).unwrap();
    poll_until(&mut p, t0, |p, _| p.error.is_some());
    assert!(!p.is_playing());
}
