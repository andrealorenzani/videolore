// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use super::*;
use crate::ffmpeg::fake::{FakeRunner, fail};
use crate::jobs::{Priority, Scheduler};

#[test]
fn whisper_error_codes_are_explained() {
    assert_eq!(
        whisper_full_error(-6),
        "the audio encoder failed or was interrupted (whisper.cpp code -6)"
    );
    for code in [-1, -2, -3, -4, -5, -7, -8, -9, 42] {
        let text = whisper_full_error(code);
        assert!(
            text.ends_with(&format!("(whisper.cpp code {code})")),
            "{text}"
        );
    }
    assert!(whisper_full_error(42).starts_with("unexpected"));
    assert_ne!(whisper_full_error(-3), whisper_full_error(-8));
}

/// What the fake transcriber was given: samples, offset, language.
pub type Seen = Arc<std::sync::Mutex<Vec<(usize, Micros, Option<String>)>>>;

/// Detects `it`, returns one word per second of audio, records the language it got.
#[derive(Default)]
pub struct FakeTranscriber {
    pub seen: Seen,
    pub cancel_after: Option<usize>,
}

impl Transcriber for FakeTranscriber {
    fn transcribe(
        &mut self,
        pcm: &[f32],
        offset: Micros,
        language: Option<&str>,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Transcript, SttError> {
        let mut seen = self.seen.lock().unwrap();
        seen.push((pcm.len(), offset, language.map(str::to_string)));
        if self.cancel_after == Some(seen.len()) {
            cancel.store(true, Ordering::SeqCst);
        }
        let secs = pcm.len() as i64 / i64::from(SAMPLE_RATE);
        let words = (0..secs)
            .map(|i| Word {
                start: offset + Micros(i * 1_000_000),
                end: offset + Micros(i * 1_000_000 + 300_000),
                text: format!("w{i}"),
            })
            .collect();
        Ok(Transcript {
            language: Some(language.unwrap_or("it").to_string()),
            words,
        })
    }
}

/// ffmpeg that "extracts" `secs` seconds of audio into its output file.
pub fn extractor(secs: usize) -> FakeRunner {
    FakeRunner::default().on(move |_, a| {
        let out = a.last()?.strip_prefix("file:")?.to_string();
        std::fs::write(out, vec![0u8; secs * SAMPLE_RATE as usize * 4]).ok()?;
        crate::ffmpeg::fake::ok("")
    })
}

pub fn range(i: u64, range: Option<(Micros, Micros)>, mode: Mode) -> RangeJob {
    RangeJob {
        media: MediaId(i),
        path: PathBuf::from(format!("/m/{i}.mp4")),
        range,
        mode,
        track_language: None,
        audio: 0,
    }
}

pub fn job(sources: usize) -> SttJob {
    SttJob {
        ranges: (1..=sources as u64)
            .map(|i| range(i, None, Mode::Recognise))
            .collect(),
        language: None,
        ffmpeg: "ffmpeg".into(),
        model: "/models/m.bin".into(),
        threads: 2,
        work_root: std::env::temp_dir().join("videolore-test-work"),
        model_check: None,
    }
}

// covers: REQ-014, REQ-015
#[test]
fn chunks_progress_and_detected_language() {
    let runner = extractor(250);
    let mut t = FakeTranscriber::default();
    let seen = Arc::clone(&t.seen);
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let r = run(&job(1), &runner, Some(&mut t), None, &cancel, &tx).unwrap();
    let (lang, lines) = (r.language.clone(), r.lines());
    assert_eq!(lang.as_deref(), Some("it"));
    // 250 s in pieces of 120 s that hear 2 s more at each end; the detected language is
    // used after the first piece
    let seen = seen.lock().unwrap().clone();
    assert_eq!(
        seen,
        vec![
            (1_952_000, Micros::ZERO, None),
            (1_984_000, Micros(118_000_000), Some("it".into())),
            (192_000, Micros(238_000_000), Some("it".into())),
        ]
    );
    let progress: Vec<SttEvent> = rx.try_iter().collect();
    assert_eq!(progress.len(), 3);
    assert_eq!(progress.last(), Some(&SttEvent::Progress(1.0)));
    // words 1 s apart with 0.7 s pauses (> 0.6 s): one word per line, in source time
    assert_eq!(lines.len(), 250);
    assert_eq!(lines[121].start, Micros(121_000_000));
    assert!(lines.iter().all(|l| l.media == MediaId(1)));
    // the extraction reads only the video's own sound: one input, the source file
    let calls = runner.calls.lock().unwrap();
    let a = &calls[0];
    assert_eq!(a.iter().filter(|x| *x == "-i").count(), 1);
    assert!(a.contains(&"file:/m/1.mp4".to_string()));
    assert!(a.windows(2).any(|w| w == ["-map", "0:a:0"]));
    assert!(a.windows(2).any(|w| w == ["-ar", "16000"]));
}

/// A transcriber that knows the words of a 5-minute speech and hears what lies in the
/// audio it is given: a word wholly inside is heard whole, one cut by an end of the
/// audio is heard as a fragment (as a real model does).
struct Speech {
    words: Vec<(f64, f64, String)>,
}

impl Transcriber for Speech {
    fn transcribe(
        &mut self,
        pcm: &[f32],
        offset: Micros,
        _: Option<&str>,
        _: &Arc<AtomicBool>,
    ) -> Result<Transcript, SttError> {
        let from = offset.as_secs_f64();
        let to = from + pcm.len() as f64 / f64::from(SAMPLE_RATE);
        let words = self
            .words
            .iter()
            .filter(|(s, e, _)| *e > from && *s < to)
            .map(|(s, e, t)| {
                let whole = *s >= from && *e <= to;
                Word {
                    start: Micros::from_secs_f64(s.max(from)),
                    end: Micros::from_secs_f64(e.min(to)),
                    text: if whole { t.clone() } else { format!("{t}~") },
                }
            })
            .collect();
        Ok(Transcript {
            language: Some("en".into()),
            words,
        })
    }
}

// covers: REQ-178
#[test]
fn words_at_the_boundary_of_a_piece_are_neither_lost_nor_doubled() {
    // a word every 0.7 s for 5 minutes, and words that lie across each boundary
    let mut words: Vec<(f64, f64, String)> = (0..427)
        .map(|k| {
            (
                0.7 * f64::from(k),
                0.7 * f64::from(k) + 0.4,
                format!("w{k}"),
            )
        })
        .filter(|(s, e, _)| {
            !(119.0..121.0).contains(s) && !(239.0..241.0).contains(s) && *e < 299.0
        })
        .collect();
    for (i, b) in [120.0f64, 240.0].into_iter().enumerate() {
        words.push((b - 0.3, b + 0.3, format!("across{i}")));
        words.push((b + 0.5, b + 0.9, format!("after{i}")));
        words.push((b - 1.0, b - 0.6, format!("before{i}")));
    }
    words.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut t = Speech {
        words: words.clone(),
    };
    let (tx, _rx) = channel();
    let r = run(
        &job(1),
        &extractor(300),
        Some(&mut t),
        None,
        &Arc::new(AtomicBool::new(false)),
        &tx,
    )
    .unwrap();
    let heard: Vec<(f64, String)> = r
        .lines()
        .into_iter()
        .flat_map(|l| l.words)
        .map(|w| (w.start.as_secs_f64(), w.text))
        .collect();
    // every word of the speech, once, whole
    assert_eq!(heard.len(), words.len(), "no word lost or doubled");
    for ((s, _, text), (hs, ht)) in words.iter().zip(&heard) {
        assert_eq!(text, ht);
        assert!((s - hs).abs() < 0.001, "{text}: {s} {hs}");
    }
    assert!(heard.iter().all(|(_, t)| !t.contains('~')), "no fragment");
    // the pieces overlap by 2 s at each end, as planned (+3.3% audio)
    assert_eq!(OVERLAP, Micros(2_000_000));
}

/// A transcriber that hears the words of the speech fixture (`tests/fixtures/align`).
struct Fixture;

impl Transcriber for Fixture {
    fn transcribe(
        &mut self,
        _: &[f32],
        offset: Micros,
        _: Option<&str>,
        _: &Arc<AtomicBool>,
    ) -> Result<Transcript, SttError> {
        let words: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/align/reference.json"))
                .unwrap();
        let words = words
            .as_array()
            .unwrap()
            .iter()
            .map(|w| {
                let start = w["start"].as_f64().unwrap();
                Word {
                    start: offset + Micros::from_secs_f64(start),
                    end: offset + Micros::from_secs_f64(start + 0.4),
                    text: w["word"].as_str().unwrap().to_string(),
                }
            })
            .collect();
        Ok(Transcript {
            language: Some("en".into()),
            words,
        })
    }
}

/// The runner of a 23 s sound and a subtitle track with the text `srt`.
fn runner_with(srt: &'static str) -> FakeRunner {
    FakeRunner::default().on(move |_, a| {
        let out = a.last()?.strip_prefix("file:")?.to_string();
        if a.iter().any(|x| x == "srt") {
            std::fs::write(out, srt).ok()?;
        } else {
            std::fs::write(out, vec![0u8; 23 * SAMPLE_RATE as usize * 4]).ok()?;
        }
        crate::ffmpeg::fake::ok("")
    })
}

// covers: REQ-179
#[test]
fn a_track_that_does_not_follow_the_speech_says_so_with_the_count_and_one_that_does_does_not() {
    let mut j = job(1);
    j.ranges[0].mode = Mode::Align { track: 0 };
    let run_with = |srt: &'static str| {
        let (tx, _rx) = channel();
        run(
            &j,
            &runner_with(srt),
            Some(&mut Fixture),
            None,
            &Arc::new(AtomicBool::new(false)),
            &tx,
        )
        .unwrap()
    };
    // the committed track follows the speech: every line is matched, no extra message
    let follows = run_with(include_str!("../../tests/fixtures/align/track.srt"));
    assert_eq!(follows.unmatched, (0, 4));
    // a paraphrase: every line falls back, and the message says so with the count
    let para = run_with(include_str!("../../tests/fixtures/align/paraphrase.srt"));
    assert_eq!(para.unmatched, (4, 4));
    let m = unmatched_message(para.unmatched.0, para.unmatched.1);
    assert!(m.starts_with("4 of 4 lines could not be matched"), "{m}");
    assert!(m.contains("does not follow the speech closely"), "{m}");
    assert!(m.contains("word timing is approximate"), "{m}");
    assert!(m.contains("the text is kept"), "{m}");
    // exactly half of the lines is enough, less is not
    assert!(unmatched_message(2, 4).contains("does not follow the speech closely"));
    assert!(!unmatched_message(1, 4).contains("does not follow"));
    assert!(!unmatched_message(1, 3).contains("does not follow"));
}

