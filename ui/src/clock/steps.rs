use tiny_skia::Pixmap;

use super::{beam, ripple, trace, Centre, ClockStyle};
use crate::analog::{self, restore, swizzle, BUFFERS};
use crate::damage::Damage;
use crate::screens::{pixel_shift, LocalTime};
use crate::voice_render::Area;

pub enum Sweeper {
    Analog(analog::Sweeper),
    Stepped(Steps),
}

pub struct Steps {
    style: ClockStyle,
    centre: Centre,
    minute: u64,
    base: Pixmap,
    live: Pixmap,
    shown: usize,
    drawn: [Option<usize>; BUFFERS],
}

fn phase(style: ClockStyle, second: f32) -> usize {
    match style {
        ClockStyle::Trace | ClockStyle::Ripple => second as usize % 60,
        ClockStyle::Beam => (second * 1000.0).round() as usize / beam::STEP_MS as usize % beam::STEPS,
        _ => unreachable!("a stationary face has no steps"),
    }
}

fn damage(style: ClockStyle, centre: Centre, old: usize, new: usize) -> Damage {
    match style {
        ClockStyle::Ripple => ripple::pivot(centre).into(),
        ClockStyle::Trace => trace::damage(centre, old, new),
        ClockStyle::Beam => beam::damage(centre, old, new),
        _ => unreachable!("a stationary face has no steps"),
    }
}

fn draw(style: ClockStyle, live: &mut Pixmap, centre: Centre, phase: usize, damage: &Damage) {
    match style {
        ClockStyle::Ripple => ripple::seconds(live, centre, phase),
        ClockStyle::Trace => trace::ticks(live, centre, phase, damage),
        ClockStyle::Beam => beam::light(live, centre, phase, damage),
        _ => unreachable!("a stationary face has no steps"),
    }
}

pub(super) fn initial(style: ClockStyle, live: &mut Pixmap, centre: Centre, second: f32) -> usize {
    let step = phase(style, second);
    draw(style, live, centre, step, &Area::WHOLE.into());
    step
}

impl Sweeper {
    pub(super) fn stepped(style: ClockStyle, base: Pixmap, time: LocalTime, minute: u64, second: f32) -> Self {
        let (x, y) = pixel_shift(time);
        let centre = (240 + x, 240 + y);
        let mut live = base.clone();
        let shown = initial(style, &mut live, centre, second);
        Self::Stepped(Steps { style, centre, minute, base, live, shown, drawn: [None; BUFFERS] })
    }

    pub fn live(&self) -> &Pixmap {
        match self {
            Self::Analog(a) => a.live(),
            Self::Stepped(s) => &s.live,
        }
    }

    pub fn minute(&self) -> u64 {
        match self {
            Self::Analog(a) => a.minute(),
            Self::Stepped(s) => s.minute,
        }
    }

    pub fn forget_buffers(&mut self) {
        match self {
            Self::Analog(a) => a.forget_buffers(),
            Self::Stepped(s) => s.drawn = [None; BUFFERS],
        }
    }

    pub fn frame(&mut self, second: f32) -> &Pixmap {
        match self {
            Self::Analog(a) => a.frame(second),
            Self::Stepped(s) => {
                s.advance(phase(s.style, second));
                &s.live
            }
        }
    }

    pub fn into_live(self) -> Pixmap {
        match self {
            Self::Analog(a) => a.into_live(),
            Self::Stepped(s) => s.live,
        }
    }

    pub fn paint(&mut self, index: usize, target: &mut [u8], second: f32) -> Damage {
        match self {
            Self::Analog(a) => a.paint(index, target, second).into(),
            Self::Stepped(s) => {
                let step = phase(s.style, second);
                let before = s.shown;
                let changed = s.advance(step);
                match s.drawn[index] {
                    None => swizzle(s.live.data(), target, Area::WHOLE),
                    Some(old) if old == before => s.copy(target, &changed),
                    Some(old) => s.copy(target, &damage(s.style, s.centre, old, step)),
                }
                s.drawn[index] = Some(step);
                changed
            }
        }
    }
}

impl Steps {
    fn copy(&self, target: &mut [u8], damage: &Damage) {
        for area in damage.areas() {
            swizzle(self.live.data(), target, area);
        }
    }

