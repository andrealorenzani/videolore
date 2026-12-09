// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The timer on the picture (4.1.0, REQ-406 to REQ-408, ADR-312): what it shows at a time.
//! A timer is a text item whose text changes once a second: a countdown from a set time, or
//! a time that grows from `00:00`. Pure: numbers in, labels and pieces out. The labels are
//! digits and one colon only, so they need no escaping anywhere.

use crate::time::Micros;
use serde::{Deserialize, Serialize};

/// Longest a timer item lasts: one subtitle event a second, so at most 7200 per timer.
pub const MAX_LEN: Micros = Micros(7_200_000_000);
/// Largest time a countdown can be set to: 999:59.
pub const MAX_SET: u32 = 999 * 60 + 59;
/// The time a new countdown is set to.
pub const DEFAULT_SET: u32 = 10;
/// How long the fade at zero takes.
pub const ZERO_FADE: Micros = Micros(1_000_000);
/// The message of a timer longer than [`MAX_LEN`].
pub const TOO_LONG: &str = "A timer lasts at most 2 hours";

const SECOND: i64 = 1_000_000;

/// Which way the timer runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimerMode {
    /// From the set time down to `00:00`.
    #[default]
    Countdown,
    /// From `00:00` at the item's start upwards.
    Growing,
}

impl TimerMode {
    pub const ALL: [TimerMode; 2] = [TimerMode::Countdown, TimerMode::Growing];

    pub fn name(self) -> &'static str {
        match self {
            TimerMode::Countdown => "Countdown",
            TimerMode::Growing => "Growing",
        }
    }
}

/// The settings of a timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TimerSpec {
    #[serde(default)]
    pub mode: TimerMode,
    /// The time a countdown starts from, in seconds.
    #[serde(default)]
    pub set_secs: u32,
    /// A countdown fades out when it reaches `00:00` (REQ-408).
    #[serde(default)]
    pub fade_out_at_zero: bool,
}

impl Default for TimerSpec {
    fn default() -> TimerSpec {
        TimerSpec {
            mode: TimerMode::Countdown,
            set_secs: DEFAULT_SET,
            fade_out_at_zero: false,
        }
    }
}

/// `mm:ss`; the minutes do not wrap at 60 and there are no hours (REQ-407).
pub fn label(secs: u64) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

