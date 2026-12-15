use super::{mix, ramp, resting_glow, Figure, Pose, EYE_COLORS, EYE_COLORS_GREY};

#[derive(Debug, Default)]
pub(super) struct Fade {
    start: u64,
    duration: f32,
    from: f32,
    to: f32,
    velocity: f32,
    decay: f32,
}

impl Fade {
    pub fn sample(&self, now: u64) -> (f32, f32) {
        let t = now.saturating_sub(self.start) as f32;
        if t >= self.duration {
            return (self.to, 0.0);
        }
        let a = t / self.duration;
        let b = 1.0 - a;
        let tangent = self.velocity * (-self.decay * t).exp();
        let value = mix(self.from, self.to, a * a * (3.0 - 2.0 * a)) + t * tangent * b * b;
        let speed = (self.to - self.from) * 6.0 * a * b / self.duration + tangent * b * ((1.0 - self.decay * t) * b - 2.0 * a);
        (value.clamp(0.0, 1.0), speed)
    }

    pub fn set(&mut self, now: u64, to: f32, duration: u64, delay: u64) {
        let (from, velocity) = self.sample(now);
        let room = if velocity > 0.0 { 1.0 - from } else { from };
        *self = Self {
            start: now + if velocity == 0.0 { delay } else { 0 },
            from,
            to,
            velocity,
            duration: duration as f32,
            decay: (velocity.abs() / room.max(1e-10)).max(0.012),
        };
    }

    pub fn fixed(value: f32) -> Self {
        Self { to: value, ..Self::default() }
    }
}

#[derive(Clone, Copy, Debug)]
struct Style {
    tint: [f32; 3],
    glow: f32,
    grey: f32,
    band: f32,
    dim: f32,
    pulse: [f32; 2],
    period: f32,
    halo: [f32; 3],
}

impl Style {
    fn for_pose(pose: Pose) -> Self {
        let (color, glow) = resting_glow(pose);
        let (pulse, period) = match pose {
            Pose::Wake => ([0.06, 0.12], 2.8),
            Pose::Listening | Pose::Speaking | Pose::Announcement => ([0.0, 0.08], 2.8),
            Pose::Thinking => ([0.05, 0.14], 1.8),
            Pose::Timer => ([0.0, 0.12], 1.0),
            Pose::Error => ([0.05, 0.12], 4.4),
            Pose::Unreachable => ([0.04, 0.14], 3.4),
            Pose::Busy => ([0.05, 0.12], 2.0),
            Pose::VoiceOff | Pose::MicrophoneOff => ([0.0, 0.0], 3.8),
        };
        let speaking = matches!(pose, Pose::Speaking | Pose::Announcement);
        Self {
            tint: color.map(f32::from),
            glow,
            grey: if matches!(pose, Pose::Error | Pose::Busy | Pose::Unreachable | Pose::VoiceOff | Pose::MicrophoneOff) {
                1.0
            } else {
                0.0
            },
            band: if speaking {
                0.3
            } else if pose == Pose::Listening {
                0.6
            } else {
                0.45
            },
            dim: if pose == Pose::Unreachable { 0.6 } else { 1.0 },
            pulse,
            period,
            halo: [(pose == Pose::Listening) as u8 as f32, speaking as u8 as f32, (pose == Pose::Timer) as u8 as f32],
        }
    }

    fn interpolate(self, to: Self, k: f32) -> Self {
        Self {
            tint: std::array::from_fn(|i| mix(self.tint[i], to.tint[i], k)),
            glow: mix(self.glow, to.glow, k),
            grey: mix(self.grey, to.grey, k),
            band: mix(self.band, to.band, k),
            dim: mix(self.dim, to.dim, k),
            pulse: std::array::from_fn(|i| mix(self.pulse[i], to.pulse[i], k)),
            period: mix(self.period, to.period, k),
            halo: std::array::from_fn(|i| mix(self.halo[i], to.halo[i], k)),
        }
    }
}

#[derive(Debug)]
pub(super) struct Light {
    from: Style,
    to: Style,
    since: u64,
    duration: f32,
    phase: f32,
    mic: f32,
    speaker: f32,
}

impl Light {
    pub fn new(pose: Pose, now: u64) -> Self {
        let to = Style::for_pose(pose);
        let mut from = to;
        from.glow = 0.0;
        from.halo = [0.0; 3];
        Self { from, to, since: now, duration: 360.0, phase: 0.0, mic: 0.0, speaker: 0.0 }
    }

    fn style(&self, now: u64) -> Style {
        let age = now.saturating_sub(self.since) as f32;
        self.from.interpolate(self.to, ramp(age, 0.0, self.duration))
    }

    pub fn change(&mut self, pose: Option<Pose>, now: u64) {
        self.from = self.style(now);
        self.since = now;
        if let Some(pose) = pose {
            self.to = Style::for_pose(pose);
            self.duration = if matches!(pose, Pose::Thinking | Pose::Speaking | Pose::Timer | Pose::Announcement) { 400.0 } else { 300.0 };
        } else {
            self.to.halo = [0.0; 3];
            self.to.pulse = [0.0; 2];
            self.duration = 200.0;
        }
    }

    pub fn microphone_closed(&mut self, now: u64) {
        if self.to.halo[0] > 0.0 {
            self.from = self.style(now);
            self.to.halo[0] = 0.0;
            self.since = now;
            self.duration = 200.0;
        }
    }

    pub fn step(&mut self, now: u64, dt: f32, mic: f32, speaker: f32) {
        self.phase = (self.phase + dt * 0.001 / self.style(now).period).fract();
        for (value, next) in [(&mut self.mic, mic), (&mut self.speaker, speaker)] {
            let tau = if next > *value { 80.0 } else { 300.0 };
            *value = mix(next, *value, (-dt / tau).exp());
        }
    }

    pub fn apply(&self, figure: &mut Figure, now: u64, still: bool) {
        let style = self.style(now);
        let sine = (self.phase * std::f32::consts::TAU).sin();
        let pulse = if still { 0.0 } else { style.pulse[0] + style.pulse[1] * (0.5 + 0.5 * sine) };
        let [input, output, ring] = style.halo;
        let halo = input * (0.25 + 0.75 * self.mic) + output * (0.15 + 0.6 * self.speaker) + ring * (0.2 + 0.45 * self.speaker) + pulse;
        figure.halo = (halo * figure.opacity).clamp(0.0, 1.0);
        figure.halo_outer = 1.0 - input * 0.4 * (1.0 - self.mic);
        figure.opacity *= style.dim;
        figure.band = style.band;
        figure.glow = style.tint.map(|x| x.round() as u8);
        figure.glow_alpha = (style.glow * figure.opacity * if still { 1.0 } else { 1.0 + 0.12 * sine }).clamp(0.0, 1.0);
        figure.colors = std::array::from_fn(|i| {
            std::array::from_fn(|j| mix(f32::from(EYE_COLORS[i][j]), f32::from(EYE_COLORS_GREY[i][j]), style.grey).round() as u8)
        });
    }
}