    fn advance(&mut self, step: usize) -> Damage {
        if self.shown == step {
            return Damage::empty();
        }
        let changed = damage(self.style, self.centre, self.shown, step);
        for area in changed.areas() {
            restore(self.base.data(), self.live.data_mut(), area);
        }
        draw(self.style, &mut self.live, self.centre, step, &changed);
        self.shown = step;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::{rgb, SIZE};
    use crate::voice_render::{BUFFER_BYTES, SIDE};

    fn base(style: ClockStyle) -> Pixmap {
        let mut base = Pixmap::new(SIZE, SIZE).unwrap();
        if style != ClockStyle::Beam {
            base.fill(rgb(0x061A3C));
        }
        for pixel in base.data_mut().as_chunks_mut::<4>().0.iter_mut().step_by(113) {
            *pixel = if style == ClockStyle::Beam { [87, 92, 123, 140] } else { [252, 253, 254, 255] };
        }
        base
    }

    fn check(style: ClockStyle, time: LocalTime, seconds: &[f32]) {
        let base = base(style);
        let (x, y) = pixel_shift(time);
        let centre = (240 + x, 240 + y);
        let mut sweeper = style.start(base.clone(), time, 42, seconds[0]);
        assert_eq!(sweeper.minute(), 42);
        let mut buffers: [Vec<u8>; BUFFERS] = std::array::from_fn(|_| vec![0; BUFFER_BYTES]);
        let mut display = vec![0; BUFFER_BYTES];
        swizzle(sweeper.live().data(), &mut display, Area::WHOLE);
        let mut expected = vec![0; BUFFER_BYTES];
        for (frame, &second) in seconds.iter().enumerate() {
            if frame == 5 {
                sweeper.forget_buffers();
                buffers.iter_mut().for_each(|b| b.fill(42));
            }
            let index = usize::from(frame % 3 == 1);
            let target = &mut buffers[index];
            let damage = sweeper.paint(index, target, second);
            for area in damage.areas() {
                restore(target, &mut display, area);
            }
            let mut fresh = base.clone();
            initial(style, &mut fresh, centre, second);
            assert!(fresh.data().as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
            swizzle(fresh.data(), &mut expected, Area::WHOLE);
            for (name, bytes) in [("buffer", &*target), ("display", &display)] {
                if let Some(i) = bytes.iter().zip(&expected).position(|(a, b)| a != b) {
                    panic!("{style:?} {name} differs at {} x {} after {second}s", i / 4 % SIDE, i / 4 / SIDE);
                }
            }
        }
        let mut fresh = base.clone();
        initial(style, &mut fresh, centre, 12.0);
        assert!(sweeper.frame(12.0).data() == fresh.data());
        assert!(sweeper.into_live().data() == fresh.data());
    }

    #[test]
    fn beam_matches_fresh_frames_at_edges_corners_and_rollover() {
        let seconds = [0.0, 0.08, 0.16, 5.92, 6.0, 7.52, 14.96, 15.04, 22.56, 30.0, 37.52, 45.0, 52.56, 59.92, 0.0, 0.08];
        for (hour, minute) in [(23, 59), (0, 0), (0, 16)] {
            let time = LocalTime { hour, minute, weekday: 0, month: 0, day: 1, second: None };
            check(ClockStyle::Beam, time, &seconds);
        }
    }

    #[test]
    fn trace_matches_a_fresh_frame_after_skips_and_at_each_corner() {
        let time = LocalTime { hour: 23, minute: 59, weekday: 0, month: 0, day: 1, second: None };
        check(ClockStyle::Trace, time, &[0.0, 1.0, 2.0, 14.0, 15.0, 16.0, 29.0, 30.0, 44.0, 45.0, 59.0, 0.0, 1.0, 35.0, 3.0]);
    }

    #[test]
    fn ripple_restores_the_pivot_even_if_a_buffer_skips_several_seconds() {
        let time = LocalTime { hour: 3, minute: 16, weekday: 0, month: 0, day: 1, second: None };
        check(ClockStyle::Ripple, time, &[0.0, 1.0, 2.0, 3.0, 15.0, 30.0, 44.0, 45.0, 59.0, 0.0, 1.0, 35.0, 3.0]);
    }

    #[test]
    fn beam_uses_every_eighty_millisecond_boundary() {
        for step in 0..beam::STEPS {
            let ms = (step * 80) as f32;
            assert_eq!(phase(ClockStyle::Beam, ms / 1_000.0), step);
            assert_eq!(phase(ClockStyle::Beam, (ms + 79.0) / 1_000.0), step);
        }
    }
}
