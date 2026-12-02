// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The colour change between an original and a modified picture (REQ-397), as a lattice of
//! displacements: every pixel pair adds `modified - original` to the eight lattice points
//! around the original colour. Points no pair reaches take the average of their neighbours.

/// Points per edge of the displacement lattice.
pub const EDGE: usize = 65;

/// The cell of a lattice that holds a colour: its lowest corner and the fraction inside.
pub(super) struct Cell {
    size: usize,
    low: [usize; 3],
    frac: [f32; 3],
}

impl Cell {
    pub(super) fn of(size: usize, rgb: [f32; 3]) -> Cell {
        let mut low = [0; 3];
        let mut frac = [0.0; 3];
        for k in 0..3 {
            let x = rgb[k].clamp(0.0, 1.0) * (size - 1) as f32;
            // NaN becomes 0 in the cast
            low[k] = (x as usize).min(size - 2);
            frac[k] = (x - low[k] as f32).clamp(0.0, 1.0);
        }
        Cell { size, low, frac }
    }

    /// The eight corners as (index, red fastest; trilinear weight).
    pub(super) fn corners(&self) -> [(usize, f32); 8] {
        std::array::from_fn(|c| {
            let mut index = 0;
            let mut weight = 1.0;
            let mut step = 1;
            for k in 0..3 {
                let up = (c >> k) & 1;
                index += (self.low[k] + up) * step;
                weight *= if up == 1 {
                    self.frac[k]
                } else {
                    1.0 - self.frac[k]
                };
                step *= self.size;
            }
            (index, weight)
        })
    }
}

fn level(v: u8) -> f32 {
    f32::from(v) / 255.0
}

/// Collects the pixel pairs.
pub struct Accumulator {
    weight: Vec<f64>,
    sum: Vec<[f64; 3]>,
}

impl Default for Accumulator {
    fn default() -> Accumulator {
        Accumulator::new()
    }
}

impl Accumulator {
    pub fn new() -> Accumulator {
        Accumulator {
            weight: vec![0.0; EDGE * EDGE * EDGE],
            sum: vec![[0.0; 3]; EDGE * EDGE * EDGE],
        }
    }

    /// One pixel of the original and the same pixel of the modified picture.
    pub fn add(&mut self, original: [u8; 3], modified: [u8; 3]) {
        let d: [f64; 3] =
            std::array::from_fn(|k| f64::from(level(modified[k]) - level(original[k])));
        for (i, w) in Cell::of(EDGE, original.map(level)).corners() {
            let w = f64::from(w);
            if w > 0.0 {
                self.weight[i] += w;
                for (s, d) in self.sum[i].iter_mut().zip(d) {
                    *s += w * d;
                }
            }
        }
    }

    /// The fitted change. With no pair at all it changes nothing.
    pub fn finish(self) -> PairFit {
        let total = EDGE * EDGE * EDGE;
        let mut shift = vec![[0.0f32; 3]; total];
        let mut known = vec![false; total];
        for i in 0..total {
            if self.weight[i] > 0.0 {
                shift[i] = self.sum[i].map(|s| (s / self.weight[i]) as f32);
                known[i] = true;
            }
        }
        // ring by ring outwards from the colours of the pictures
        let neighbours = |i: usize| {
            [1, EDGE, EDGE * EDGE].into_iter().flat_map(move |step| {
                let at = i / step % EDGE;
                [
                    (at > 0).then(|| i - step),
                    (at + 1 < EDGE).then(|| i + step),
                ]
                .into_iter()
                .flatten()
            })
        };
        let mut queued = known.clone();
        let mut ring: Vec<usize> = Vec::new();
        let grow = |from: usize, queued: &mut Vec<bool>, ring: &mut Vec<usize>| {
            for n in neighbours(from) {
                if !queued[n] {
                    queued[n] = true;
                    ring.push(n);
                }
            }
        };
        for i in (0..total).filter(|&i| known[i]) {
            grow(i, &mut queued, &mut ring);
        }
        while !ring.is_empty() {
            let values: Vec<[f32; 3]> = ring
                .iter()
                .map(|&i| {
                    let mut sum = [0.0; 3];
                    let mut count = 0.0;
                    for n in neighbours(i).filter(|&n| known[n]) {
                        sum = std::array::from_fn(|k| sum[k] + shift[n][k]);
                        count += 1.0;
                    }
                    sum.map(|s: f32| s / f32::max(count, 1.0))
                })
                .collect();
            let mut next = Vec::new();
            for (&i, v) in ring.iter().zip(values) {
                shift[i] = v;
                known[i] = true;
            }
            for &i in &ring {
                grow(i, &mut queued, &mut next);
            }
            ring = next;
        }
        PairFit { shift }
    }
}

/// The colour change fitted from a pair of pictures.
#[derive(Debug, Clone, PartialEq)]
pub struct PairFit {
    shift: Vec<[f32; 3]>,
}

impl PairFit {
    /// The colour `rgb` becomes.
    pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        let mut d = [0.0f32; 3];
        for (i, w) in Cell::of(EDGE, rgb).corners() {
            for (d, s) in d.iter_mut().zip(self.shift[i]) {
                *d += w * s;
            }
        }
        std::array::from_fn(|k| (rgb[k] + d[k]).clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // covers: REQ-397
    #[test]
    fn a_brighter_picture_gives_its_brightness_back_within_two_levels() {
        // colours over the whole range, some of them clipped by the change
        let colours: Vec<[u8; 3]> = (0..20_000u32)
            .map(|i| [i * 37 % 256, i * 91 % 256, i * 13 % 251].map(|c| c as u8))
            .collect();
        let brighter = |c: [u8; 3]| c.map(|v| v.saturating_add(20));
        let mut a = Accumulator::default();
        for &c in &colours {
            a.add(c, brighter(c));
        }
        let fit = a.finish();
        let worst = colours
            .iter()
            .map(|&c| {
                let out = fit.apply(c.map(level));
                (0..3)
                    .map(|k| (out[k] * 255.0 - f32::from(brighter(c)[k])).abs())
                    .fold(0.0, f32::max)
            })
            .fold(0.0, f32::max);
        assert!(worst <= 2.0, "{worst} levels");
    }

    // covers: REQ-397
    #[test]
    fn colours_outside_the_pair_follow_their_neighbours_and_no_pair_changes_nothing() {
        assert_eq!(
            Accumulator::new().finish().apply([0.2, 0.4, 0.6]),
            [0.2, 0.4, 0.6]
        );
        let mut a = Accumulator::new();
        a.add([100, 100, 100], [110, 100, 100]);
        let out = a.finish().apply([1.0, 0.0, 0.5]);
        assert!(out[0] == 1.0 && out[1] == 0.0 && (out[2] - 0.5).abs() < 1e-6);
        let mut a = Accumulator::new();
        a.add([100, 100, 100], [100, 120, 100]);
        let out = a.finish().apply([0.0, 0.0, 0.0]);
        assert!((out[1] * 255.0 - 20.0).abs() < 0.1, "{out:?}");
    }
}
