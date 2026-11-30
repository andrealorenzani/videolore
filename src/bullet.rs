// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Reverse bullet time (REQ-378..382): the picture of a 360 clip slows down to a stop on a
//! frame, the camera turns once around while the frame is held, then the time starts again.
//! Pure maths, no I/O.
//!
//! The clip's footage is cut in five parts: normal, slowing (the footage of the initial
//! length, played from normal speed down to zero, so it lasts twice as long), hold (one
//! frame for the rotation duration), speeding up (the footage of the final length, from zero
//! up to normal speed, twice as long) and normal again. The clip grows by
//! initial + rotation + final length.

use crate::time::Micros;
use serde::{Deserialize, Serialize};

/// The initial and final lengths a new effect has.
pub const DEFAULT_RAMP: Micros = Micros(1_000_000);
/// The rotation duration a new effect has.
pub const DEFAULT_TURN: Micros = Micros(4_000_000);
/// Longest initial or final length.
pub const MAX_RAMP: Micros = Micros(10_000_000);
/// Shortest rotation.
pub const MIN_TURN: Micros = Micros(500_000);
/// Longest rotation.
pub const MAX_TURN: Micros = Micros(30_000_000);
/// The lengths are whole tenths of a second.
pub const STEP: Micros = Micros(100_000);
/// A source frame that starts up to this long after the chosen instant still counts as
/// "at the frame" (rounding of times).
const FRAME_SLACK: Micros = Micros(1_000);
/// A full turn, in hundredths of a degree.
const FULL_TURN_CD: i64 = 36_000;

/// How the camera turns around the held frame (REQ-380).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rotation {
    /// A turn to the side: around the vertical axis, to the right.
    #[default]
    Horizontal,
    /// A turn over the top: upwards.
    Vertical,
}

impl Rotation {
    pub const ALL: [Rotation; 2] = [Rotation::Horizontal, Rotation::Vertical];

    pub fn name(self) -> &'static str {
        match self {
            Rotation::Horizontal => "Horizontal",
            Rotation::Vertical => "Vertical",
        }
    }
}

/// Why the effect cannot be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BulletError {
    #[error("initial and final lengths are 0 to 10 s and the rotation 0.5 to 30 s, in 0.1 s steps")]
    Value,
    #[error("the frame must be inside the clip")]
    Frame,
    #[error("the initial length needs more footage than the clip has before the frame")]
    Before,
    #[error("the final length needs more footage than the clip has after the frame")]
    After,
}

/// The Reverse bullet time of a clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bullet {
    /// The frame the time stops on: a time of the SOURCE file.
    pub frame: Micros,
    /// Footage before the frame that is slowed down.
    pub initial: Micros,
    #[serde(default)]
    pub rotation: Rotation,
    /// How long the frame is held while the camera turns.
    pub turn: Micros,
    /// Footage after the frame in which the time speeds up again.
    pub last: Micros,
    /// The effect is kept but not drawn: the clip's file is not a 360 video any more.
    #[serde(skip)]
    pub off: bool,
}

impl Bullet {
    /// A new effect on `frame` with the default lengths.
    pub fn new(frame: Micros) -> Bullet {
        Bullet {
            frame,
            initial: DEFAULT_RAMP,
            rotation: Rotation::Horizontal,
            turn: DEFAULT_TURN,
            last: DEFAULT_RAMP,
            off: false,
        }
    }

    /// Checks the ranges and the 0.1 s steps of the lengths.
    pub fn check_values(&self) -> Result<(), BulletError> {
        let ok = |v: Micros, lo: Micros, hi: Micros| v >= lo && v <= hi && v.0 % STEP.0 == 0;
        if ok(self.initial, Micros::ZERO, MAX_RAMP)
            && ok(self.last, Micros::ZERO, MAX_RAMP)
            && ok(self.turn, MIN_TURN, MAX_TURN)
        {
            Ok(())
        } else {
            Err(BulletError::Value)
        }
    }

