#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tiny_skia::{FillRule, Paint, Pixmap, Stroke, Transform};

mod beam;
mod steps;

pub use steps::Sweeper;

use crate::analog;
use crate::paint::{rgb, Canvas};
use crate::screens::{pixel_shift, LocalTime, View};
use crate::text::Style;
use crate::{svgpath, voice_screen};

pub const ANALOG_STEP: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ClockStyle {
    #[default]
    Digits,
    Analog,
    Beam,
}

impl ClockStyle {
    pub const ALL: [ClockStyle; 3] = [ClockStyle::Digits, ClockStyle::Analog, ClockStyle::Beam];

    pub fn key(self) -> &'static str {
        match self {
            ClockStyle::Digits => "digits",
            ClockStyle::Analog => "analog",
            ClockStyle::Beam => "beam",
        }
    }

    pub fn name(self, night: bool) -> &'static str {
        match (self, night) {
            (Self::Digits, false) => "clock",
            (Self::Digits, true) => "night clock",
            (Self::Analog, false) => "analog clock",
            (Self::Analog, true) => "night analog clock",
            (Self::Beam, false) => "beam clock",
            (Self::Beam, true) => "night beam clock",
        }
    }

    pub fn from_key(key: &str) -> ClockStyle {
        ClockStyle::ALL.into_iter().find(|style| style.key() == key).unwrap_or_default()
    }

    pub fn start(self, base: Pixmap, time: LocalTime, minute: u64, second: f32) -> Sweeper {
        match self {
            Self::Analog => Sweeper::Analog(analog::Sweeper::new(base, time, minute, second)),
            Self::Beam => Sweeper::stepped(self, base, time, minute, second),
            Self::Digits => unreachable!("a stationary face has no timer"),
        }
    }

    pub fn next_step(self, now: Instant, previous: Option<Instant>) -> Instant {
        match self {
            Self::Analog => next_sweep(now, previous),
            Self::Beam => aligned(beam::STEP_MS),
            Self::Digits => unreachable!("a stationary face has no timer"),
        }
    }

    pub fn sweeps(self, night: bool) -> bool {
        !night && matches!(self, Self::Analog | Self::Beam)
    }
}

pub fn draw(canvas: &mut Canvas, view: &View, style: ClockStyle, night: bool) {
    let Some(time) = view.time else {
        return;
    };
    let (x, y) = pixel_shift(time);
    canvas.shift(x, y);
    let centre = (240 + x, 240 + y);
    match style {
        ClockStyle::Beam => beam::dial(canvas, time, centre, night),
        _ => unreachable!("the face has its own drawing function"),
    }
    canvas.shift(0, 0);
    voice_screen::badge_over_clock(canvas, view.overlay, night);
    if let Some(second) = time.second.filter(|_| style.sweeps(night)) {
        steps::initial(style, &mut canvas.pixmap, centre, second as f32);
    }
}

type Centre = (i32, i32);

fn solid(color: u32) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(rgb(color));
    paint
}

fn label(canvas: &mut Canvas, text: &str, style: &Style, x: f32, y: f32, color: u32) {
    if let Some(ink) = canvas.fonts.ink_box(text, style) {
        canvas.pixel_text(text, style, x - ink.left - ink.width() / 2.0, y - ink.top - ink.height() / 2.0, rgb(color));
    }
}

fn hand(pixmap: &mut Pixmap, centre: Centre, degrees: f32, data: &str, color: u32, edge: Option<(u32, f32)>) {
    let path = svgpath::parse(data).expect("a clock hand");
    let transform = Transform::from_translate(centre.0 as f32, centre.1 as f32).pre_rotate(degrees);
    if let Some((outline, width)) = edge {
        pixmap.stroke_path(&path, &solid(outline), &Stroke { width, ..Stroke::default() }, transform, None);
    }
    pixmap.fill_path(&path, &solid(color), FillRule::Winding, transform, None);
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
    fn motion_is_day_only() {
        assert!(ClockStyle::Analog.sweeps(false));
        assert!(!ClockStyle::Analog.sweeps(true));
        assert!(!ClockStyle::Digits.sweeps(false));
        assert!(!ClockStyle::Digits.sweeps(true));
        assert!(ClockStyle::Beam.sweeps(false));
        assert!(ClockStyle::ALL.iter().all(|style| !style.sweeps(true)));
    }
}
