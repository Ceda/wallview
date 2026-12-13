use std::time::{Duration, Instant};

pub const HOLD: Duration = Duration::from_millis(50);
pub const SHOW: Duration = Duration::from_millis(400);
pub const FADE: Duration = Duration::from_millis(350);
pub const FRAME: Duration = Duration::from_micros(16_667);
pub const GUARD: Duration = Duration::from_secs(1);
pub const LEVELS: usize = 32;

pub fn level_alpha(level: usize) -> u8 {
    (255 - 255 * level.min(LEVELS - 1) / (LEVELS - 1)) as u8
}

pub fn nearest_level(alpha: u8) -> usize {
    ((255 - alpha as usize) * (LEVELS - 1) + 127) / 255
}

pub fn black_alpha(alpha: u8) -> u8 {
    level_alpha(nearest_level(alpha))
}

pub fn premultiply(rgba: &[u8], alpha: u8, bgra: &mut [u8]) {
    let scale = |channel: u8| ((channel as u32 * alpha as u32 + 127) / 255) as u8;
    for (source, target) in rgba.as_chunks::<4>().0.iter().zip(bgra.as_chunks_mut::<4>().0) {
        *target = [scale(source[2]), scale(source[1]), scale(source[0]), alpha];
    }
}

fn eased(progress: f32) -> f32 {
    let progress = progress.clamp(0.0, 1.0);
    progress * progress * (3.0 - 2.0 * progress)
}

fn progress_at_frame_end(elapsed: Duration, length: Duration) -> f32 {
    let frame_end = (FRAME * (elapsed.as_nanos() / FRAME.as_nanos() + 1) as u32).min(length);
    frame_end.as_secs_f32() / length.as_secs_f32()
}

fn until_next_frame(elapsed: Duration, length: Duration) -> Duration {
    let into_frame = Duration::from_nanos((elapsed.as_nanos() % FRAME.as_nanos()) as u64);
    (FRAME - into_frame).min(length - elapsed)
}

fn between(from: u8, to: u8, progress: f32) -> u8 {
    (from as f32 + (to as f32 - from as f32) * eased(progress)).round() as u8
}

#[derive(Clone, Copy, Debug)]
pub struct Show {
    started: Instant,
    from: u8,
}

impl Show {
    pub fn start(now: Instant, from: u8) -> Show {
        Show { started: now, from }
    }

    pub fn alpha(&self, now: Instant) -> Option<u8> {
        let elapsed = now.saturating_duration_since(self.started);
        (elapsed < SHOW).then(|| between(self.from, 255, progress_at_frame_end(elapsed, SHOW)))
    }

    pub fn next_change(&self, now: Instant) -> Option<Duration> {
        let elapsed = now.saturating_duration_since(self.started);
        (elapsed < SHOW).then(|| until_next_frame(elapsed, SHOW))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Hide {
    started: Instant,
    black: bool,
    from: u8,
}

impl Hide {
    pub fn start(now: Instant, black: bool, from: u8) -> Hide {
        Hide { started: now, black, from }
    }

    pub fn alpha(&self, now: Instant) -> Option<u8> {
        let elapsed = now.saturating_duration_since(self.started);
        let Some(fading) = elapsed.checked_sub(HOLD) else {
            return Some(self.from);
        };
        if fading >= FADE {
            return None;
        }
        let alpha = between(self.from, 0, progress_at_frame_end(fading, FADE));
        Some(if self.black { black_alpha(alpha) } else { alpha })
    }

    pub fn phase(&self, now: Instant) -> &'static str {
        let elapsed = now.saturating_duration_since(self.started);
        if elapsed < HOLD {
            "hold"
        } else if elapsed < HOLD + FADE {
            "fade"
        } else {
            "guard"
        }
    }

    pub fn guarding(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started) < GUARD
    }

