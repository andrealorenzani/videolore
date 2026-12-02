// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use super::hsl::{from_hsl, to_hsl};
use super::*;

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
}

fn tuned(f: impl FnOnce(&mut Tune)) -> Grade {
    let mut g = Grade::default();
    f(&mut g.tune);
    g
}

const SAMPLES: [[f32; 3]; 8] = [
    [0.0, 0.0, 0.0],
    [1.0, 1.0, 1.0],
    [0.5, 0.5, 0.5],
    [1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.0, 1.0],
    [0.8, 0.6, 0.5],
    [0.03, 0.02, 0.01],
];

// covers: REQ-394
#[test]
fn at_zero_the_picture_is_unchanged() {
    for v in SAMPLES {
        assert_eq!(Grade::default().apply(v), v);
        assert!(near(from_hsl(to_hsl(v)), v), "{v:?}");
    }
    let odd = Grade::default().apply([f32::NAN, 2.0, -1.0]);
    assert_eq!(odd, [0.0, 1.0, 0.0]);
    assert_eq!(unit(f32::NAN), 0.0);
    assert_eq!(unit(f32::INFINITY), 1.0);
}

// covers: REQ-394
#[test]
fn highlights_leave_black_and_shadows_leave_white() {
    let high = tuned(|t| t.highlights = 100.0);
    assert!(near(high.apply([0.0; 3]), [0.0; 3]));
    assert!(near(high.apply([0.4; 3]), [0.4; 3]), "dark tones stay");
    assert!(high.apply([0.85; 3])[0] > 0.9);
    assert!(tuned(|t| t.highlights = -100.0).apply([0.85; 3])[0] < 0.5);
    let shadow = tuned(|t| t.shadows = 100.0);
    assert!(near(shadow.apply([1.0; 3]), [1.0; 3]));
    assert!(near(shadow.apply([0.6; 3]), [0.6; 3]), "light tones stay");
    assert!(shadow.apply([0.05; 3])[0] > 0.5);
    assert!(tuned(|t| t.shadows = -100.0).apply([0.1; 3])[0] < 0.05);
}

// covers: REQ-394
#[test]
fn each_tune_slider_moves_the_picture_its_way() {
    let grey = [0.5; 3];
    assert!(near(tuned(|t| t.brightness = 100.0).apply(grey), [0.75; 3]));
    let contrast = tuned(|t| t.contrast = 100.0);
    assert!(near(contrast.apply(grey), grey));
    assert!(near(contrast.apply([0.25; 3]), [0.0; 3]));
    let red = [0.8, 0.2, 0.2];
    let grey_red = tuned(|t| t.saturation = -100.0).apply(red);
    assert!((grey_red[0] - grey_red[1]).abs() < 1e-4);
    // ambience: a dull colour gains more than a strong one, and skin less than others
    let ambience = tuned(|t| t.ambience = 100.0);
    let gain = |v: [f32; 3]| (hsl::chroma(ambience.apply(v)) / hsl::chroma(v)) - 1.0;
    let dull_blue = [0.45, 0.45, 0.6];
    assert!(gain(dull_blue) > gain([0.1, 0.1, 0.9]));
    let skin = [0.6, 0.5, 0.45];
    let same_but_blue = [0.45, 0.5, 0.6];
    assert!(gain(skin) < gain(same_but_blue) * 0.7);
    assert!(near(ambience.apply([0.0; 3]), [0.0; 3]));
}

// covers: REQ-395
#[test]
fn saturation_off_on_red_greys_red_only_and_reset_gives_the_picture_back() {
    let mut g = Grade::default();
    g.colours.of_mut(Range::Red).saturation = -100.0;
    let out = g.apply([0.9, 0.1, 0.1]);
    assert!(near(out, [0.5; 3]), "{out:?}");
    for v in [[0.1, 0.1, 0.9], [0.1, 0.9, 0.1], [0.5; 3]] {
        assert!(near(g.apply(v), v), "{v:?}");
    }
    // the change fades into the neighbours: orange gets part of it
    let orange = [0.9, 0.5, 0.1];
    let w = Range::Red.weight(orange);
    assert!(w > 0.0 && w < 1.0, "{w}");
    g.colours = Colours::default();
    assert_eq!(g.apply([0.9, 0.1, 0.1]), [0.9, 0.1, 0.1]);
}

// covers: REQ-395
#[test]
fn hue_and_luminance_move_their_range_and_white_and_black_the_tones() {
    let mut g = Grade::default();
    g.colours.of_mut(Range::Red).hue = 100.0;
    assert!(near(g.apply([1.0, 0.0, 0.0]), [1.0, 0.5, 0.0]));
    let mut g = Grade::default();
    g.colours.of_mut(Range::Blue).luminance = 100.0;
    assert!(g.apply([0.0, 0.0, 1.0])[0] > 0.2);
    g.colours.of_mut(Range::Blue).luminance = -100.0;
    assert!(g.apply([0.0, 0.0, 1.0])[2] < 0.8);
    let mut g = Grade::default();
    g.colours.of_mut(Range::White).luminance = -100.0;
    g.colours.of_mut(Range::Black).luminance = 100.0;
    assert!(g.apply([1.0; 3])[0] < 0.8);
    assert!(g.apply([0.0; 3])[0] > 0.2);
    assert!(near(g.apply([0.5; 3]), [0.5; 3]));
    let names: Vec<&str> = Range::ALL.iter().map(|r| r.name()).collect();
    for wanted in [
        "Red", "Green", "Blue", "Cyan", "Magenta", "Yellow", "Purple", "White", "Black",
    ] {
        assert!(names.contains(&wanted), "{wanted}");
    }
}

// covers: REQ-394, REQ-395
#[test]
fn extreme_settings_stay_in_range_for_every_colour() {
    for sign in [-100.0, 100.0] {
        let mut g = tuned(|t| {
            *t = Tune {
                brightness: sign,
                contrast: sign,
                saturation: sign,
                ambience: sign,
                highlights: sign,
                shadows: sign,
            }
        });
        g.colours.0 = [Adjust {
            hue: sign,
            saturation: sign,
            luminance: sign,
        }; 9];
        for i in 0..729 {
            let v = [i % 9, i / 9 % 9, i / 81].map(|c| c as f32 / 8.0);
            assert!(g.apply(v).iter().all(|c| (0.0..=1.0).contains(c)), "{v:?}");
        }
    }
}
