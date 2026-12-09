// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The frequency histogram of a sound (REQ-413): how loud each band is in the last few
//! milliseconds. Pure: samples in, one value from 0 to 1 per band out.

/// Samples looked at (a power of two, about 43 ms at 48 kHz).
pub const WINDOW: usize = 2048;
/// Bars of the histogram.
pub const BANDS: usize = 32;
/// The lowest and highest frequency shown, in Hz.
pub const LOW: f32 = 40.0;
pub const HIGH: f32 = 16_000.0;
/// Quieter than this (dB below full scale) is an empty bar.
pub const FLOOR_DB: f32 = -80.0;

/// The frequency where band `i` starts (band `BANDS` = the end of the last one); the bands
/// are evenly spaced on a logarithmic scale.
pub fn edge(i: usize) -> f32 {
    LOW * (HIGH / LOW).powf(i as f32 / BANDS as f32)
}

/// The bars of the last [`WINDOW`] samples of `mono` (one channel) at `rate` Hz. Fewer
/// samples count as silence before them.
pub fn bands(mono: &[i16], rate: u32) -> [f32; BANDS] {
    let mut re = vec![0.0f32; WINDOW];
    let mut im = vec![0.0f32; WINDOW];
    let tail = &mono[mono.len().saturating_sub(WINDOW)..];
    let first = WINDOW - tail.len();
    let mut weight = 0.0;
    for (i, v) in re.iter_mut().enumerate() {
        // Hann window
        let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / WINDOW as f32).cos();
        weight += w;
        if i >= first {
            *v = w * f32::from(tail[i - first]) / 32768.0;
        }
    }
    fft(&mut re, &mut im);
    // the level of each bin: a full-scale tone reads 0 dB
    let level: Vec<f32> = (0..WINDOW / 2)
        .map(|k| 2.0 * re[k].hypot(im[k]) / weight)
        .collect();
    let bin = rate.max(1) as f32 / WINDOW as f32;
    let mut out = [0.0; BANDS];
    for (i, o) in out.iter_mut().enumerate() {
        let (from, to) = (edge(i), edge(i + 1));
        let a = (from / bin).ceil() as usize;
        let b = (to / bin).ceil() as usize;
        // a low band narrower than a bin takes the bin nearest to its middle
        let range = if a < b {
            a..b
        } else {
            let mid = ((from * to).sqrt() / bin).round() as usize;
            mid..mid + 1
        };
        let peak = range
            .filter_map(|k| level.get(k))
            .fold(0.0f32, |m, v| m.max(*v));
        if peak > 0.0 {
            *o = ((20.0 * peak.log10() - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0);
        }
    }
    out
}

/// In-place radix-2 FFT of a power-of-two number of points.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let step = -std::f32::consts::TAU / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (step * k as f32).sin_cos();
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                (re[a], im[a]) = (re[a] + tr, im[a] + ti);
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, amplitude: f32) -> Vec<i16> {
        (0..WINDOW)
            .map(|i| {
                let t = i as f32 / 48_000.0;
                (amplitude * 32767.0 * (std::f32::consts::TAU * hz * t).sin()) as i16
            })
            .collect()
    }

    // covers: REQ-413
    #[test]
    fn a_tone_fills_the_band_of_its_frequency_and_silence_none() {
        for hz in [440.0f32, 100.0, 5000.0] {
            let bars = bands(&tone(hz, 0.5), 48_000);
            let loudest = (0..BANDS)
                .max_by(|a, b| bars[*a].total_cmp(&bars[*b]))
                .unwrap();
            assert!(
                edge(loudest) * 0.9 <= hz && hz <= edge(loudest + 1) * 1.1,
                "{hz} Hz in band {loudest}"
            );
            assert!(bars[loudest] > 0.85, "{}", bars[loudest]);
            // far from the tone nothing is shown
            let far = if loudest > BANDS / 2 { 0 } else { BANDS - 1 };
            assert!(bars[far] < 0.1, "{}", bars[far]);
        }
        assert_eq!(bands(&[0; WINDOW], 48_000), [0.0; BANDS]);
        assert_eq!(bands(&[], 48_000), [0.0; BANDS]);
        assert!(bands(&tone(440.0, 0.5), 0).iter().all(|v| *v <= 1.0));
    }
}