// covers: REQ-015
#[test]
fn chosen_language_is_passed_to_the_model() {
    let runner = extractor(5);
    let mut t = FakeTranscriber::default();
    let seen = Arc::clone(&t.seen);
    let mut j = job(2);
    j.language = Some("en".into());
    let (tx, _rx) = channel();
    let r = run(
        &j,
        &runner,
        Some(&mut t),
        None,
        &Arc::new(AtomicBool::new(false)),
        &tx,
    )
    .unwrap();
    let (lang, lines) = (r.language.clone(), r.lines());
    assert_eq!(lang.as_deref(), Some("en"));
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .all(|s| s.2.as_deref() == Some("en"))
    );
    assert_eq!(lines.iter().filter(|l| l.media == MediaId(2)).count(), 5);
}

// covers: REQ-014
#[test]
fn cancel_and_errors() {
    let (tx, _rx) = channel();
    let mut t = FakeTranscriber {
        cancel_after: Some(1),
        ..Default::default()
    };
    let cancel = Arc::new(AtomicBool::new(false));
    assert_eq!(
        run(&job(2), &extractor(1), Some(&mut t), None, &cancel, &tx),
        Err(SttError::Cancelled)
    );
    let broken = FakeRunner::default().on(|_, _| fail("no audio"));
    assert_eq!(
        run(
            &job(1),
            &broken,
            Some(&mut t),
            None,
            &Arc::new(AtomicBool::new(false)),
            &tx
        ),
        Err(SttError::Extraction("1.mp4".into()))
    );
    // through the thread: cancel while waiting for a slot
    let sched = Scheduler::new(1);
    let hold = sched.acquire(Priority::Preview, 1, None, None).unwrap();
    let factory: TranscriberFactory =
        Arc::new(|_, _| Ok(Box::new(FakeTranscriber::default()) as Box<dyn Transcriber>));
    let h = start(
        job(1),
        sched.runner(Priority::Background, Arc::new(extractor(1))),
        Arc::clone(&factory),
    );
    std::thread::sleep(std::time::Duration::from_millis(30));
    h.cancel();
    assert_eq!(h.join().last(), Some(&SttEvent::Cancelled));
    drop(hold);
    let h = start(
        job(1),
        sched.runner(Priority::Background, Arc::new(extractor(3))),
        factory,
    );
    let ev = h.join();
    assert!(matches!(ev.last(), Some(SttEvent::Done(r)) if r.lines().len() == 3));
    let none: TranscriberFactory = Arc::new(|_, _| Err(SttError::NotAvailable));
    let h = start(
        job(1),
        sched.runner(Priority::Background, Arc::new(extractor(1))),
        none,
    );
    assert!(matches!(h.join().last(), Some(SttEvent::Failed(m)) if m.contains("not available")));
}

