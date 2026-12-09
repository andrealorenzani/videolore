// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! 4.1.0 with the real ffmpeg: the vignette and the LUT of the generator as the preview and
//! the export draw them, and the timer in an exported file.

use super::*;
use videolore::preview::Frame;
use videolore::timeline::FrameTarget;
use videolore::vignette::Vignette;

const W: u32 = 160;
const H: u32 = 90;
const SOURCE: [u8; 3] = [96, 128, 160];

/// A project with `clips` clips of 1 s of one plain colour.
fn plain(env: &Env, clips: usize) -> Project {
    let file = env.dir.path().join("plain.mp4");
    let [r, g, b] = SOURCE;
    let out = Command::new(&env.info.ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg(format!(
            "color=c=0x{r:02x}{g:02x}{b:02x}:s={W}x{H}:r=10:d=1"
        ))
        .args(["-c:v", "libx264", "-qp", "0", "-pix_fmt", "yuv444p"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(out.status.success());
    let mut p = Project::default();
    let m = env.probe(&mut p, &file);
    for _ in 0..clips {
        p.timeline.append(&m).unwrap();
    }
    p
}

/// The preview picture at `at`.
fn shown(env: &Env, p: &Project, at: Micros) -> Frame {
    let cfg = PreviewConfig {
        runner: limited(Priority::Preview),
        ffmpeg: env.info.ffmpeg.clone(),
        version: env.info.version,
        encoders: env.info.encoders.clone(),
    };
    let preview = Preview::new(Some(cfg), Box::new(NullSink));
    preview.grab(p, at).unwrap()().unwrap()
}

fn rgb(f: &Frame, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * f.width + x) * 4) as usize;
    [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2]]
}

fn near(a: [u8; 3], b: [u8; 3], levels: u8, what: &str) {
    assert!(
        a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= levels),
        "{what}: {a:?} and {b:?}"
    );
}

// covers: REQ-409
// covers: REQ-410
// covers: REQ-411
#[test]
fn the_vignette_darkens_the_edge_and_brightens_the_centre_of_its_clip_only() {
    let Some(env) = setup() else { return };
    let mut p = plain(&env, 3);
    let plain_picture = shown(&env, &p, Micros(500_000));
    let v = Vignette::new((W, H));
    let middle = p.timeline.clips[1].id;
    p.timeline.set_vignette(middle, Some(v)).unwrap();

    let graded = shown(&env, &p, Micros(1_500_000));
    assert_eq!((graded.width, graded.height), (W, H));
    let (dark, light) = v.masks((W, H));
    for (x, y) in [(0, 0), (W / 2, H / 2), (W - 1, H / 2), (W / 4, H / 4)] {
        let i = (y * W + x) as usize;
        let want = rgb(&plain_picture, x, y).map(|c| {
            let m = f64::from(c) * f64::from(dark[i]) / 255.0;
            (255.0 - (255.0 - m) * (255.0 - f64::from(light[i])) / 255.0).round() as u8
        });
        near(rgb(&graded, x, y), want, 2, "the formula");
    }
    assert!(rgb(&graded, 0, 0)[1] < rgb(&plain_picture, 0, 0)[1] - 20);
    assert!(rgb(&graded, W / 2, H / 2)[1] > rgb(&plain_picture, 0, 0)[1] + 10);
    // the clips before and after are as they were
    for at in [500_000, 2_500_000] {
        assert_eq!(shown(&env, &p, Micros(at)).rgba, plain_picture.rgba);
    }

    // the export has the same picture
    let out = env.dir.path().join("vignette.mp4");
    env.export(&p, &out).0.unwrap();
    let exported = env.frame_rgb(&out, 1.5);
    for (x, y) in [(2, 2), (W / 2, H / 2), (W / 4, H / 4)] {
        let i = ((y * W + x) * 3) as usize;
        let got = [exported[i], exported[i + 1], exported[i + 2]];
        near(got, rgb(&graded, x, y), 4, "preview and export");
    }
}

// covers: REQ-404
#[test]
fn a_lut_of_the_generator_looks_in_the_editor_as_in_the_generator() {
    let Some(env) = setup() else { return };
    let mut p = plain(&env, 1);
    let before = rgb(&shown(&env, &p, Micros(500_000)), W / 2, H / 2);
    let mut grade = videolore::grade::Grade::default();
    grade.tune.brightness = 20.0;
    grade.tune.saturation = 15.0;
    // what the generator sends, and what its preview shows
    let table = videolore::lut::Lut::from_fn(33, |c| grade.apply(c));
    let bytes = videolore::lut::write::Format::Cube.bytes(&table).unwrap();
    let cube = env.dir.path().join("generator.cube");
    std::fs::write(&cube, bytes).unwrap();
    let want = grade
        .apply(before.map(|v| f32::from(v) / 255.0))
        .map(|v| (v * 255.0).round() as u8);
    let clip = p.timeline.clips[0].id;
    p.timeline
        .set_lut(
            FrameTarget::Clip(clip),
            Some(cube.to_str().unwrap().to_string()),
        )
        .unwrap();
    videolore::lut::cached(cube.to_str().unwrap()).unwrap();
    let got = rgb(&shown(&env, &p, Micros(500_000)), W / 2, H / 2);
    assert_ne!(got, before);
    near(got, want, 2, "editor and generator");
}

// covers: REQ-406
// covers: REQ-407
#[test]
fn an_exported_timer_counts_down_on_the_picture() {
    let Some(env) = setup() else { return };
    if !env.info.has_subtitles() {
        return;
    }
    let mut p = plain(&env, 3);
    let spec = videolore::timer::TimerSpec {
        mode: videolore::timer::TimerMode::Countdown,
        set_secs: 3,
        fade_out_at_zero: false,
    };
    let id = p.texts.new_id();
    let mut item = videolore::text::TextItem::new_timer(id, spec, Micros::ZERO);
    item.ttl = Micros(3_000_000);
    item.width = 800;
    item.height = 600;
    p.texts.add(item).unwrap();
    let out = env.dir.path().join("timer.mp4");
    env.export(&p, &out).0.unwrap();
    // 00:03, then 00:02: digits are drawn, and they change from one second to the next
    let (first, second) = (env.frame_rgb(&out, 0.5), env.frame_rgb(&out, 1.5));
    let drawn = |f: &[u8]| f.chunks(3).filter(|p| p.iter().all(|v| *v > 200)).count();
    assert!(drawn(&first) > 20, "{}", drawn(&first));
    let changed = first
        .iter()
        .zip(&second)
        .filter(|(a, b)| a.abs_diff(**b) > 60)
        .count();
    assert!(changed > 20, "{changed}");
}