    pub fn next_change(&self, now: Instant) -> Option<Duration> {
        let elapsed = now.saturating_duration_since(self.started);
        match elapsed.checked_sub(HOLD) {
            None => Some(HOLD - elapsed),
            Some(fading) if fading >= FADE => GUARD.checked_sub(elapsed).filter(|left| !left.is_zero()),
            Some(fading) => Some(until_next_frame(fading, FADE)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_the_frame_then_eases_in_and_out_and_ends_after_the_fade() {
        let start = Instant::now();
        let hide = Hide::start(start, false, 255);
        let at = |milliseconds: u64| hide.alpha(start + Duration::from_millis(milliseconds));
        assert_eq!(at(0), Some(255));
        assert_eq!(at(49), Some(255));
        assert!(at(50).unwrap() > 250, "{:?}", at(50));
        assert!(at(225).unwrap().abs_diff(128) < 12, "{:?}", at(225));
        assert_eq!(at(117), at(120));
        assert_eq!(at(399), Some(0));
        assert_eq!(at(400), None);
        let alphas: Vec<u8> = (50..400).map(|milliseconds| at(milliseconds).unwrap()).collect();
        assert!(alphas.windows(2).all(|pair| pair[0] >= pair[1]), "{alphas:?}");
        let steps: Vec<u8> = alphas.windows(2).map(|pair| pair[0] - pair[1]).collect();
        assert!(steps.iter().all(|step| *step <= 20), "{steps:?}");
    }

    #[test]
    fn a_hide_starts_from_the_alpha_a_show_had_reached() {
        let start = Instant::now();
        let hide = Hide::start(start, false, 100);
        assert_eq!(hide.alpha(start), Some(100));
        assert!(hide.alpha(start + HOLD + FADE / 2).unwrap().abs_diff(50) <= 6);
        assert_eq!(hide.alpha(start + HOLD + FADE - Duration::from_millis(1)), Some(0));
    }

    #[test]
    fn a_show_eases_from_its_start_to_opaque_once_a_frame() {
        let start = Instant::now();
        let show = Show::start(start, 0);
        assert_eq!(show.next_change(start), Some(FRAME));
        let mut now = start;
        let mut alphas = Vec::new();
        while let Some(alpha) = show.alpha(now) {
            alphas.push(alpha);
            now += show.next_change(now).unwrap();
        }
        assert_eq!(now.duration_since(start), SHOW);
        assert_eq!(alphas.len(), SHOW.as_nanos().div_ceil(FRAME.as_nanos()) as usize);
        assert_eq!(*alphas.last().unwrap(), 255);
        assert!(alphas[0] < 5, "{alphas:?}");
        assert!(alphas.windows(2).all(|pair| pair[0] <= pair[1]), "{alphas:?}");
        assert!(alphas.windows(2).all(|pair| pair[1] - pair[0] <= 17), "{alphas:?}");
        assert_eq!(show.next_change(now), None);
        let resumed = Show::start(start, 200);
        assert!(resumed.alpha(start).unwrap() >= 200);
    }

    #[test]
    fn steps_once_a_frame_from_the_end_of_the_hold() {
        let start = Instant::now();
        let hide = Hide::start(start, false, 255);
        assert_eq!(hide.next_change(start), Some(HOLD));
        assert_eq!(hide.next_change(start + Duration::from_millis(30)), Some(Duration::from_millis(20)));
        assert_eq!(hide.next_change(start + HOLD), Some(FRAME));
        let mut now = start;
        let mut steps = 0;
        while hide.alpha(now).is_some() {
            steps += 1;
            now += hide.next_change(now).unwrap();
        }
        assert_eq!(now.duration_since(start), HOLD + FADE);
        assert_eq!(steps, 1 + FADE.as_nanos().div_ceil(FRAME.as_nanos()) as usize);
        assert_eq!(hide.next_change(now), Some(GUARD - HOLD - FADE));
        assert_eq!(hide.next_change(start + GUARD), None);
    }

    #[test]
    fn guards_for_a_second_from_the_start() {
        let start = Instant::now();
        let hide = Hide::start(start, false, 255);
        assert!(hide.guarding(start));
        assert!(hide.guarding(start + HOLD + FADE));
        assert!(hide.guarding(start + GUARD - Duration::from_millis(1)));
        assert!(!hide.guarding(start + GUARD));
        assert_eq!(hide.phase(start + Duration::from_millis(49)), "hold");
        assert_eq!(hide.phase(start + HOLD), "fade");
        assert_eq!(hide.phase(start + HOLD + FADE), "guard");
    }

    #[test]
    fn the_black_levels_cover_every_alpha_closely() {
        assert_eq!(level_alpha(0), 255);
        assert_eq!(level_alpha(LEVELS - 1), 0);
        let alphas: Vec<u8> = (0..LEVELS).map(level_alpha).collect();
        assert!(alphas.windows(2).all(|pair| pair[0] > pair[1]), "{alphas:?}");
        for alpha in 0..=255u8 {
            let shown = level_alpha(nearest_level(alpha));
            assert!(shown.abs_diff(alpha) <= 5, "{alpha} shown as {shown}");
        }
        assert_eq!(nearest_level(255), 0);
    }

    #[test]
    fn black_fades_through_its_levels_and_reaches_zero_once() {
        let start = Instant::now();
        let hide = Hide::start(start, true, 255);
        let mut now = start;
        let mut alphas = Vec::new();
        while let Some(alpha) = hide.alpha(now) {
            if alphas.last() != Some(&alpha) {
                alphas.push(alpha);
            }
            now += hide.next_change(now).unwrap();
        }
        assert_eq!(alphas.first(), Some(&255));
        assert_eq!(alphas.last(), Some(&0));
        assert!(alphas.windows(2).all(|pair| pair[0] > pair[1]), "{alphas:?}");
        assert!(alphas.len() > 15, "{alphas:?}");
        assert!(alphas.iter().all(|alpha| level_alpha(nearest_level(*alpha)) == *alpha));
    }

    #[test]
    fn premultiplies_into_bgra() {
        let rgba = [200, 100, 50, 255, 255, 255, 255, 255];
        let mut bgra = [0; 8];
        premultiply(&rgba, 255, &mut bgra);
        assert_eq!(bgra, [50, 100, 200, 255, 255, 255, 255, 255]);
        premultiply(&rgba, 128, &mut bgra);
        assert_eq!(bgra, [25, 50, 100, 128, 128, 128, 128, 128]);
        premultiply(&rgba, 0, &mut bgra);
        assert_eq!(bgra, [0; 8]);
    }
}
