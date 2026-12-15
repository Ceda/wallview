#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tiny_skia::Pixmap;

pub use crate::analog::Sweeper;
use crate::screens::LocalTime;

pub const ANALOG_STEP: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ClockStyle {
    #[default]
    Digits,
    Analog,
}

impl ClockStyle {
    pub const ALL: [ClockStyle; 2] = [ClockStyle::Digits, ClockStyle::Analog];

    pub fn key(self) -> &'static str {
        match self {
            ClockStyle::Digits => "digits",
            ClockStyle::Analog => "analog",
        }
    }

    pub fn name(self, night: bool) -> &'static str {
        match (self, night) {
            (Self::Digits, false) => "clock",
            (Self::Digits, true) => "night clock",
            (Self::Analog, false) => "analog clock",
            (Self::Analog, true) => "night analog clock",
        }
    }

    pub fn from_key(key: &str) -> ClockStyle {
        ClockStyle::ALL.into_iter().find(|style| style.key() == key).unwrap_or_default()
    }

    pub fn start(self, base: Pixmap, time: LocalTime, minute: u64, second: f32) -> Sweeper {
        match self {
            Self::Analog => Sweeper::new(base, time, minute, second),
            Self::Digits => unreachable!("a stationary face has no timer"),
        }
    }

    pub fn next_step(self, now: Instant, previous: Option<Instant>) -> Instant {
        match self {
            Self::Analog => next_sweep(now, previous),
            Self::Digits => unreachable!("a stationary face has no timer"),
        }
    }

    pub fn sweeps(self, night: bool) -> bool {
        self == ClockStyle::Analog && !night
    }
}

fn next_sweep(now: Instant, previous: Option<Instant>) -> Instant {
    (previous.unwrap_or(now) + ANALOG_STEP).max(now)
}

fn aligned(period_ms: u64) -> Instant {
    let now = Instant::now();
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    now + until_step(elapsed, period_ms)
}

fn until_step(elapsed: Duration, period_ms: u64) -> Duration {
    let period = period_ms * 1_000_000;
    Duration::from_nanos(period - (elapsed.as_nanos() % period as u128) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analog_keeps_its_anchor_and_stepped_faces_wake_on_wall_clock_boundaries() {
        let start = Instant::now();
        let ms = Duration::from_millis;
        assert_eq!(ClockStyle::Analog.next_step(start, None), start + ms(50));
        assert_eq!(ClockStyle::Analog.next_step(start + ms(8), Some(start)), start + ms(50));
        assert_eq!(ClockStyle::Analog.next_step(start + ms(68), Some(start)), start + ms(68));
        assert_eq!(until_step(ms(59_999), 1000), ms(1));
        assert_eq!(until_step(ms(60_000) - Duration::from_nanos(1), 1000), Duration::from_nanos(1));
        assert_eq!(until_step(ms(60_000), 1000), ms(1000));
        assert_eq!(until_step(ms(60_012), 1000), ms(988));
        assert_eq!(until_step(ms(12_723), 80), ms(77));
        assert_eq!(until_step(ms(59_999), 80), ms(1));
    }

    #[test]
    fn every_style_is_found_by_its_key() {
        for style in ClockStyle::ALL {
            assert_eq!(ClockStyle::from_key(style.key()), style);
        }
    }

    #[test]
    fn an_unknown_key_is_the_digits() {
        assert_eq!(ClockStyle::from_key("roman"), ClockStyle::Digits);
        assert_eq!(ClockStyle::from_key(""), ClockStyle::Digits);
        assert_eq!(ClockStyle::default(), ClockStyle::Digits);
    }

    #[test]
    fn only_the_analog_day_clock_moves_between_minutes() {
        assert!(ClockStyle::Analog.sweeps(false));
        assert!(!ClockStyle::Analog.sweeps(true));
        assert!(!ClockStyle::Digits.sweeps(false));
        assert!(!ClockStyle::Digits.sweeps(true));
    }
}