/// The SRT a fake ffmpeg "extracts" from subtitle tracks.
pub const TRACK_SRT: &str = "1\n00:00:01,000 --> 00:00:02,000\n<i>w1</i>\n\n\
        2\n00:00:03,000 --> 00:00:04,000\n{\\an8}w3\n\n\
        3\n00:00:06,000 --> 00:00:08,000\nsomething else entirely\n\n\
        4\n00:00:11,000 --> 00:00:12,000\nw11\n";

/// ffmpeg that writes `secs` seconds of audio, or [`TRACK_SRT`] for a subtitle track.
pub fn extractor_with_track(secs: usize) -> FakeRunner {
    FakeRunner::default().on(move |_, a| {
        let out = a.last()?.strip_prefix("file:")?.to_string();
        if a.iter().any(|x| x == "srt") {
            std::fs::write(out, TRACK_SRT).ok()?;
        } else {
            std::fs::write(out, vec![0u8; secs * SAMPLE_RATE as usize * 4]).ok()?;
        }
        crate::ffmpeg::fake::ok("")
    })
}

fn run_job(
    j: &SttJob,
    runner: &FakeRunner,
    t: Option<&mut FakeTranscriber>,
) -> Result<SttResult, SttError> {
    let (tx, _rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    run(
        j,
        runner,
        t.map(|t| t as &mut dyn Transcriber),
        None,
        &cancel,
        &tx,
    )
}

// covers: REQ-085
#[test]
fn only_the_range_of_the_clip_is_recognised() {
    let runner = extractor(4);
    let mut t = FakeTranscriber::default();
    let seen = Arc::clone(&t.seen);
    let mut j = job(1);
    j.ranges[0].range = Some((Micros(5_000_000), Micros(9_000_000)));
    let r = run_job(&j, &runner, Some(&mut t)).unwrap();
    // the audio of [5 s, 9 s) only: -ss/-t before the input
    let calls = runner.calls.lock().unwrap();
    let a = &calls[0];
    let ss = a.iter().position(|x| x == "-ss").unwrap();
    assert_eq!(a[ss + 1], "5.000000");
    assert_eq!(
        a[ss + 2..ss + 4],
        ["-t".to_string(), "4.000000".to_string()]
    );
    assert!(ss < a.iter().position(|x| x == "-i").unwrap());
    // the words are in source time: offset by the start of the range
    assert_eq!(seen.lock().unwrap()[0].1, Micros(5_000_000));
    assert_eq!(
        r.ranges[0].range,
        Some((Micros(5_000_000), Micros(9_000_000)))
    );
    assert!(r.lines().iter().all(|l| l.start >= Micros(5_000_000)));
    assert_eq!(r.lines().len(), 4);
    assert!(!j.is_matching() && j.needs_model());
    // without a range the whole file is read
    assert!(
        !extraction_args(Path::new("/a.mp4"), Path::new("/o"), None, 0).contains(&"-ss".into())
    );
}

// covers: REQ-177
#[test]
fn the_levels_of_the_speech_are_measured_once_in_time_order_when_asked() {
    // 130 s of silence: two pieces of 120 s that hear 2 s more on each side; every 10 ms of
    // the audio is counted once, from the start of the range
    let runner = extractor(130);
    let mut t = FakeTranscriber::default();
    let work = tempfile::tempdir().unwrap();
    let j = job(1);
    let cancel = Arc::new(AtomicBool::new(false));
    let mut language = None;
    let (words, db) = recognise_with_level(
        &j,
        &runner,
        &mut t,
        work.path(),
        &j.ranges[0],
        &mut language,
        &cancel,
        &mut |_| {},
        true,
    )
    .unwrap();
    assert_eq!(words.len(), 130);
    assert_eq!(db.len(), 13_000);
    assert!(db.iter().all(|d| *d <= -100.0), "silence");
    // not asked for: no level
    let (_, none) = recognise_with_level(
        &j,
        &runner,
        &mut FakeTranscriber::default(),
        work.path(),
        &j.ranges[0],
        &mut language,
        &cancel,
        &mut |_| {},
        false,
    )
    .unwrap();
    assert!(none.is_empty());
    // no setting is chosen yet: the speech regions are not used (the recognised times are)
    assert!(crate::speech_regions::FROZEN.is_none());
    assert!(speech_of(&db, Micros::ZERO).is_none());
}

// covers: REQ-087, REQ-095, REQ-015
#[test]
fn subtitle_tracks_are_aligned_or_spread() {
    // Align: track text kept, tags removed, words timed from the speech
    let runner = extractor_with_track(14);
    let mut t = FakeTranscriber::default();
    let seen = Arc::clone(&t.seen);
    let mut j = job(1);
    j.ranges[0].mode = Mode::Align { track: 2 };
    j.ranges[0].track_language = Some("ita".into());
    j.ranges[0].range = Some((Micros(0), Micros(10_000_000)));
    let r = run_job(&j, &runner, Some(&mut t)).unwrap();
    let calls = runner.calls.lock().unwrap().clone();
    assert!(calls[0].windows(2).any(|w| w == ["-map", "0:s:2"]));
    assert!(calls[0].windows(2).any(|w| w == ["-c:s", "srt"]));
    // the track's language goes to the recogniser and to the project
    assert_eq!(seen.lock().unwrap()[0].2.as_deref(), Some("it"));
    assert_eq!(r.language.as_deref(), Some("it"));
    let lines = r.lines();
    let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(
        texts,
        ["w1", "w3", "something else entirely"],
        "cue in range only"
    );
    assert_eq!(lines[0].words[0].start, Micros(1_000_000));
    assert_eq!(lines[1].words[0].start, Micros(3_000_000));
    assert!(lines[2].words.is_empty(), "not matched: spread evenly");
    assert_eq!(r.unmatched, (1, 3));
    assert!(r.fallback.is_none());
    assert!(j.is_matching());
    // Spread: no recognition at all
    let runner = extractor_with_track(14);
    let mut j = job(1);
    j.ranges[0].mode = Mode::Spread { track: 0 };
    assert!(!j.needs_model());
    let r = run_job(&j, &runner, None).unwrap();
    assert_eq!(r.lines().len(), 4);
    assert!(r.lines().iter().all(|l| l.words.is_empty()));
    assert_eq!(r.unmatched, (0, 0), "nothing to report: the user chose it");
    assert_eq!(runner.calls.lock().unwrap().len(), 1, "no audio extracted");
    // a track that cannot be read stops everything (nothing changes)
    let broken = FakeRunner::default().on(|_, _| fail("no such stream"));
    assert_eq!(
        run_job(&j, &broken, None),
        Err(SttError::Track("1.mp4".into()))
    );
}

// covers: REQ-095, REQ-054
#[test]
fn matching_falls_back_to_the_track_timing_when_recognition_fails() {
    struct Failing;
    impl Transcriber for Failing {
        fn transcribe(
            &mut self,
            _: &[f32],
            _: Micros,
            _: Option<&str>,
            _: &Arc<AtomicBool>,
        ) -> Result<Transcript, SttError> {
            Err(SttError::Transcription("boom".into()))
        }
    }
    let (tx, _rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let mut j = job(1);
    j.ranges[0].mode = Mode::Align { track: 0 };
    let r = run(
        &j,
        &extractor_with_track(14),
        Some(&mut Failing),
        None,
        &cancel,
        &tx,
    )
    .unwrap();
    assert_eq!(r.lines().len(), 4);
    assert!(r.lines().iter().all(|l| l.words.is_empty()));
    assert_eq!(r.unmatched, (4, 4));
    assert!(r.fallback.as_deref().unwrap().contains("boom"));
    // the engine could not be loaded: same, recognition-only parts fail
    let why = SttError::Model("broken".into());
    let r = run(
        &j,
        &extractor_with_track(14),
        None,
        Some(&why),
        &cancel,
        &tx,
    )
    .unwrap();
    assert!(r.fallback.unwrap().contains("broken"));
    let both = SttJob {
        ranges: vec![j.ranges[0].clone(), range(2, None, Mode::Recognise)],
        ..job(0)
    };
    assert_eq!(
        run(
            &both,
            &extractor_with_track(14),
            None,
            Some(&why),
            &cancel,
            &tx
        ),
        Err(why)
    );
    assert!(unmatched_message(2, 5).starts_with("2 of 5 lines could not be matched"));
}

// covers: REQ-095
#[test]
fn cancelling_while_matching_gives_nothing() {
    let mut t = FakeTranscriber {
        cancel_after: Some(1),
        ..Default::default()
    };
    let mut j = job(2);
    j.ranges[0].mode = Mode::Align { track: 0 };
    j.ranges[1].mode = Mode::Align { track: 0 };
    let (tx, _rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    assert_eq!(
        run(
            &j,
            &extractor_with_track(130),
            Some(&mut t),
            None,
            &cancel,
            &tx
        ),
        Err(SttError::Cancelled)
    );
    // through the thread: only Spread parts never load the model
    let loads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let l2 = Arc::clone(&loads);
    let factory: TranscriberFactory = Arc::new(move |_, _| {
        l2.fetch_add(1, Ordering::SeqCst);
        Err(SttError::NotAvailable)
    });
    let sched = crate::jobs::Scheduler::new(2);
    let mut spread = job(1);
    spread.ranges[0].mode = Mode::Spread { track: 0 };
    let h = start(
        spread,
        sched.runner(
            crate::jobs::Priority::Background,
            Arc::new(extractor_with_track(1)),
        ),
        factory,
    );
    assert!(matches!(h.join().last(), Some(SttEvent::Done(r)) if r.lines().len() == 4));
    assert_eq!(loads.load(Ordering::SeqCst), 0);
}

#[test]
fn track_args_select_the_stream_and_file() {
    let ta = track_args(Path::new("/v.mkv"), 3, Path::new("/w/t.srt"));
    assert_eq!(ta.last().unwrap(), "file:/w/t.srt");
    assert!(ta.iter().any(|x| x == "0:s:3"));
}

#[test]
fn words_are_grouped_into_lines() {
    let w = |a: i64, b: i64, t: &str| Word {
        start: Micros(a * 1000),
        end: Micros(b * 1000),
        text: t.into(),
    };
    let words = vec![
        w(0, 200, " Hello"),
        w(300, 500, "world,"),
        w(1500, 1700, "next"),
        w(1700, 1700, "  "),
        w(1800, 1800, "line"),
    ];
    let lines = words_to_lines(MediaId(4), &words);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].text, "Hello world,");
    assert_eq!((lines[0].start, lines[0].end), (Micros(0), Micros(500_000)));
    assert_eq!(lines[1].text, "next line");
    assert_eq!(lines[1].words[1].end, Micros(1_810_000));
    let many: Vec<Word> = (0..10).map(|i| w(i * 100, i * 100 + 50, "w")).collect();
    let lines = words_to_lines(MediaId(1), &many);
    assert_eq!(lines[0].words.len(), MAX_LINE_WORDS);
    let long: Vec<Word> = (0..3)
        .map(|i| w(i * 100, i * 100 + 50, &"x".repeat(25)))
        .collect();
    assert_eq!(words_to_lines(MediaId(1), &long).len(), 3);
}

/// Serves a fixed body (stopping at `max_bytes`, like the real one); records the URLs.
#[derive(Default)]
pub struct FakeFetcher {
    pub body: Vec<u8>,
    pub urls: Arc<Mutex<Vec<String>>>,
    /// Fail with an interrupted connection after this many bytes.
    pub break_after: Option<usize>,
}

impl FakeFetcher {
    pub fn new(body: Vec<u8>) -> FakeFetcher {
        FakeFetcher {
            body,
            ..Default::default()
        }
    }
}

impl ModelFetcher for FakeFetcher {
    fn fetch(
        &self,
        url: &str,
        max_bytes: u64,
        out: &mut dyn Write,
        progress: &mut dyn FnMut(u64),
        cancel: &AtomicBool,
    ) -> Result<(), SttError> {
        self.urls.lock().unwrap().push(url.to_string());
        if cancel.load(Ordering::SeqCst) {
            return Err(SttError::Cancelled);
        }
        let mut total = 0;
        for c in self.body.chunks(4) {
            if self.break_after.is_some_and(|n| total >= n) {
                return Err(SttError::Download("connection reset".into()));
            }
            total += c.len();
            if total as u64 > max_bytes {
                return Err(SttError::Download("body too large".into()));
            }
            out.write_all(c).map_err(io_err)?;
            progress(total as u64);
        }
        Ok(())
    }
}

pub fn sha_hex(body: &[u8]) -> String {
    Sha256::digest(body)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A store whose every level expects `body` + the level index as its file.
pub fn store_for(dir: &Path, body: &[u8]) -> ModelStore {
    let mut s = ModelStore::new(dir.join("models"));
    s.work_root = Some(dir.join("work"));
    for (i, spec) in s.specs.iter_mut().enumerate() {
        let b = level_body(body, i);
        spec.size = b.len() as u64;
        spec.sha256 = sha_hex(&b);
    }
    s
}

/// The content `store_for` expects for level `i`.
pub fn level_body(body: &[u8], i: usize) -> Vec<u8> {
    let mut b = body.to_vec();
    b.push(i as u8);
    b
}

// covers: REQ-014, REQ-058
#[test]
fn model_is_checked_by_size_and_checksum() {
    use SubtitleQuality::*;
    let dir = tempfile::tempdir().unwrap();
    let body = b"fake model bytes".to_vec();
    let store = store_for(dir.path(), &body);
    let fast = level_body(&body, 0);
    assert!(!store.is_installed(Fast));
    // a download with the wrong content is rejected and removed
    let mut wrong = fast.clone();
    wrong[0] ^= 1;
    let e = store
        .install_download(
            Fast,
            &FakeFetcher::new(wrong),
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .unwrap_err();
    assert!(matches!(e, SttError::Download(m) if m.contains("checksum")));
    assert!(!store.path(Fast).exists());
    assert!(!store.dir.join(format!("{MODEL_FILE}.part")).exists());
    let e = store
        .install_download(
            Fast,
            &FakeFetcher::new(vec![1, 2]),
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .unwrap_err();
    assert!(matches!(e, SttError::Download(m) if m.contains("bytes")));
    assert_eq!(
        store.install_download(
            Fast,
            &FakeFetcher::new(fast.clone()),
            &AtomicBool::new(true),
            &mut |_| {}
        ),
        Err(SttError::Cancelled)
    );
    // an interrupted download leaves nothing behind
    let broken = FakeFetcher {
        body: fast.clone(),
        break_after: Some(8),
        ..Default::default()
    };
    assert!(matches!(
        store.install_download(Fast, &broken, &AtomicBool::new(false), &mut |_| {}),
        Err(SttError::Download(m)) if m.contains("reset")
    ));
    assert!(!store.dir.join(format!("{MODEL_FILE}.part")).exists());
    // more than the expected size is cut off
    let mut big = fast.clone();
    big.extend([0u8; 16]);
    assert!(
        store
            .install_download(
                Fast,
                &FakeFetcher::new(big),
                &AtomicBool::new(false),
                &mut |_| {}
            )
            .is_err()
    );
    // the right one is installed, from the level's built-in address
    let mut seen = Vec::new();
    let fetcher = FakeFetcher::new(fast.clone());
    let p = store
        .install_download(Fast, &fetcher, &AtomicBool::new(false), &mut |f| {
            seen.push(f)
        })
        .unwrap();
    assert_eq!(std::fs::read(&p).unwrap(), fast);
    assert!(store.is_installed(Fast));
    assert!(!store.is_installed(Balanced));
    assert!(!seen.is_empty());
    assert_eq!(
        *fetcher.urls.lock().unwrap(),
        vec![store.spec(Fast).url.clone()]
    );
    assert!(verify_cached(store.spec(Fast), &p).is_ok());
    assert!(verify_cached(store.spec(Fast), &p).is_ok(), "cached");
    assert!(verify_cached(store.spec(Balanced), &p).is_err());
    // only partial files under the work folder: nothing left after the job
    let work = dir.path().join("work");
    assert_eq!(std::fs::read_dir(&work).unwrap().count(), 0);
    // a local file must be the same file as the level's
    let other = tempfile::tempdir().unwrap();
    let store2 = store_for(other.path(), &body);
    let bad = other.path().join("bad.bin");
    std::fs::write(&bad, b"something else entirely").unwrap();
    assert!(matches!(
        store2.install_local(Fast, &bad),
        Err(SttError::Model(_))
    ));
    let good = other.path().join("good.bin");
    std::fs::write(&good, level_body(&body, 1)).unwrap();
    assert!(store2.install_local(Fast, &good).is_err());
    assert_eq!(
        store2.install_local(Balanced, &good).unwrap(),
        store2.path(Balanced)
    );
    assert!(store2.is_installed(Balanced));
    assert!(matches!(
        store2.verify(Fast, &other.path().join("nope")),
        Err(SttError::Io(_))
    ));
    // through the installer thread
    let third = tempfile::tempdir().unwrap();
    let rx = install_model(
        store_for(third.path(), &body),
        MostAccurate,
        ModelSource::Download,
        Some(Arc::new(FakeFetcher::new(level_body(&body, 2)))),
        Arc::new(AtomicBool::new(false)),
    );
    let events: Vec<ModelEvent> = rx.iter().collect();
    assert!(matches!(
        events.last(),
        Some(ModelEvent::Installed(MostAccurate, _))
    ));
    let rx = install_model(
        store_for(third.path(), &body),
        Fast,
        ModelSource::LocalFile(bad),
        None,
        Arc::new(AtomicBool::new(false)),
    );
    assert!(matches!(rx.iter().last(), Some(ModelEvent::Failed(_))));
    let rx = install_model(
        store_for(third.path(), &body),
        Fast,
        ModelSource::Download,
        None,
        Arc::new(AtomicBool::new(false)),
    );
    assert!(matches!(rx.iter().last(), Some(ModelEvent::Failed(m)) if m.contains("not available")));
    assert!(ModelStore::default_dir().is_some() || cfg!(not(unix)));
    assert_eq!(available(), cfg!(feature = "stt"));
    assert_eq!(default_fetcher().is_some(), cfg!(feature = "stt"));
}

// covers: REQ-058, REQ-052
#[test]
fn built_in_files_are_pinned_https_downloads() {
    let models = builtin_models();
    for (spec, level) in models.iter().zip(SubtitleQuality::ALL) {
        assert_eq!(spec.level, level);
        assert!(
            spec.url.starts_with("https://huggingface.co/"),
            "{}",
            spec.url
        );
        assert!(spec.url.ends_with(&spec.file));
        assert_eq!(spec.sha256.len(), 64);
        assert!(spec.sha256.chars().all(|c| c.is_ascii_hexdigit()));
    }
    // bigger levels are bigger files; Fast is the file of 0.2.x
    assert!(models[0].size < models[1].size && models[1].size < models[2].size);
    assert_eq!(models[0].file, MODEL_FILE);
    assert_eq!(models[0].size, 32_152_673);
    // a table entry that is not HTTPS is refused before any connection
    let dir = tempfile::tempdir().unwrap();
    let mut store = store_for(dir.path(), b"x");
    store.specs[0].url = "http://example.invalid/ggml-tiny-q5_1.bin".into();
    let fetcher = FakeFetcher::new(b"x".to_vec());
    let e = store
        .install_download(
            SubtitleQuality::Fast,
            &fetcher,
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .unwrap_err();
    assert!(matches!(e, SttError::Download(m) if m.contains("HTTPS")));
    assert!(fetcher.urls.lock().unwrap().is_empty());
}

// covers: REQ-053
#[test]
fn downloaded_files_are_measured_and_removed() {
    use SubtitleQuality::*;
    let dir = tempfile::tempdir().unwrap();
    let body = b"0123456789".to_vec();
    let store = store_for(dir.path(), &body);
    assert_eq!(store.downloaded_bytes(), 0);
    assert_eq!(store.remove_downloaded(), 0);
    for (i, l) in [(0, Fast), (2, MostAccurate)] {
        let f = FakeFetcher::new(level_body(&body, i));
        store
            .install_download(l, &f, &AtomicBool::new(false), &mut |_| {})
            .unwrap();
    }
    std::fs::write(store.dir.join("ggml-small-q5_1.bin.part"), b"half").unwrap();
    std::fs::write(store.dir.join("notes.txt"), b"mine").unwrap();
    let on_disk: u64 = [Fast, MostAccurate]
        .iter()
        .map(|l| std::fs::metadata(store.path(*l)).unwrap().len())
        .sum();
    assert_eq!(store.downloaded_bytes(), on_disk);
    assert_eq!(store.remove_downloaded(), on_disk + 4);
    assert_eq!(store.downloaded_bytes(), 0);
    assert!(!store.is_installed(Fast));
    assert!(store.dir.join("notes.txt").exists(), "other files are kept");
}

#[test]
fn a_full_disk_is_explained() {
    let e = download_io(io::Error::from(io::ErrorKind::StorageFull));
    assert_eq!(e, SttError::Download(DISK_FULL.into()));
    assert!(matches!(
        download_io(io::Error::other("x")),
        SttError::Io(_)
    ));
}

#[test]
fn default_factory_rejects_a_bad_model() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("bad.bin");
    std::fs::write(&bad, b"not a model").unwrap();
    assert!(default_factory()(&bad, 1).is_err());
}
