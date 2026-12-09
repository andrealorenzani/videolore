// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Real-ffmpeg tests of 3.3.0: Reverse bullet time (REQ-378..382), cross dissolve and fade
//! colour (REQ-383, REQ-385) and the added audio tracks (REQ-386, REQ-387).

use super::*;
use std::sync::{Mutex, MutexGuard};
use videolore::added::AddedTrack;
use videolore::bullet::{Bullet, Rotation};
use videolore::frame::Rgb;

/// The environment of one test at a time: these renders run beside the timing gates of
/// other tests, which a crowd of parallel ffmpeg processes would starve.
fn turn_of() -> Option<(MutexGuard<'static, ()>, Env)> {
    static ONE: Mutex<()> = Mutex::new(());
    let guard = ONE.lock().unwrap_or_else(|e| e.into_inner());
    setup().map(|env| (guard, env))
}

/// An H.264 video of `secs` at 30 fps made from the picture source `video` (a lavfi
/// graph), with a tone of `hz`.
fn made(env: &Env, name: &str, video: &str, hz: u32, secs: u32) -> PathBuf {
    let tone = format!("sine=frequency={hz}:sample_rate=48000:duration={secs}");
    env.fixture(
        name,
        &[
            "-f",
            "lavfi",
            "-i",
            video,
            "-f",
            "lavfi",
            "-i",
            &tone,
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-qp",
            "8",
            "-pix_fmt",
            "yuv420p",
            "-g",
            "15",
            "-c:a",
            "aac",
        ],
    )
}

fn flat(env: &Env, name: &str, colour: &str, hz: u32, secs: u32) -> PathBuf {
    let video = format!("color=c={colour}:s=160x90:r=30:d={secs}");
    made(env, name, &video, hz, secs)
}

fn project_of(env: &Env, files: &[&Path]) -> Project {
    let mut p = Project::default();
    for f in files {
        let m = env.probe(&mut p, f);
        p.timeline.append(&m).unwrap();
    }
    p
}

/// The 854x480 MP4 preset: the camera view of a 360 clip is else made at 1920x1080.
fn exported_small(env: &Env, p: &Project, name: &str) -> PathBuf {
    let out = env.dir.path().join(name);
    let mut job = env.job(p, &out);
    job.format.video = videolore::format::VIDEO_PRESETS
        .iter()
        .position(|v| v.label().contains("854"));
    assert!(job.format.video.is_some());
    let (tx, _rx) = channel();
    export::run(&job, &SystemRunner, &AtomicBool::new(false), &tx).unwrap();
    out
}

fn exported(env: &Env, p: &Project, name: &str) -> PathBuf {
    let out = env.dir.path().join(name);
    env.export(p, &out).0.unwrap();
    out
}

fn duration(env: &Env, file: &Path) -> f64 {
    let mut q = Project::default();
    env.probe(&mut q, file).duration.as_secs_f64()
}