/// The seconds of a typed `mm:ss` (or plain seconds), within [`MAX_SET`]; `None` otherwise.
pub fn parse(typed: &str) -> Option<u32> {
    let digits = |s: &str| {
        (!s.is_empty() && s.len() <= 6 && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    let typed = typed.trim();
    let total = match typed.split_once(':') {
        Some((m, s)) => {
            let (m, s) = (digits(m)?, digits(s)?);
            if s >= 60 {
                return None;
            }
            m.checked_mul(60)?.checked_add(s)?
        }
        None => digits(typed)?,
    };
    (total <= MAX_SET).then_some(total)
}

impl TimerSpec {
    /// The seconds shown `t` after the item's start.
    pub fn seconds_at(self, t: Micros) -> u64 {
        let passed = (t.0.max(0) / SECOND) as u64;
        match self.mode {
            TimerMode::Countdown => u64::from(self.set_secs).saturating_sub(passed),
            TimerMode::Growing => passed,
        }
    }

    /// The longest label a timer of length `ttl` shows: the box is fitted to it, so that the
    /// size does not change while the timer runs.
    pub fn widest(self, ttl: Micros) -> String {
        match self.mode {
            TimerMode::Countdown => label(u64::from(self.set_secs)),
            TimerMode::Growing => label(self.seconds_at(Micros((ttl.0 - 1).max(0)))),
        }
    }

    /// When a countdown with the fade reaches `00:00`.
    fn fade_from(self) -> Option<Micros> {
        (self.mode == TimerMode::Countdown && self.fade_out_at_zero)
            .then(|| Micros(i64::from(self.set_secs) * SECOND))
    }

    /// How visible the timer is `t` after its start: 1, then the fade at zero.
    pub fn alpha_at(self, t: Micros) -> f64 {
        match self.fade_from() {
            Some(z) if t > z => (1.0 - (t - z).0 as f64 / ZERO_FADE.0 as f64).max(0.0),
            _ => 1.0,
        }
    }

    /// The pieces of a timer of length `ttl`, relative to its start: one per second, each
    /// with the label it shows. A countdown that stays at `00:00` is one piece to the end;
    /// one that fades has the one-second fade piece and nothing after it.
    pub fn pieces(self, ttl: Micros) -> Vec<Piece> {
        let end = ttl.0.clamp(0, MAX_LEN.0);
        let zero =
            (self.mode == TimerMode::Countdown).then(|| i64::from(self.set_secs).max(0) * SECOND);
        let mut out = Vec::new();
        let mut at = 0i64;
        while at < end {
            let fading = self.fade_from().is_some_and(|z| z.0 == at);
            let to = if zero == Some(at) && !fading {
                end
            } else {
                (at + SECOND).min(end)
            };
            out.push(Piece {
                from: Micros(at),
                to: Micros(to),
                label: label(self.seconds_at(Micros(at))),
                fading,
            });
            if fading {
                break;
            }
            at = to;
        }
        out
    }

    /// How many pieces [`Self::pieces`] gives, without building them.
    pub fn piece_count(self, ttl: Micros) -> usize {
        let end = ttl.0.clamp(0, MAX_LEN.0);
        let seconds = (end / SECOND + i64::from(end % SECOND != 0)) as usize;
        match self.mode {
            TimerMode::Countdown => seconds.min(self.set_secs as usize + 1),
            TimerMode::Growing => seconds,
        }
    }
}

/// One stretch of a timer that shows the same label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub from: Micros,
    pub to: Micros,
    pub label: String,
    /// The piece fades away over [`ZERO_FADE`].
    pub fading: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: i64) -> Micros {
        Micros(s * SECOND)
    }

    // covers: REQ-407
    #[test]
    fn minutes_do_not_wrap_and_the_countdown_and_growing_times_follow_the_seconds() {
        assert_eq!(label(75 * 60), "75:00");
        assert_eq!(label(0), "00:00");
        let down = TimerSpec {
            mode: TimerMode::Countdown,
            set_secs: 90,
            fade_out_at_zero: false,
        };
        assert_eq!(label(down.seconds_at(Micros::ZERO)), "01:30");
        assert_eq!(label(down.seconds_at(Micros(999_999))), "01:30");
        assert_eq!(label(down.seconds_at(secs(1))), "01:29");
        assert_eq!(label(down.seconds_at(secs(500))), "00:00");
        let up = TimerSpec {
            mode: TimerMode::Growing,
            ..down
        };
        assert_eq!(label(up.seconds_at(secs(5))), "00:05");
        assert_eq!(up.widest(secs(3)), "00:02");
        assert_eq!(up.widest(MAX_LEN), "119:59");
        assert_eq!(down.widest(secs(3)), "01:30");
    }

    // covers: REQ-407, REQ-408
    #[test]
    fn pieces_are_one_a_second_and_the_fade_hides_the_timer_after_zero() {
        let stays = TimerSpec {
            mode: TimerMode::Countdown,
            set_secs: 2,
            fade_out_at_zero: false,
        };
        let p = stays.pieces(Micros(5_500_000));
        let shown: Vec<(i64, i64, &str, bool)> = p
            .iter()
            .map(|p| (p.from.0, p.to.0, p.label.as_str(), p.fading))
            .collect();
        assert_eq!(
            shown,
            [
                (0, 1_000_000, "00:02", false),
                (1_000_000, 2_000_000, "00:01", false),
                (2_000_000, 5_500_000, "00:00", false),
            ]
        );
        assert_eq!(stays.piece_count(Micros(5_500_000)), 3);
        assert_eq!(stays.alpha_at(secs(4)), 1.0);
        let fades = TimerSpec {
            fade_out_at_zero: true,
            ..stays
        };
        let p = fades.pieces(secs(10));
        assert_eq!(p.len(), 3);
        assert_eq!((p[2].from, p[2].to, p[2].fading), (secs(2), secs(3), true));
        assert_eq!(fades.alpha_at(Micros(2_500_000)), 0.5);
        assert_eq!(fades.alpha_at(secs(3)), 0.0);
        // the longest timer is bounded, one event a second
        let up = TimerSpec {
            mode: TimerMode::Growing,
            set_secs: 0,
            fade_out_at_zero: true,
        };
        assert_eq!(up.pieces(MAX_LEN).len(), 7200);
        assert_eq!(up.piece_count(MAX_LEN), 7200);
        assert_eq!(up.pieces(Micros(i64::MAX)).len(), 7200);
        // a countdown set to zero is at zero from the start
        let zero = TimerSpec {
            set_secs: 0,
            ..stays
        };
        assert_eq!(zero.pieces(secs(3)).len(), 1);
        assert_eq!(zero.piece_count(secs(3)), 1);
    }

    // covers: REQ-407
    #[test]
    fn the_set_time_is_typed_as_minutes_and_seconds() {
        assert_eq!(parse("01:30"), Some(90));
        assert_eq!(parse(" 75:00 "), Some(4500));
        assert_eq!(parse("42"), Some(42));
        assert_eq!(parse("999:59"), Some(MAX_SET));
        for bad in [
            "",
            ":",
            "1:60",
            "-1",
            "1:2:3",
            "1000:00",
            "a:00",
            "9999999:00",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