    /// Checks that a clip playing the source `[src_in, src_out)` has the footage.
    pub fn check_footage(&self, src_in: Micros, src_out: Micros) -> Result<(), BulletError> {
        if self.frame < src_in || self.frame >= src_out {
            Err(BulletError::Frame)
        } else if self.frame.0.saturating_sub(self.initial.0) < src_in.0 {
            Err(BulletError::Before)
        } else if self.frame.0.saturating_add(self.last.0) > src_out.0 {
            Err(BulletError::After)
        } else {
            Ok(())
        }
    }

    /// Values and footage.
    pub fn check(&self, src_in: Micros, src_out: Micros) -> Result<(), BulletError> {
        self.check_values()?;
        self.check_footage(src_in, src_out)
    }

    /// The time map of a clip that starts at the source time `src_in`.
    pub fn map(&self, src_in: Micros) -> Map {
        Map {
            src_in,
            bullet: *self,
        }
    }
}

/// Source time to clip time and back for a clip with the effect. "Offsets" are counted from
/// the clip's start: a source offset from `src_in`, an output offset on the timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Map {
    pub src_in: Micros,
    pub bullet: Bullet,
}

fn micros(v: f64) -> Micros {
    Micros(v.round() as i64)
}

impl Map {
    /// How much longer the clip is than its footage.
    pub fn extra(&self) -> Micros {
        let b = &self.bullet;
        b.initial + b.turn + b.last
    }

    /// The source offset where the slowing begins.
    fn base(&self) -> Micros {
        self.bullet.frame - self.bullet.initial - self.src_in
    }

    /// The output offsets of the whole effect: from the start of the slowing to the end of
    /// the speeding up.
    pub fn window(&self) -> (Micros, Micros) {
        let b = &self.bullet;
        let start = self.base();
        let len = Micros(2 * b.initial.0) + b.turn + Micros(2 * b.last.0);
        (start, start + len)
    }

    /// The output offsets between which the frame is held and the camera turns.
    pub fn hold(&self) -> (Micros, Micros) {
        let start = self.base() + Micros(2 * self.bullet.initial.0);
        (start, start + self.bullet.turn)
    }

    /// Where the source offset `src` is played (a source time of the held frame gives the
    /// start of the hold).
    pub fn to_out(&self, src: Micros) -> Micros {
        let b = &self.bullet;
        let base = self.base();
        let frame = b.frame - self.src_in;
        let (d, l) = (b.initial.0 as f64, b.last.0 as f64);
        if src <= base {
            src
        } else if src <= frame {
            // speed from 1 to 0 over the footage d: output 2d - 2 sqrt(d (d - u))
            let u = (src - base).0 as f64;
            base + micros(2.0 * d - 2.0 * (d * (d - u).max(0.0)).sqrt())
        } else if src < frame + b.last {
            // speed from 0 to 1 over the footage l: output 2 sqrt(l u)
            let u = (src - frame).0 as f64;
            self.hold().1 + micros(2.0 * (l * u).sqrt())
        } else {
            src + self.extra()
        }
    }

    /// The source offset played at the output offset `out`.
    pub fn to_src(&self, out: Micros) -> Micros {
        let b = &self.bullet;
        let base = self.base();
        let (hold_start, hold_end) = self.hold();
        let (_, end) = self.window();
        let (d, l) = (b.initial.0 as f64, b.last.0 as f64);
        if out <= base {
            out
        } else if out < hold_start {
            let t = (out - base).0 as f64;
            base + micros(t - t * t / (4.0 * d))
        } else if out <= hold_end {
            b.frame - self.src_in
        } else if out < end {
            let t = (out - hold_end).0 as f64;
            b.frame - self.src_in + micros(t * t / (4.0 * l))
        } else {
            out - self.extra()
        }
    }

    /// The camera's turn at the output offset `out`, as (yaw, pitch) in hundredths of a
    /// degree from 0 up to a full turn; zero outside the hold (a full turn is the start).
    pub fn turn_at(&self, out: Micros) -> (i32, i32) {
        let (start, end) = self.hold();
        if out <= start || out >= end {
            return (0, 0);
        }
        let part = (out - start).0 as i128 * i128::from(FULL_TURN_CD);
        let cd = (part / i128::from(self.bullet.turn.0)) as i32;
        match self.bullet.rotation {
            Rotation::Horizontal => (cd, 0),
            Rotation::Vertical => (0, cd),
        }
    }