/// One frame at `t` as packed Y, U, V of every pixel.
fn yuv444(env: &Env, file: &Path, t: f64) -> Vec<u8> {
    let o = Command::new(&env.info.ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-ss"])
        .arg(format!("{t}"))
        .arg("-i")
        .arg(file)
        .args([
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuv444p",
            "pipe:1",
        ])
        .output()
        .unwrap();
    assert!(o.status.success());
    let n = o.stdout.len() / 3;
    (0..n)
        .flat_map(|i| [o.stdout[i], o.stdout[n + i], o.stdout[2 * n + i]])
        .collect()
}

/// The RGB of the pixel in the middle of a `w` x `h` RGB24 frame.
fn middle(frame: &[u8], w: usize, h: usize) -> [i32; 3] {
    assert_eq!(frame.len(), w * h * 3);
    let at = (h / 2 * w + w / 2) * 3;
    [0, 1, 2].map(|k| i32::from(frame[at + k]))
}

fn close(a: [i32; 3], b: [i32; 3], by: i32) -> bool {
    a.iter().zip(&b).all(|(a, b)| (a - b).abs() <= by)
}

/// Runs the preview argv in a working folder with the files it needs and gives stdout.
fn run_preview(env: &Env, r: &render::PreviewRender, work: &Path) -> Vec<u8> {
    if let Some(doc) = &r.subtitles {
        std::fs::write(work.join("subs.ass"), doc).unwrap();
    }
    render::write_command_files(work, &r.command_files, &r.lut_files, &r.mask_files).unwrap();
    let o = Command::new(&env.info.ffmpeg)
        .current_dir(work)
        .args(&r.args)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    o.stdout
}

const SRC: render::Source = render::Source::Preview { proxies: false };

/// The still of the preview at `t` as (width, height, RGB24).
fn still(env: &Env, p: &Project, t: f64) -> (usize, usize, Vec<u8>) {
    let eg = render::output_geometry(p, &env.info.encoders).unwrap();
    let work = tempfile::tempdir().unwrap();
    let r = render::still_args(
        p,
        Micros::from_secs_f64(t),
        &eg,
        env.info.version,
        &work.path().join("g.txt"),
        SRC,
    )
    .unwrap();
    let rgba = run_preview(env, &r, work.path());
    let g = eg.preview();
    let rgb: Vec<u8> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    (g.width as usize, g.height as usize, rgb)
}

fn still_middle(env: &Env, p: &Project, t: f64) -> [i32; 3] {
    let (w, h, f) = still(env, p, t);
    middle(&f, w, h)
}

/// Mono 8 kHz samples of audio stream `stream` of a file.
fn samples(env: &Env, file: &Path, stream: usize) -> Vec<f64> {
    let o = Command::new(&env.info.ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(file)
        .arg("-map")
        .arg(format!("0:a:{stream}"))
        .args(["-ac", "1", "-ar", "8000", "-f", "s16le", "pipe:1"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    pcm(&o.stdout)
}

fn pcm(bytes: &[u8]) -> Vec<f64> {
    let (s, _) = bytes.as_chunks::<2>();
    s.iter()
        .map(|s| f64::from(i16::from_le_bytes(*s)))
        .collect()
}

/// The amplitude of the tone of `hz` in the 8 kHz samples from `from`, over `len` seconds.
fn tone(v: &[f64], hz: f64, from: f64, len: f64) -> f64 {
    let a = (from * 8000.0) as usize;
    let n = (len * 8000.0) as usize;
    let w = &v[a.min(v.len())..(a + n).min(v.len())];
    assert!(w.len() >= n * 9 / 10, "not enough samples at {from}");
    let step = std::f64::consts::TAU * hz / 8000.0;
    let (re, im) = w.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, s)| {
        let x = step * i as f64;
        (re + s * x.cos(), im + s * x.sin())
    });
    2.0 * (re * re + im * im).sqrt() / w.len() as f64
}

/// What the preview plays from `from`: mono 8 kHz samples.
fn preview_sound(env: &Env, p: &Project, from: f64) -> Vec<f64> {
    let work = tempfile::tempdir().unwrap();
    let args = render::preview_audio_args(
        p,
        Micros::from_secs_f64(from),
        8000,
        1,
        env.info.version,
        &work.path().join("a.txt"),
        SRC,
    )
    .unwrap();
    let o = Command::new(&env.info.ffmpeg)
        .current_dir(work.path())
        .args(&args)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    pcm(&o.stdout)
}

// covers: REQ-385
#[test]
fn fades_come_from_white_and_go_to_red_in_the_preview_and_the_export() {
    let Some((_one, env)) = turn_of() else {
        return;
    };
    let grey = flat(&env, "grey.mp4", "0x606060", 440, 2);
    let mut p = project_of(&env, &[&grey]);
    let id = p.timeline.clips[0].id;
    p.timeline.set_edge_fades(true).unwrap();
    p.timeline
        .set_fade_colour(id, true, Rgb(255, 255, 255))
        .unwrap();
    p.timeline
        .set_fade_colour(id, false, Rgb(255, 0, 0))
        .unwrap();
    let out = exported(&env, &p, "colours.mp4");
    let first = middle(&env.frame_rgb(&out, 0.0), 160, 90);
    assert!(close(first, [255, 255, 255], 4), "{first:?}");
    let mid = middle(&env.frame_rgb(&out, 1.0), 160, 90);
    assert!(close(mid, [96, 96, 96], 4), "{mid:?}");
    let last = middle(&env.frame_rgb(&out, 1.966), 160, 90);
    assert!(close(last, [255, 0, 0], 6), "{last:?}");
    assert!(close(still_middle(&env, &p, 0.0), [255, 255, 255], 4));
    // the sound fades as before: quiet at the very start
    let s = samples(&env, &out, 0);
    assert!(tone(&s, 440.0, 0.0, 0.05) * 3.0 < tone(&s, 440.0, 1.0, 0.1));
}

// covers: REQ-383
#[test]
fn a_cross_dissolve_mixes_the_picture_and_the_sound_and_shortens_the_video() {
    let Some((_one, env)) = turn_of() else {
        return;
    };
    let a = flat(&env, "dis-a.mp4", "0xC03020", 440, 3);
    let b = flat(&env, "dis-b.mp4", "0x2040C0", 880, 3);
    let c = flat(&env, "dis-c.mp4", "0x30A040", 660, 3);
    let mut p = project_of(&env, &[&a, &b, &c]);
    p.timeline
        .set_fade_length(Micros::from_secs_f64(1.0))
        .unwrap();
    p.timeline.toggle_fade(0).unwrap();
    p.timeline.toggle_fade(1).unwrap();
    p.timeline.set_dissolve(0, true).unwrap();
    p.timeline.set_dissolve(1, true).unwrap();
    assert_eq!(p.timeline.duration(), Micros::from_secs_f64(7.0));
    let out = exported(&env, &p, "dissolve.mp4");
    let d = duration(&env, &out);
    assert!((d - 7.0).abs() < 0.08, "{d}");
    let px = |t: f64| middle(&env.frame_rgb(&out, t), 160, 90);
    let (red, blue, green) = (px(1.0), px(3.5), px(6.0));
    assert!(
        red[0] > 150 && blue[2] > 150 && green[1] > 130,
        "{red:?} {blue:?} {green:?}"
    );
    let even = |x: [i32; 3], y: [i32; 3]| [0, 1, 2].map(|k| (x[k] + y[k]) / 2);
    // the middle of the dissolves, 2.5 s and 4.5 s, compared in the colour levels of the
    // video itself (Y, U, V): the conversion to RGB rounds by a few levels
    let yuv = |t: f64| middle(&yuv444(&env, &out, t), 160, 90);
    for (t, a, b) in [(2.5, 1.0, 3.5), (4.5, 3.5, 6.0)] {
        let (mixed, want) = (yuv(t), even(yuv(a), yuv(b)));
        assert!(close(mixed, want, 2), "at {t}: {mixed:?} {want:?}");
    }
    // each tone at half level in the middle, whole outside
    let s = samples(&env, &out, 0);
    let (full_a, full_b) = (tone(&s, 440.0, 1.0, 0.2), tone(&s, 880.0, 3.4, 0.2));
    for (hz, full) in [(440.0, full_a), (880.0, full_b)] {
        let half = tone(&s, hz, 2.45, 0.1) / full;
        assert!((half - 0.5).abs() < 0.06, "{hz}: {half}");
    }
    // the preview: the still in the middle and a quarter in, entered inside the dissolve
    let sred = still_middle(&env, &p, 1.0);
    let sblue = still_middle(&env, &p, 3.5);
    assert!(close(still_middle(&env, &p, 2.5), even(sred, sblue), 3));
    let quarter = [0, 1, 2].map(|k| (3 * sred[k] + sblue[k]) / 4);
    let got = still_middle(&env, &p, 2.25);
    assert!(close(got, quarter, 4), "{got:?} {quarter:?}");
    assert!(
        close(still_middle(&env, &p, 2.0), sred, 3),
        "starts on the first clip"
    );
    // playing from inside the dissolve: the gains go on from there
    let heard = preview_sound(&env, &p, 2.25);
    let (qa, qb) = (
        tone(&heard, 440.0, 0.0, 0.1) / full_a,
        tone(&heard, 880.0, 0.0, 0.1) / full_b,
    );
    assert!(
        (qa - 0.7).abs() < 0.08 && (qb - 0.3).abs() < 0.08,
        "{qa} {qb}"
    );
    let later = tone(&heard, 880.0, 1.0, 0.2) / full_b;
    assert!((later - 1.0).abs() < 0.08, "{later}");
    let length = heard.len() as f64 / 8000.0;
    assert!((length - 4.75).abs() < 0.08, "{length}");
}

/// A 2 s file with two sounds (440 Hz, then 880 Hz) named English and Italian, in the
/// container of `name`.
fn two_languages(env: &Env, name: &str, vcodec: &str, acodec: &str) -> PathBuf {
    env.fixture(
        name,
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=160x90:r=10:d=2",
            "-f",
            "lavfi",
            "-i",
            "sine=f=440:d=2:sample_rate=48000",
            "-f",
            "lavfi",
            "-i",
            "sine=f=880:d=2:sample_rate=48000",
            "-map",
            "0:v",
            "-map",
            "1:a",
            "-map",
            "2:a",
            "-c:v",
            vcodec,
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            acodec,
            "-metadata:s:a:0",
            "language=eng",
            "-metadata:s:a:1",
            "language=ita",
        ],
    )
}

fn track(separate: bool, volume: u8) -> Option<AddedTrack> {
    Some(AddedTrack {
        ordinal: 1,
        separate,
        volume,
    })
}

fn audio_streams(env: &Env, file: &Path) -> Vec<String> {
    let o = Command::new(&env.info.ffprobe)
        .args(["-v", "error", "-select_streams", "a", "-show_entries"])
        .args(["stream_tags=language", "-of", "csv=p=0"])
        .arg(file)
        .output()
        .unwrap();
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(|l| l.trim_end_matches(',').to_string())
        .collect()
}

// covers: REQ-386
#[test]
fn a_mixed_track_is_added_at_the_gain_of_the_volume_law() {
    let Some((_one, env)) = turn_of() else {
        return;
    };
    let file = two_languages(&env, "mix.mp4", "libx264", "aac");
    let mut p = project_of(&env, &[&file]);
    let id = p.timeline.clips[0].id;
    // track 2 alone at full level is the reference
    p.timeline.set_audio_track(id, 1).unwrap();
    let alone = exported(&env, &p, "alone.mp4");
    let full = tone(&samples(&env, &alone, 0), 880.0, 0.5, 1.0);
    p.timeline.set_audio_track(id, 0).unwrap();
    p.timeline.set_added_track(id, 1, track(false, 50)).unwrap();
    let mixed = exported(&env, &p, "mixed.mp4");
    assert_eq!(audio_streams(&env, &mixed).len(), 1, "mix keeps one stream");
    let s = samples(&env, &mixed, 0);
    let db = 20.0 * (tone(&s, 880.0, 0.5, 1.0) / full / 0.25).log10();
    assert!(db.abs() < 0.5, "added track off the law by {db} dB");
    // the main sound stays as loud as a track played alone (both fixtures are as loud)
    let kept = tone(&s, 440.0, 0.5, 1.0) / full;
    assert!((kept - 1.0).abs() < 0.06, "main sound at {kept}");
    // the preview plays the mixed track too, and not a separate one
    let heard = preview_sound(&env, &p, 0.0);
    let ratio = tone(&heard, 880.0, 0.5, 1.0) / tone(&heard, 440.0, 0.5, 1.0);
    assert!((ratio - 0.25).abs() < 0.03, "{ratio}");
    p.timeline.set_added_track(id, 1, track(true, 100)).unwrap();
    let heard = preview_sound(&env, &p, 0.0);
    assert!(tone(&heard, 880.0, 0.5, 1.0) < full * 0.02);
}

// covers: REQ-387
#[test]
fn separate_tracks_are_streams_of_their_own_in_every_container() {
    let Some((_one, env)) = turn_of() else {
        return;
    };
    let mut files = vec![
        two_languages(&env, "sep.mp4", "libx264", "aac"),
        two_languages(&env, "sep.mov", "libx264", "aac"),
        two_languages(&env, "sep.mkv", "libx264", "aac"),
    ];
    if env.info.encoders.contains("libvpx-vp9") && env.info.encoders.contains("libopus") {
        files.push(two_languages(&env, "sep.webm", "libvpx-vp9", "libopus"));
    }
    for file in files {
        let ext = file.extension().unwrap().to_str().unwrap().to_string();
        // the first clip writes track 2 on its own, the second does not
        let mut p = project_of(&env, &[&file, &file]);
        let id = p.timeline.clips[0].id;
        p.timeline.set_added_track(id, 1, track(true, 100)).unwrap();
        let out = exported(&env, &p, &format!("two.{ext}"));
        let languages = audio_streams(&env, &out);
        assert_eq!(languages.len(), 2, "{ext}: {languages:?}");
        assert_eq!(
            languages[1], "ita",
            "{ext}: the own stream is named by its source"
        );
        let (main, own) = (samples(&env, &out, 0), samples(&env, &out, 1));
        assert!(tone(&main, 880.0, 0.5, 1.0) < 40.0, "{ext}: not mixed");
        assert!(tone(&main, 440.0, 0.5, 1.0) > 2000.0, "{ext}");
        assert!(tone(&own, 880.0, 0.5, 1.0) > 2000.0, "{ext}");
        assert!(
            tone(&own, 880.0, 2.5, 1.0) < 40.0,
            "{ext}: silent in the other clip"
        );
    }
}

// covers: REQ-387
#[test]
fn an_audio_only_export_keeps_separate_tracks_in_m4a_and_refuses_mp3() {
    let Some((_one, env)) = turn_of() else {
        return;
    };
    let file = two_languages(&env, "only.mp4", "libx264", "aac");
    let mut p = project_of(&env, &[&file]);
    let id = p.timeline.clips[0].id;
    p.timeline.set_added_track(id, 1, track(true, 50)).unwrap();
    let out = env.dir.path().join("sound.m4a");
    let mut job = env.job(&p, &out);
    job.audio_only = true;
    let (tx, _rx) = channel();
    export::run(&job, &SystemRunner, &AtomicBool::new(false), &tx).unwrap();
    assert_eq!(audio_streams(&env, &out).len(), 2);
    job.output = env.dir.path().join("sound.mp3");
    job.format.audio = videolore::format::AudioChoice::Mp3;
    let e = export::run(&job, &SystemRunner, &AtomicBool::new(false), &tx).unwrap_err();
    assert!(e.to_string().contains("separate audio tracks"), "{e}");
    assert!(!job.output.exists());
}

/// A 2:1 video whose brightness tells its frame number: luma 30 + 1.5 n.
fn counting(env: &Env) -> PathBuf {
    made(
        env,
        "counting-360.mp4",
        "nullsrc=s=320x160:r=30:d=4,format=yuv420p,geq=lum='30+1.5*N':cb=128:cr=128",
        440,
        4,
    )
}

/// The grey level a decoder gives for the frame number `n` of [`counting`].
fn level(n: f64) -> f64 {
    (30.0 + 1.5 * n - 16.0) * 255.0 / 219.0
}

fn project_360(env: &Env, file: &Path, bullet: Bullet) -> Project {
    let mut p = project_of(env, &[file]);
    p.media[0].format.spherical = Some(true);
    let id = p.timeline.clips[0].id;
    p.timeline.set_bullet(id, Some(bullet)).unwrap();
    p
}

fn effect(rotation: Rotation) -> Bullet {
    Bullet {
        initial: Micros::from_secs_f64(1.0),
        turn: Micros::from_secs_f64(2.0),
        last: Micros::from_secs_f64(1.0),
        rotation,
        ..Bullet::new(Micros::from_secs_f64(2.0))
    }
}

// covers: REQ-379, REQ-381
#[test]
fn the_preview_and_the_flat_export_stop_and_restart_at_the_same_times() {
    let Some((_one, env)) = turn_of() else {
        return;
    };
    let file = counting(&env);
    let p = project_360(&env, &file, effect(Rotation::Horizontal));
    // 4 s of footage + 1 s + 2 s + 1 s
    assert_eq!(p.timeline.duration(), Micros::from_secs_f64(8.0));
    let out = exported_small(&env, &p, "bullet.mp4");
    let d = duration(&env, &out);
    assert!((d - 8.0).abs() < 0.04, "{d}");
    let (w, h) = (854, 480);
    let exported_at = |t: f64| f64::from(middle(&env.frame_rgb(&out, t), w, h)[1]);
    let map = p.timeline.clips[0].bullet_map().unwrap();
    // slowing, the stop, speeding up and after
    for t in [0.5, 2.0, 4.0, 5.8, 7.5] {
        let n = (map.to_src(Micros::from_secs_f64(t)).as_secs_f64() * 30.0).floor();
        let e = exported_at(t);
        let s = f64::from(still_middle(&env, &p, t)[1]);
        assert!(
            (e - level(n)).abs() <= 6.0,
            "export at {t}: {e} for frame {n}"
        );
        assert!((e - s).abs() <= 5.0, "preview and export at {t}: {s} {e}");
    }
    // the picture is held on the frame for the whole turn
    let held = exported_at(3.1);
    assert!((held - level(60.0)).abs() <= 3.0, "{held}");
    assert!((exported_at(4.9) - held).abs() <= 1.0);
    // the sound of the effect is silent, before and after it is the clip's own
    let s = samples(&env, &out, 0);
    assert!(tone(&s, 440.0, 0.3, 0.4) > 2000.0);
    assert!(tone(&s, 440.0, 1.1, 5.8) < 30.0);
    assert!(tone(&s, 440.0, 7.3, 0.4) > 2000.0);
    // playing from inside the turn: the held frame, then the speeding up
    let eg = render::output_geometry(&p, &env.info.encoders).unwrap();
    let work = tempfile::tempdir().unwrap();
    let r = render::preview_video_args(
        &p,
        Micros::from_secs_f64(4.0),
        &eg,
        env.info.version,
        &work.path().join("g.txt"),
        SRC,
    )
    .unwrap();
    let frames = run_preview(&env, &r, work.path());
    let g = eg.preview();
    let (w, h) = (g.width as usize, g.height as usize);
    let each: Vec<f64> = frames
        .chunks_exact(w * h * 4)
        .map(|f| f64::from(f[(h / 2 * w + w / 2) * 4 + 1]))
        .collect();
    let fps = g.fps.as_f64();
    assert!(
        (each.len() as f64 - 4.0 * fps).abs() <= 2.0,
        "{}",
        each.len()
    );
    assert!((each[0] - level(60.0)).abs() <= 4.0, "{}", each[0]);
    let last = each[(0.9 * fps) as usize];
    assert!((last - level(60.0)).abs() <= 4.0, "{last}");
    let late = each[(3.5 * fps) as usize];
    assert!((late - level(105.0)).abs() <= 6.0, "{late}");
    // and the sound from there: quiet until the effect ends
    let heard = preview_sound(&env, &p, 4.0);
    assert!(tone(&heard, 440.0, 0.1, 2.7) < 30.0);
    assert!(tone(&heard, 440.0, 3.2, 0.6) > 2000.0);
}

/// An equirectangular picture with a colour in each direction: green ahead, red to the
/// right, blue behind, yellow to the left, white above and black below.
fn directions(env: &Env) -> PathBuf {
    let top = "lt(Y,H/4)";
    let bottom = "gt(Y,3*H/4)";
    // the four quarters of the yaw: behind, left, front, right
    let left = "between(X,W/8,3*W/8)";
    let front = "between(X,3*W/8,5*W/8)";
    let right = "between(X,5*W/8,7*W/8)";
    let channel = |t: u32, l: u32, f: u32, r: u32, b: u32| {
        format!("if({top},{t},if({bottom},0,if({left},{l},if({front},{f},if({right},{r},{b})))))")
    };
    let video = format!(
        "nullsrc=s=640x320:r=30:d=2,format=rgb24,geq=r='{}':g='{}':b='{}'",
        channel(255, 220, 0, 220, 0),
        channel(255, 220, 200, 0, 0),
        channel(255, 0, 0, 0, 220),
    );
    made(env, "directions-360.mp4", &video, 440, 2)
}

fn colour_name(p: [i32; 3]) -> &'static str {
    match [p[0] > 120, p[1] > 120, p[2] > 120] {
        [false, true, false] => "green",
        [true, false, false] => "red",
        [false, false, true] => "blue",
        [true, true, false] => "yellow",
        [true, true, true] => "white",
        [false, false, false] => "black",
        _ => "other",
    }
}

