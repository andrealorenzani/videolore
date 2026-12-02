// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The colour adjustments of the LUT generator (REQ-394, REQ-395): pure functions on encoded
//! RGB values in 0..=1 (no colour management). This module imports nothing from the crate.
//!
//! Every slider goes from -100 to +100 and 0 changes nothing. The order of [`Grade::apply`]
//! is fixed: brightness, contrast, highlights, shadows, ambience, saturation, then the colour
//! ranges in the order of [`Range::ALL`], each on the output of the one before.

mod hsl;
mod ranges;
#[cfg(test)]
mod tests;

pub use ranges::{Adjust, Colours, Range};

use hsl::{chroma, hue, luma, smoothstep};

/// The largest value of a slider.
pub const LIMIT: f32 = 100.0;

/// The "Tune image" sliders.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tune {
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    /// Vibrance: raises the less saturated colours more and protects skin tones.
    pub ambience: f32,
    pub highlights: f32,
    pub shadows: f32,
}

/// All the adjustments.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Grade {
    pub tune: Tune,
    pub colours: Colours,
}

/// A slider value as -1..=1; a value that is not a number counts as 0.
fn unit(v: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(-LIMIT, LIMIT) / LIMIT
    }
}

fn each(v: [f32; 3], f: impl Fn(f32) -> f32) -> [f32; 3] {
    v.map(|c| f(c).clamp(0.0, 1.0))
}

/// Towards white for `k > 0`, towards black for `k < 0`.
fn lift(c: f32, k: f32) -> f32 {
    if k > 0.0 {
        c + k * (1.0 - c)
    } else {
        c + k * c
    }
}

impl Tune {
    fn apply(&self, mut v: [f32; 3]) -> [f32; 3] {
        let t = unit(self.brightness);
        if t != 0.0 {
            v = each(v, |c| c + 0.25 * t);
        }
        let t = unit(self.contrast);
        if t != 0.0 {
            let k = t.exp2();
            v = each(v, |c| (c - 0.5) * k + 0.5);
        }
        let t = unit(self.highlights);
        if t != 0.0 {
            let w = smoothstep(0.5, 1.0, luma(v));
            v = each(v, |c| lift(c, t * w));
        }
        let t = unit(self.shadows);
        if t != 0.0 {
            let w = 1.0 - smoothstep(0.0, 0.5, luma(v));
            v = each(v, |c| lift(c, t * w));
        }
        let t = unit(self.ambience);
        if t != 0.0 {
            let max = v[0].max(v[1]).max(v[2]);
            let saturation = if max > 0.0 { chroma(v) / max } else { 0.0 };
            // skin hues (15 to 50 degrees, feathered) get half of the change
            let h = hue(v);
            let skin = smoothstep(5.0, 15.0, h) * (1.0 - smoothstep(50.0, 60.0, h));
            let w = (1.0 - saturation) * (1.0 - 0.5 * skin);
            let y = luma(v);
            v = each(v, |c| y + (c - y) * (1.0 + t * w));
        }
        let t = unit(self.saturation);
        if t != 0.0 {
            let y = luma(v);
            v = each(v, |c| y + (c - y) * (1.0 + t));
        }
        v
    }
}

impl Grade {
    /// The colour the adjustments give for `rgb` (encoded values, clamped to 0..=1).
    pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        let v = each(rgb, |c| if c.is_nan() { 0.0 } else { c });
        self.colours.apply(self.tune.apply(v))
    }
}
