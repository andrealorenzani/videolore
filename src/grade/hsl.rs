// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Colour helpers: luma, hue, HSL and the smooth step used for the weights.

/// Rec. 709 luma of encoded values.
pub(super) fn luma(v: [f32; 3]) -> f32 {
    0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]
}

/// Largest channel minus smallest.
pub(super) fn chroma(v: [f32; 3]) -> f32 {
    v[0].max(v[1]).max(v[2]) - v[0].min(v[1]).min(v[2])
}

/// Hue in degrees, 0..360; 0 for greys.
pub(super) fn hue(v: [f32; 3]) -> f32 {
    let [r, g, b] = v;
    let c = chroma(v);
    if c <= 0.0 {
        return 0.0;
    }
    let max = r.max(g).max(b);
    let h = if max == r {
        (g - b) / c
    } else if max == g {
        (b - r) / c + 2.0
    } else {
        (r - g) / c + 4.0
    };
    (h * 60.0).rem_euclid(360.0)
}

pub(super) fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Hue (degrees), saturation and lightness.
pub(super) fn to_hsl(v: [f32; 3]) -> [f32; 3] {
    let max = v[0].max(v[1]).max(v[2]);
    let min = v[0].min(v[1]).min(v[2]);
    let l = (max + min) / 2.0;
    let d = 1.0 - (2.0 * l - 1.0).abs();
    let s = if d > 0.0 { (max - min) / d } else { 0.0 };
    [hue(v), s.min(1.0), l]
}

pub(super) fn from_hsl([h, s, l]: [f32; 3]) -> [f32; 3] {
    let a = s * l.min(1.0 - l);
    let channel = |n: f32| {
        let k = (n + h.rem_euclid(360.0) / 30.0) % 12.0;
        (l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)).clamp(0.0, 1.0)
    };
    [channel(0.0), channel(8.0), channel(4.0)]
}