fn turn(rotation: Rotation) -> Bullet {
    Bullet {
        initial: Micros::ZERO,
        turn: Micros::from_secs_f64(2.0),
        last: Micros::ZERO,
        rotation,
        ..Bullet::new(Micros::from_secs_f64(0.5))
    }
}

// covers: REQ-380, REQ-381
#[test]
fn the_camera_turns_to_the_side_or_over_the_top_and_comes_back() {
    let Some((_one, env)) = turn_of() else {
        return;
    };
    let file = directions(&env);
    // the hold is from 0.5 s to 2.5 s: quarter, half and three quarters, and the end
    for (rotation, want) in [
        (
            Rotation::Horizontal,
            ["green", "red", "blue", "yellow", "green"],
        ),
        (
            Rotation::Vertical,
            ["green", "white", "blue", "black", "green"],
        ),
    ] {
        let p = project_360(&env, &file, turn(rotation));
        let out = exported_small(&env, &p, &format!("{}.mp4", rotation.name()));
        for (t, want) in [0.2, 1.0, 1.5, 2.0, 2.7].into_iter().zip(want) {
            let got = middle(&env.frame_rgb(&out, t), 854, 480);
            assert_eq!(
                colour_name(got),
                want,
                "{rotation:?} export at {t}: {got:?}"
            );
            let got = still_middle(&env, &p, t);
            assert_eq!(
                colour_name(got),
                want,
                "{rotation:?} preview at {t}: {got:?}"
            );
        }
    }
}

