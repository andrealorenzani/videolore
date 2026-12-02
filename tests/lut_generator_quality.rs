// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Quality of the LUTs of videolore-lut-generator (REQ-400): on the sample picture, the
//! exported table against the preview, which applies the adjustments to every pixel.

use std::collections::HashSet;
use videolore::grade::{Grade, Range, Tune};
use videolore::lut::Lut;

fn sample_colours() -> Vec<[f32; 3]> {
    let bytes = include_bytes!("../assets/images/lut-generator-sample.png");
    let picture = image::load_from_memory(bytes).unwrap().to_rgb8();
    let distinct: HashSet<[u8; 3]> = picture.pixels().map(|p| p.0).collect();
    distinct
        .into_iter()
        .map(|c| c.map(|v| f32::from(v) / 255.0))
        .collect()
}

/// A usual look: every Tune slider and some colour ranges at moderate values.
fn look() -> Grade {
    let mut g = Grade {
        tune: Tune {
            brightness: 10.0,
            contrast: 20.0,
            saturation: 15.0,
            ambience: 30.0,
            highlights: -30.0,
            shadows: 30.0,
        },
        ..Grade::default()
    };
    g.colours.of_mut(Range::Red).saturation = 20.0;
    g.colours.of_mut(Range::Yellow).hue = -15.0;
    g.colours.of_mut(Range::Blue).luminance = -20.0;
    g.colours.of_mut(Range::White).saturation = -20.0;
    g.colours.of_mut(Range::Black).luminance = 10.0;
    g
}

/// For each colour of the sample, the largest channel difference in 8-bit levels.
fn errors(grade: &Grade, size: usize, colours: &[[f32; 3]]) -> Vec<f32> {
    let lut = Lut::from_fn(size, |c| grade.apply(c));
    colours
        .iter()
        .map(|&c| {
            let (a, b) = (lut.sample(c), grade.apply(c));
            (0..3)
                .map(|k| (a[k] - b[k]).abs() * 255.0)
                .fold(0.0, f32::max)
        })
        .collect()
}

// covers: REQ-400
#[test]
fn the_exported_table_reproduces_the_preview_of_the_sample() {
    let colours = sample_colours();
    assert!(colours.len() > 10_000);
    for (size, limit) in [(65, 2.0), (33, 4.0)] {
        let e = errors(&look(), size, &colours);
        let worst = e.iter().fold(0.0f32, |a, &b| a.max(b));
        let over = e.iter().filter(|&&x| x > limit).count();
        println!(
            "{size} points: worst {worst:.2} levels, {over}/{} colours over",
            e.len()
        );
        assert!(worst <= limit, "{size} points: {worst} levels, {over} over");
    }
}
