// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The "Colour" sliders (REQ-395): nine colour ranges, each with hue, saturation and
//! luminance, with feathered weights so that a change fades into the neighbouring colours.

use super::hsl::{chroma, from_hsl, hue, luma, smoothstep, to_hsl};
use super::unit;

/// A colour range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range {
    Red,
    Yellow,
    Green,
    Cyan,
    Blue,
    Purple,
    Magenta,
    White,
    Black,
}

impl Range {
    /// In the order in which they are applied.
    pub const ALL: [Range; 9] = [
        Range::Red,
        Range::Yellow,
        Range::Green,
        Range::Cyan,
        Range::Blue,
        Range::Purple,
        Range::Magenta,
        Range::White,
        Range::Black,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Range::Red => "Red",
            Range::Yellow => "Yellow",
            Range::Green => "Green",
            Range::Cyan => "Cyan",
            Range::Blue => "Blue",
            Range::Purple => "Purple",
            Range::Magenta => "Magenta",
            Range::White => "White",
            Range::Black => "Black",
        }
    }

    /// How much of a change of this range the colour `v` gets, 0..=1.
    pub fn weight(self, v: [f32; 3]) -> f32 {
        let centre = match self {
            Range::Red => 0.0,
            Range::Yellow => 60.0,
            Range::Green => 120.0,
            Range::Cyan => 180.0,
            Range::Blue => 240.0,
            Range::Purple => 275.0,
            Range::Magenta => 300.0,
            Range::White => return smoothstep(0.7, 0.95, luma(v)),
            Range::Black => return 1.0 - smoothstep(0.05, 0.3, luma(v)),
        };
        let d = (hue(v) - centre).rem_euclid(360.0);
        let d = d.min(360.0 - d);
        // greys have no hue: gated by the chroma, which is continuous near black and white
        ((45.0 - d) / 30.0).clamp(0.0, 1.0) * smoothstep(0.05, 0.15, chroma(v))
    }
}

/// The three sliders of one range, -100..=100.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Adjust {
    pub hue: f32,
    pub saturation: f32,
    pub luminance: f32,
}

/// The sliders of all the ranges, in the order of [`Range::ALL`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Colours(pub [Adjust; 9]);

impl Colours {
    pub fn of(&self, range: Range) -> &Adjust {
        &self.0[range as usize]
    }

    pub fn of_mut(&mut self, range: Range) -> &mut Adjust {
        &mut self.0[range as usize]
    }

    pub(super) fn apply(&self, mut v: [f32; 3]) -> [f32; 3] {
        for range in Range::ALL {
            let a = self.of(range);
            if *a == Adjust::default() {
                continue;
            }
            let w = range.weight(v);
            if w <= 0.0 {
                continue;
            }
            let [mut h, mut s, l] = to_hsl(v);
            // 100 turns the hue by 30 degrees
            h += 30.0 * unit(a.hue) * w;
            // more saturation takes a share of the room left, so that nothing clips
            let k = unit(a.saturation) * w;
            s *= if k > 0.0 {
                1.0 + k * (1.0 - s)
            } else {
                1.0 + k
            };
            v = from_hsl([h, s, l]);
            // luminance: a quarter of the way to white or black, channel by channel (a change
            // of the HSL lightness would turn the noise of near-black pixels into colour)
            let d = 0.25 * unit(a.luminance) * w;
            v = v.map(|c| super::lift(c, d));
        }
        v
    }
}