// covers: REQ-382
#[test]
fn a_360_export_keeps_the_sphere_and_has_the_turn_in_it() {
    let Some((_one, env)) = turn_of() else {
        return;
    };
    let file = directions(&env);
    for (rotation, quarter) in [(Rotation::Horizontal, "red"), (Rotation::Vertical, "white")] {
        let p = project_360(&env, &file, turn(rotation));
        let out = env
            .dir
            .path()
            .join(format!("sphere-{}.mp4", rotation.name()));
        let mut job = env.job(&p, &out);
        job.mode = render::ExportMode::Sphere360;
        let (tx, _rx) = channel();
        export::run(&job, &SystemRunner, &AtomicBool::new(false), &tx).unwrap();
        let mut q = Project::default();
        let m = env.probe(&mut q, &out);
        assert!(m.format.is_360(), "still a 360 file");
        assert_eq!((m.format.width, m.format.height), (640, 320));
        assert!(
            (m.duration.as_secs_f64() - 4.0).abs() < 0.05,
            "{:?}",
            m.duration
        );
        for (t, want) in [
            (0.2, "green"),
            (1.0, quarter),
            (1.5, "blue"),
            (2.9, "green"),
        ] {
            let got = middle(&env.frame_rgb(&out, t), 640, 320);
            assert_eq!(colour_name(got), want, "{rotation:?} at {t}: {got:?}");
        }
    }
}
