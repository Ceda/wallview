use super::{age, mix, wire_to_level, LEVEL_BLOCK, LEVEL_OUT};

#[derive(Debug, Default)]
pub(super) struct Envelope {
    peak: f32,
    block: Option<u64>,
    value: f32,
}

impl Envelope {
    pub fn sample(&mut self, input: Option<(u64, u8)>) -> f32 {
        let Some((at, raw)) = input else { return 0.0 };
        if self.block != Some(at) {
            let elapsed = at.saturating_sub(self.block.unwrap_or(at));
            let x = wire_to_level(raw, LEVEL_OUT);
            self.peak = x.max(self.peak * 0.976_f32.powf(elapsed as f32 / LEVEL_BLOCK as f32));
            self.value = (0.86 * x / self.peak.max(0.14)).min(1.0);
            self.block = Some(at);
        }
        self.value
    }
}

#[derive(Debug)]
pub(super) struct Rhythm {
    pub level: f32,
    pub base: f32,
    pub voiced: bool,
    pub start: Option<u64>,
    pub last: Option<u64>,
    pub accent: Option<u64>,
    pub tail: Option<u64>,
    pub weight: f32,
    pub release: f32,
    pub phrases: u32,
    peak: f32,
    pulse: Option<u64>,
    hot: bool,
    spacing: f32,
}

impl Default for Rhythm {
    fn default() -> Self {
        Self {
            level: 0.0,
            base: 0.0,
            voiced: false,
            start: None,
            last: None,
            accent: None,
            tail: None,
            weight: 0.0,
            release: 0.0,
            phrases: 0,
            peak: 0.0,
            pulse: None,
            hot: false,
            spacing: 220.0,
        }
    }
}

impl Rhythm {
    pub fn step(&mut self, now: u64, dt: f32, input: f32, listening: bool) {
        let before = self.level;
        let tau = if input > before { 28.0 } else { 132.0 };
        self.level = mix(input, before, (-dt / tau).exp());
        self.base = mix(self.level, self.base, (-dt / 410.0).exp());
        if input > 0.105 {
            if !self.voiced {
                self.start = Some(now);
                self.phrases += 1;
            }
            self.voiced = true;
            self.last = Some(now);
            self.peak = self.peak.max(input);
        } else if self.voiced && age(now, self.last) > 145.0 {
            self.voiced = false;
            self.tail = Some(now);
            self.release = (self.peak * 1.25).clamp(0.4, 1.0);
            self.peak = 0.0;
        }
        let edge = input > 0.22_f32.max(self.base + 0.11) && input - before > 0.095;
        let span = age(now, self.pulse);
        if edge && !self.hot && span >= 112.0 {
            if span < 625.0 {
                self.spacing = mix(self.spacing, span, 0.25);
            }
            self.pulse = Some(now);
        }
        self.hot = edge;
        let refractory = if listening { 480.0 } else { (self.spacing * 1.35).clamp(256.0, 426.0) };
        if edge && age(now, self.accent) > refractory {
            self.accent = Some(now);
            self.weight = (0.24 + input * 0.82).min(1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adapting_once_per_presented_block_does_not_depend_on_the_paint_rate() {
        let mut a = Envelope::default();
        let mut b = Envelope::default();
        for (i, raw) in [240, 180, 120, 0, 180, 210].into_iter().enumerate() {
            let block = Some((i as u64 * 32, raw));
            let x = a.sample(block);
            for _ in 0..15 {
                assert_eq!(b.sample(block), x);
            }
        }
        assert_eq!(a.sample(None), 0.0);
        assert!(a.sample(Some((3000, 164))) > 0.80);
    }
    #[test]
    fn an_accent_is_distinct_from_a_long_vowel_and_a_pause() {
        let mut voice = Rhythm::default();
        for t in (0..640).step_by(8) {
            voice.step(t, 8.0, 0.7, false);
        }
        assert_eq!(voice.accent, Some(0));
        for t in (640..840).step_by(8) {
            voice.step(t, 8.0, 0.0, false);
        }
        assert!(!voice.voiced && voice.tail.is_some());
        voice.step(840, 8.0, 0.8, false);
        assert_eq!((voice.phrases, voice.accent), (2, Some(840)));
    }
}