    /// The `setpts` expression that places the source frames on the clock of a render that
    /// starts at the output offset `skip`. `input_start` is the source time of timestamp 0
    /// of the input. Numbers only, all formatted here. Frames before the first rendered
    /// instant are collapsed on it (the last of them is the picture there).
    pub fn setpts(&self, input_start: Micros, skip: Micros) -> String {
        let b = &self.bullet;
        // source time of a frame
        let s = format!("(T+{})", input_start.ff());
        let from = self.src_in + self.base();
        let frame = b.frame + FRAME_SLACK;
        let after = b.frame + b.last;
        let hold_end = self.hold().1;
        let normal = format!("{s}-{}", self.src_in.ff());
        let slow = format!(
            "{base}+2*{d}-2*sqrt(max(0,{d}*({d}-min({s}-{from},{d}))))",
            base = self.base().ff(),
            d = b.initial.ff(),
            from = from.ff(),
        );
        let fast = format!(
            "{h}+2*sqrt(max(0,{l}*({s}-{f})))",
            h = hold_end.ff(),
            l = b.last.ff(),
            f = b.frame.ff(),
        );
        let late = format!("{normal}+{}", self.extra().ff());
        format!(
            "max(0,if(lt({s},{from}),{normal},if(lt({s},{frame}),{slow},\
             if(lt({s},{after}),{fast},{late})))-{skip})/TB",
            from = from.ff(),
            frame = frame.ff(),
            after = after.ff(),
            skip = skip.ff(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: f64) -> Micros {
        Micros::from_secs_f64(v)
    }

    fn bullet(frame: f64, d: f64, r: f64, l: f64) -> Bullet {
        Bullet {
            initial: s(d),
            turn: s(r),
            last: s(l),
            ..Bullet::new(s(frame))
        }
    }

    // covers: REQ-378
    #[test]
    fn defaults_ranges_and_refusals() {
        let b = Bullet::new(s(5.0));
        assert_eq!(
            (b.initial, b.rotation, b.turn, b.last),
            (s(1.0), Rotation::Horizontal, s(4.0), s(1.0))
        );
        assert_eq!(b.check(Micros::ZERO, s(10.0)), Ok(()));
        for bad in [
            bullet(5.0, 10.1, 4.0, 1.0),
            bullet(5.0, 1.0, 0.4, 1.0),
            bullet(5.0, 1.0, 30.1, 1.0),
            bullet(5.0, 1.0, 4.0, 10.1),
            bullet(5.0, 0.05, 4.0, 1.0),
            bullet(5.0, 1.0, 4.0, -0.1),
        ] {
            assert_eq!(bad.check_values(), Err(BulletError::Value), "{bad:?}");
        }
        // an initial length of 3 s on a frame 2 s into the clip is refused
        let long = bullet(2.0, 3.0, 4.0, 1.0);
        assert_eq!(long.check(Micros::ZERO, s(10.0)), Err(BulletError::Before));
        assert_eq!(
            bullet(9.5, 1.0, 4.0, 1.0).check(Micros::ZERO, s(10.0)),
            Err(BulletError::After)
        );
        assert_eq!(
            bullet(10.0, 0.0, 4.0, 0.0).check(Micros::ZERO, s(10.0)),
            Err(BulletError::Frame)
        );
        assert_eq!(
            bullet(1.0, 0.0, 4.0, 0.0).check(s(2.0), s(10.0)),
            Err(BulletError::Frame)
        );
        assert_eq!(
            bullet(3.0, 3.0, 4.0, 0.0).check(Micros::ZERO, s(10.0)),
            Ok(())
        );
    }

    // covers: REQ-379
    #[test]
    fn the_speed_goes_from_normal_to_zero_and_back_progressively() {
        // clip of the source 1..11 s, frame at 5 s, 2 s of slowing, 4 s turn, 1 s speeding
        let m = bullet(5.0, 2.0, 4.0, 1.0).map(s(1.0));
        assert_eq!(m.extra(), s(7.0));
        // source offsets: slowing 2..4, frame 4, speeding 4..5
        assert_eq!(m.window(), (s(2.0), s(12.0)));
        assert_eq!(m.hold(), (s(6.0), s(10.0)));
        let speed = |at: f64| {
            let h = 0.001;
            (m.to_src(s(at + h)) - m.to_src(s(at - h))).as_secs_f64() / (2.0 * h)
        };
        assert!((speed(1.0) - 1.0).abs() < 0.01, "normal before");
        assert!((speed(2.01) - 1.0).abs() < 0.01, "starts at normal speed");
        assert!((speed(4.0) - 0.5).abs() < 0.01, "half way: half speed");
        assert!(speed(5.99) < 0.01, "stopped at the frame");
        assert_eq!(speed(8.0), 0.0);
        assert!(speed(10.01) < 0.01, "starts from zero");
        assert!((speed(11.0) - 0.5).abs() < 0.01);
        assert!((speed(11.99) - 1.0).abs() < 0.01, "back to normal");
        assert!((speed(13.0) - 1.0).abs() < 0.01);
        // strictly progressive: the speed only falls during the slowing
        let mut last = f64::MAX;
        for k in 1..39 {
            let v = speed(2.0 + f64::from(k) * 0.1);
            assert!(v < last, "{k}");
            last = v;
        }
        assert_eq!(m.to_src(s(6.0)), s(4.0));
        assert_eq!(m.to_src(s(9.0)), s(4.0));
        assert_eq!(m.to_out(s(4.0)), s(6.0), "the frame starts the hold");
        assert_eq!(m.to_out(s(10.0)), s(17.0), "the end ripples by the extra");
        // the maps are inverse of each other outside the hold
        for v in [0.0, 1.5, 2.0, 2.4, 3.9, 4.2, 4.99, 5.0, 8.0] {
            let out = m.to_out(s(v));
            assert!((m.to_src(out) - s(v)).0.abs() <= 3, "{v}");
        }
    }

    // covers: REQ-379
    #[test]
    fn zero_ramps_cut_straight_to_the_hold() {
        let m = bullet(2.0, 0.0, 1.0, 0.0).map(Micros::ZERO);
        assert_eq!(m.extra(), s(1.0));
        assert_eq!(m.window(), (s(2.0), s(3.0)));
        assert_eq!(m.to_out(s(2.0)), s(2.0));
        assert_eq!(m.to_out(s(2.5)), s(3.5));
        assert_eq!(m.to_src(s(2.0)), s(2.0));
        assert_eq!(m.to_src(s(2.5)), s(2.0));
        assert_eq!(m.to_src(s(3.5)), s(2.5));
    }

    // covers: REQ-380
    #[test]
    fn the_turn_is_one_full_rotation_during_the_hold() {
        let mut b = bullet(5.0, 1.0, 4.0, 1.0);
        let m = b.map(Micros::ZERO);
        let (start, end) = m.hold();
        assert_eq!(m.turn_at(start), (0, 0));
        assert_eq!(m.turn_at(start + s(1.0)), (9000, 0), "a quarter: yaw 90");
        assert_eq!(m.turn_at(start + s(2.0)), (18000, 0));
        assert_eq!(m.turn_at(start + s(3.0)), (27000, 0));
        assert!(
            m.turn_at(end - Micros(100)).0 > 35_900,
            "ends at a full turn"
        );
        assert_eq!(m.turn_at(end), (0, 0), "which is the start view");
        assert_eq!(m.turn_at(Micros::ZERO), (0, 0));
        b.rotation = Rotation::Vertical;
        let m = b.map(Micros::ZERO);
        assert_eq!(m.turn_at(start + s(1.0)), (0, 9000), "up and over the top");
        assert_eq!(Rotation::Vertical.name(), "Vertical");
    }

    // covers: REQ-379
    #[test]
    fn the_expression_holds_numbers_only() {
        let m = bullet(5.0, 1.0, 4.0, 1.0).map(s(1.0));
        let e = m.setpts(s(1.0), s(0.5));
        assert!(e.starts_with("max(0,if(lt((T+1.000000),4.000000)"), "{e}");
        assert!(e.ends_with("-0.500000)/TB"), "{e}");
        assert!(e.chars().all(|c| !"'\";[]".contains(c)), "{e}");
    }
}
