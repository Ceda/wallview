mod expressions;

use super::expression::{Cue, Emotion};
use super::{age, hit, mix, ramp, rhythm::Rhythm, Eye, Pose, CENTRE, EYE_HEIGHT, EYE_SPACING, EYE_WIDTH, LINE_HEIGHT};
use crate::voice::Chip;
use expressions::Performance;

const THOUGHTS: [[f32; 6]; 6] = [
    [18.0, -23.0, 76.0, 17.0, -8.0, 0.56],
    [5.0, -29.0, 64.0, 8.0, -3.0, 0.74],
    [-15.0, -16.0, 82.0, -13.0, 6.0, 0.47],
    [0.0, -9.0, 93.0, 3.0, 1.0, 0.21],
    [21.0, -14.0, 65.0, 10.0, -4.0, 0.63],
    [-8.0, -26.0, 72.0, -5.0, 2.0, 0.61],
];

#[derive(Debug)]
struct Choices {
    seed: u32,
    last: [u8; 9],
}

#[derive(Clone, Copy)]
enum Family {
    Arrival,
    Drift,
    Glance,
    Thought,
    Blink,
    Stress,
    Release,
    Notice,
    Chime,
}

impl Choices {
    fn next(&mut self, limit: u32) -> u32 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        ((u64::from(x) * u64::from(limit)) >> 32) as u32
    }

    fn pick(&mut self, family: Family, weights: &[u8]) -> usize {
        let last = usize::from(self.last[family as usize]);
        let total = weights.iter().map(|x| u32::from(*x)).sum::<u32>() - u32::from(*weights.get(last).unwrap_or(&0));
        let mut n = self.next(total);
        for (index, &weight) in weights.iter().enumerate() {
            if index != last {
                if n < u32::from(weight) {
                    self.last[family as usize] = index as u8;
                    return index;
                }
                n -= u32::from(weight);
            }
        }
        unreachable!()
    }
    fn side(&mut self) -> f32 {
        if self.next(2) == 0 {
            -1.0
        } else {
            1.0
        }
    }
}

#[derive(Debug, Default)]
struct Drift {
    start: u64,
    until: u64,
    from: [f32; 4],
    to: [f32; 4],
    breath_at: u64,
    breath_end: u64,
    air_from: f32,
    air_to: f32,
}

impl Drift {
    fn offset(&self, now: u64) -> [f32; 4] {
        let t = now.saturating_sub(self.start) as f32 / (self.until - self.start).max(1) as f32;
        std::array::from_fn(|i| {
            let lag = [0.0, 0.09, 0.04, 0.16][i];
            mix(self.from[i], self.to[i], ramp(t, lag, lag + [0.88, 0.89, 0.76, 0.83][i]))
        })
    }

    fn breath(&self, now: u64) -> f32 {
        mix(
            self.air_from,
            self.air_to,
            ramp(now.saturating_sub(self.breath_at) as f32, 0.0, (self.breath_end - self.breath_at).max(1) as f32),
        )
    }

    fn update(&mut self, now: u64, r: &mut Choices) {
        if now >= self.breath_end {
            self.air_from = self.breath(now);
            self.breath_at = now;
            let inhale = self.air_to <= 0.0;
            self.air_to = (0.62 + r.next(380) as f32 * 0.001) * if inhale { 1.0 } else { -1.0 };
            self.breath_end = now + u64::from(if inhale { 880 + r.next(670) } else { 1300 + r.next(980) });
        }
        if now >= self.until {
            self.from = self.offset(now);
            let variation = r.pick(Family::Drift, &[4, 4, 2, 2]);
            self.to = [[-3.15, 0.4, 2.1, -3.15], [3.15, -1.31, -0.5, 3.15], [-3.15, -1.76, 1.98, 3.15], [3.15, 1.82, -2.05, -3.15]]
                [variation]
                .map(|x| x * (0.9 + r.next(260) as f32 * 0.001));
            self.start = now;
            self.until = now + 340 + u64::from(r.next(140));
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Pair {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    gap: f32,
    difference: f32,
    roll: f32,
    bow: f32,
    slope: f32,
    cap: f32,
    lean: f32,
    stretch: f32,
    gaze: f32,
    turn: f32,
    lead: f32,
}

impl Pair {
    fn new(lead: f32) -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: EYE_WIDTH,
            height: EYE_HEIGHT,
            gap: EYE_SPACING,
            difference: 0.0,
            roll: 0.0,
            bow: 0.0,
            slope: 0.0,
            cap: 0.0,
            lean: 0.0,
            stretch: 0.0,
            gaze: 0.0,
            turn: 0.0,
            lead,
        }
    }

    fn curious(&mut self, t: f32, sign: f32, beat: f32) {
        let pre = hit(t, 0.0, 94.0, 94.0, 283.0);
        let mut b = hit(t, 95.0, 398.0, 937.0, 1550.0);
        let tip = hit(t, 326.0, 518.0, 518.0, 888.0);
        b += 0.41 * (1.0 - b) * hit(t, 590.0, 935.0, 2580.0, 3860.0);
        self.x += sign * (4.83 * b + 1.6 * tip - 3.0 * pre);
        self.y += 3.0 * pre - b * (4.14 + 1.4 * beat) - 2.0 * tip;
        self.height = mix(self.height, 95.0, b);
        self.gap -= 3.0 * b;
        self.difference = mix(self.difference, sign * (23.0 + 3.0 * tip + 1.5 * beat), b);
        self.roll = mix(self.roll, -sign * (11.0 + 1.7 * tip), b);
        self.lean = sign * 6.0 * b;
        self.cap = 0.08 * b;
        self.stretch *= 1.0 - 0.74 * b;
        self.gaze *= 1.0 - 0.87 * b;
    }

    fn eye(self, side: f32, thinking: bool) -> Eye {
        let h = (self.height + side * self.difference).clamp(LINE_HEIGHT, 137.0);
        let width = self.width + side * self.turn;
        let height = (h * (1.0 + self.stretch)).clamp(LINE_HEIGHT, 143.5);
        let corner = 1.0 - std::f32::consts::FRAC_PI_4;
        let area = width * h - corner * width.min(h).powi(2);
        let adjusted = if area >= (1.0 - corner) * height * height {
            area / height + corner * height
        } else {
            2.0 * area / (height + (height * height - 4.0 * corner * area).max(0.0).sqrt())
        };
        Eye {
            x: CENTRE.0 + self.x + side * self.gap,
            y: CENTRE.1 + self.y + side * self.roll,
            width: adjusted.clamp(53.0, 78.0),
            height,
            tilt: side * self.slope,
            bow: self.bow,
            lean: self.lean,
            lid: self.cap * if thinking { 1.0 - 0.61 * side * self.difference.signum() } else { 1.0 + 0.08 * side * self.lead },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Motor {
    eye: Eye,
    speed: Eye,
}

impl Motor {
    fn step(&mut self, goal: Eye, dt: f32, rate: f32, horizontal: f32) {
        let follow = |x: &mut f32, v: &mut f32, target: f32, w: f32| {
            let a = *x - target;
            let b = *v + w * a;
            let decay = (-w * dt).exp();
            *x = target + (a + b * dt) * decay;
            *v = (*v - w * b * dt) * decay;
        };
        let (p, v) = (&mut self.eye, &mut self.speed);
        follow(&mut p.x, &mut v.x, goal.x, horizontal);
        follow(&mut p.y, &mut v.y, goal.y, rate);
        follow(&mut p.width, &mut v.width, goal.width, 1.12 * rate);
        follow(&mut p.height, &mut v.height, goal.height, rate);
        follow(&mut p.bow, &mut v.bow, goal.bow, 0.91 * rate);
        follow(&mut p.tilt, &mut v.tilt, goal.tilt, rate);
        follow(&mut p.lid, &mut v.lid, goal.lid, 0.93 * rate);
        follow(&mut p.lean, &mut v.lean, goal.lean, 0.83 * rate);
    }
}

#[derive(Debug)]
pub(super) struct Actor {
    motors: [Motor; 2],
    choices: Choices,
    drift: Drift,
    pose: Pose,
    start: u64,
    opening: bool,
    leaving: Option<(u64, [Eye; 2])>,
    hold: Option<u64>,
    aloud: Option<(u64, u64)>,
    facing: f32,
    follow_up: bool,
    performance: Option<Performance>,
    dim: f32,
    error: Option<Chip>,
    nod: bool,
    pub blink_at: u64,
    pub blink_since: Option<u64>,
    blink_kind: usize,
    blink_side: usize,
    pub glance_at: u64,
    glance_since: Option<u64>,
    fixation: [f32; 3],
    target: [f32; 3],
    thought: usize,
    turn_at: u64,
    turned: Option<u64>,
    sound: Rhythm,
    stress: usize,
    notice: usize,
    release: usize,
    ring: Option<u64>,
    chime: usize,
    swing: f32,
}

impl Actor {
    pub fn new(pose: Pose, seed: u64, now: u64) -> Self {
        let mut choices = Choices { seed: (seed as u32 ^ (seed >> 32) as u32).wrapping_mul(2654435761) | 1, last: [255; 9] };
        let blink_at = now + 2500 + u64::from(choices.next(2800));
        let mut actor = Self {
            motors: [Motor::default(); 2],
            choices,
            drift: Drift::default(),
            pose,
            start: now,
            opening: false,
            leaving: None,
            hold: None,
            aloud: None,
            facing: 1.0,
            follow_up: false,
            performance: None,
            dim: 0.0,
            error: None,
            nod: false,
            blink_at,
            blink_since: None,
            blink_kind: 0,
            blink_side: 0,
            glance_at: now,
            glance_since: None,
            fixation: [0.0; 3],
            target: [0.0; 3],
            thought: 0,
            turn_at: now,
            turned: None,
            sound: Rhythm::default(),
            stress: 0,
            notice: 0,
            release: 0,
            ring: None,
            chime: 0,
            swing: 1.0,
        };
        actor.show(pose, now, true);
        actor.drift.update(now, &mut actor.choices);
        let target = actor.pair(now);
        for (i, side) in [-1.0, 1.0].into_iter().enumerate() {
            actor.motors[i].eye = target.eye(side, pose == Pose::Thinking);
        }
        actor
    }

    pub fn show(&mut self, pose: Pose, now: u64, fresh: bool) {
        let previous = self.pose;
        self.nod = pose == Pose::Thinking && previous == Pose::Listening;
        self.opening = fresh && matches!(pose, Pose::Listening | Pose::Wake | Pose::Announcement | Pose::Timer);
        self.pose = pose;
        self.start = now;
        self.leaving = None;
        self.aloud = None;
        self.hold = None;
        self.error = None;
        self.follow_up = false;
        self.performance = None;
        self.sound = Rhythm::default();
        self.glance_since = None;
        self.glance_at = now + 820 + u64::from(self.choices.next(740));
        self.target = [0.0; 3];
        self.fixation = self.target;
        let entry = self.choices.pick(Family::Arrival, &[5, 3, 2]);
        self.facing = if entry == 1 { -1.0 } else { 1.0 };
        self.swing = self.facing;
        self.ring = (pose == Pose::Timer && fresh).then_some(now);
        if pose == Pose::Thinking {
            self.thought = if entry == 2 { 5 } else { 0 };
            self.choices.last[Family::Thought as usize] = self.thought as u8;
            self.turn_at = now + 1470 + u64::from(self.choices.next(920));
            self.turned = None;
            if self.nod && entry != 2 && age(now, self.blink_since) > 1800.0 {
                self.close(now, 0);
            }
        }
    }

    pub fn new_run(&mut self) {
        self.aloud = None;
        self.sound = Rhythm::default();
        self.performance = None;
    }

    pub fn perform(&mut self, now: u64, cue: Cue) {
        let joined = self.performance.is_some_and(|p| p.cue.emotion == Emotion::Hushed && now - p.since < 3550);
        self.performance = Some(Performance { cue, since: now, joined });
        self.blink_at = self.blink_at.max(now + cue.protect());
    }

    pub fn cancel_performance(&mut self) {
        self.performance = None;
    }

    pub fn cancel_question(&mut self) {
        if self.performance.is_some_and(|p| p.cue.emotion == Emotion::Curious) {
            self.performance = None;
        }
    }

    pub fn dim(&self) -> f32 {
        self.dim
    }

    pub fn describe(&mut self, chip: Option<Chip>) {
        if matches!(chip, Some(Chip::NoSpeech | Chip::NotUnderstood | Chip::Failed)) {
            self.error = chip;
        }
        if chip == Some(Chip::ListeningAgain) {
            self.follow_up = true;
        }
    }

    pub fn holding(&self) -> bool {
        self.hold.is_some()
    }

    pub fn hold(&mut self, held: bool, now: u64) {
        if held && self.hold.is_none() && matches!(self.pose, Pose::Speaking | Pose::Timer | Pose::Announcement) {
            self.hold = Some(now);
            self.performance = None;
            self.sound = Rhythm::default();
        } else if !held && self.hold.is_some() {
            self.show(self.pose, now, false);
        }
    }

    pub fn filler(&mut self, now: u64, until: u64) {
        self.aloud = Some((now, until.saturating_add(150)));
        self.blink_at = self.blink_at.max(now + 1200);
    }

    pub fn leave(&mut self, now: u64) {
        self.fixation = self.glance(now);
        self.target = self.fixation;
        self.leaving = Some((now, self.motors.map(|m| m.eye)));
        self.performance = None;
        self.aloud = None;
    }

    fn close(&mut self, now: u64, kind: usize) {
        if age(now, self.blink_since) < 1250.0 {
            return;
        }
        self.blink_since = Some(now);
        self.blink_kind = kind;
        self.blink_side = self.choices.next(2) as usize;
        self.blink_at = now + 3150 + u64::from(self.choices.next(2950));
    }

    pub fn glance(&self, now: u64) -> [f32; 3] {
        let phase = ramp(age(now, self.glance_since), 0.0, 94.0);
        std::array::from_fn(|i| mix(self.fixation[i], self.target[i], phase))
    }

    fn idle(&mut self, now: u64) {
        self.drift.update(now, &mut self.choices);
        if self.leaving.is_some() || self.hold.is_some() {
            return;
        }
        if let Some((_, end)) = self.aloud {
            if now < end {
                return;
            }
            self.aloud = None;
            self.turn_at = now + 1550;
            self.thought = if THOUGHTS[self.thought][0] >= 0.0 { 2 } else { 0 };
            self.choices.last[Family::Thought as usize] = self.thought as u8;
            self.turned = Some(now);
        }
        if self.pose == Pose::Thinking && now >= self.turn_at {
            let elapsed = now - self.start;
            self.thought = self.choices.pick(
                Family::Thought,
                if elapsed > 13500 {
                    &[1, 2, 2, 5, 1, 2]
                } else if elapsed > 4700 {
                    &[2, 3, 3, 3, 1, 2]
                } else {
                    &[2, 4, 3, 1, 2, 1]
                },
            );
            self.turn_at =
                now + if elapsed > 8800 { 1950 + u64::from(self.choices.next(1570)) } else { 1180 + u64::from(self.choices.next(1410)) };
            self.turned = Some(now);
            if (self.thought == 3 || now + 870 >= self.blink_at) && age(now, self.blink_since) > 2100.0 {
                self.close(now, if self.thought == 3 { 2 } else { 0 });
            }
        }
        if now >= self.glance_at {
            self.fixation = self.glance(now);
            self.glance_since = Some(now);
            let j = self.choices.pick(Family::Glance, &[4, 3, 2, 2]);
            let sign = if self.fixation[0].abs() > 2.0 { -self.fixation[0].signum() } else { self.choices.side() };
            self.target = [[0.0; 3], [sign * 6.0, -3.0, sign * 3.8], [sign * 9.0, 1.0, sign * 5.5], [sign * 3.0, 3.0, sign * 2.4]][j];
            self.glance_at = now + 1260 + u64::from(self.choices.next(1450));
        }
        if now >= self.blink_at
            && !matches!(self.pose, Pose::MicrophoneOff | Pose::VoiceOff | Pose::Thinking | Pose::Timer)
            && now - self.start >= 540
            && age(now, self.sound.accent) > 150.0
            && (!self.sound.voiced || now - self.blink_at > 820)
        {
            let kind = self.choices.pick(Family::Blink, &[5, 3, 1]);
            self.close(now, kind);
        }
    }
    fn pair(&self, now: u64) -> Pair {
        let a = (now - self.start) as f32;
        let dir = self.facing;
        let mut p = Pair::new(dir);
        let voice = &self.sound;
        let level = voice.level;
        let accent = age(now, voice.accent);
        let beat = hit(accent, 0.0, 62.0, 62.0, 256.0) * voice.weight;
        let tail = hit(age(now, voice.tail), 0.0, 105.0, 105.0, 400.0) * voice.release;
        let onset = age(now, voice.start);
        let mut still_closed = false;
        if let Some(at) = self.hold {
            let time = (now - at) as f32;
            let settle = hit(time, 0.0, 115.0, 115.0, 449.0);
            let relax = hit(time, 145.0, 265.0, 333.0, 515.0);
            p.y = settle * 6.0 - 2.0 * relax;
            p.height = 103.0 - 8.0 * settle - 14.0 * relax;
            p.difference = dir * (3.0 + 3.0 * relax);
            p.roll = dir * (1.8 + 1.6 * relax);
            p.gaze = 0.35;
            if self.pose == Pose::Timer {
                let end = hit(time, 12.0, 199.0, 493.0, 887.0);
                p.height = mix(p.height, 36.0, end);
                p.width += 6.0 * end;
                p.bow = 12.0 * end;
                p.y -= 7.0 * end;
            }
        } else if let Some((at, _)) = self.aloud {
            p.x = dir * 1.8;
            p.y = -10.0 + 6.6 * hit((now - at) as f32, 10.0, 94.0, 94.0, 260.0) - 3.0 * level - 2.0 * beat + 2.0 * tail;
            p.height = 87.0 + 5.0 * level;
            p.stretch = 0.037 * level + 0.024 * beat;
            p.difference = 2.0 * dir;
            p.roll = dir * (2.0 - 3.0 * beat);
            p.cap = 0.28;
        } else {
            match self.pose {
                Pose::Wake => {
                    let lift = hit(a, 0.0, 105.0, 105.0, 385.0);
                    let amount = if self.follow_up { 12.0 } else { 6.0 };
                    p.height += amount * lift;
                    p.difference = dir * amount * lift;
                    p.roll = -dir * amount * 0.6 * lift;
                    p.y = -7.0 * lift;
                    p.gap += 2.0 * lift;
                    p.x = dir * 3.0 * lift;
                    p.gaze = 0.6;
                }
                Pose::Listening => {
                    let wait = ramp(age(now, voice.last), 460.0, 1220.0) * if voice.phrases > 0 { 1.0 } else { ramp(a, 680.0, 1690.0) };
                    let interest =
                        hit(onset, 0.0, 80.0, 80.0, 415.0) * if voice.phrases == 1 { 1.0 } else { [0.72, 0.48, 0.6][self.notice] };
                    let lean = hit(a, 0.0, 48.0, 48.0, 240.0);
                    let quiet = (1.0 - ramp(voice.base, 0.12, 0.43)) * ramp(voice.base, 0.01, 0.09);
                    p.height = 111.0 + 4.0 * quiet + 5.0 * level + 6.0 * interest - 9.0 * wait - 4.0 * tail;
                    p.width = 62.0;
                    p.gap = 63.0 + 2.0 * quiet;
                    let side =
                        if wait > 0.0 && voice.phrases == 0 { mix(dir, (self.glance(now)[0] / 5.0).clamp(-1.0, 1.0), wait) } else { dir };
                    p.difference = side * (4.0 + quiet * 6.0 + wait * 9.0 + 2.0 * interest);
                    p.roll = -side * (3.0 + quiet * 4.0 + wait * 5.5 + 4.0 * interest);
                    p.x = side * (wait * 7.0 + quiet * 3.0) - 3.0 * side * interest;
                    p.y = 1.0 + 3.4 * lean - 8.0 * interest + tail * 4.0 - 4.0 * quiet + 4.0 * voice.base - 4.0 * wait;
                    p.stretch = -0.045 * lean + 0.032 * beat + 0.026 * level - 0.026 * tail;
                    p.lean = side * (wait * 3.0 + quiet * 2.0);
                    p.gaze = if voice.voiced { 0.17 } else { 0.54 };
                    p.cap = 0.12 * wait;
                    p.turn = side * (0.4 + wait);
                }
                Pose::Thinking => {
                    let [x, y, h, diff, roll, cut] = THOUGHTS[self.thought];
                    let n = if self.nod { hit(a, 0.0, 65.0, 65.0, 228.0) } else { 0.0 };
                    let turn = age(now, self.turned);
                    let go = if self.nod { ramp(a, 110.0, 220.0) } else { 1.0 };
                    let arc = hit(turn, 0.0, 45.0, 45.0, 158.0);
                    let glance = hit(turn, 175.0, 245.0, 245.0, 565.0);
                    let inspect = hit(turn, 410.0, 820.0, 820.0, 1560.0);
                    p.x = dir * (x * go - 2.5 * glance);
                    p.y = y * go + n * 11.0 + arc * 4.8 - 2.0 * glance - 5.0 * inspect;
                    p.height = mix(92.0, h, go) - 9.0 * n - 4.0 * arc;
                    p.difference = dir * (diff * go + 4.0 * inspect);
                    p.roll = roll * dir * go;
                    p.cap = cut * go;
                    p.bow = (1.4 + 1.5 * inspect) * go;
                    p.gap = 58.0;
                    p.stretch = -0.058 * n;
                    p.lean = -dir * 2.7 * go;
                    p.turn = p.x / 12.0;
                    if p.x.abs() > 0.1 {
                        p.lead = p.x.signum();
                    }
                }
                Pose::Speaking | Pose::Announcement => {
                    let intro = hit(a, 0.0, 54.0, 54.0, 227.0);
                    let rise = hit(a, 62.0, 176.0, 176.0, 485.0);
                    let emph = beat * if self.stress == 1 && voice.phrases > 1 { -0.7 } else { 1.0 };
                    let send = hit(accent, 95.0, 160.0, 160.0, 346.0) * voice.weight;
                    let end = if self.release == 1 { -0.5 } else { 1.0 };
                    let fresh = hit(onset, 0.0, 42.0, 100.0, 357.0);
                    p.x = dir * (2.5 * fresh + 2.0 * emph);
                    p.y = 5.0 * intro - 5.0 * rise - 3.5 * level - 8.3 * emph + 3.1 * send + 7.5 * tail * end - 5.0 * fresh;
                    p.height = 103.0 + 5.5 * level - 6.0 * intro + 4.0 * rise - 6.0 * tail;
                    p.stretch = 0.048 * level + 0.038 * emph - 0.023 * send - 0.034 * tail;
                    p.difference = dir * (3.0 + 4.4 * emph + 3.0 * tail);
                    p.roll = dir * (-4.5 * emph + 3.0 * send + 3.0 * tail);
                    p.gaze = 0.72;
                    if self.pose == Pose::Announcement {
                        p.gap = 64.0;
                        p.height += 4.0;
                        p.difference *= 0.48;
                        p.roll *= 0.6;
                        p.y -= 7.0 + 6.0 * hit(a, 130.0, 300.0, 300.0, 677.0);
                        p.gaze = 0.3;
                        p.cap = 0.13;
                    } else if let Some(clip) = self.performance {
                        clip.play(&mut p, now, beat, tail, level);
                    }
                }
                Pose::Timer => {
                    let r = age(now, self.ring);
                    let pre = hit(r, 0.0, 57.0, 57.0, 147.0);
                    let jump = hit(r, 55.0, 194.0, 194.0, 396.0);
                    let land = hit(r, 335.0, 426.0, 466.0, 591.0);
                    let after = hit(r, 485.0, 604.0, 604.0, 855.0);
                    p.height = 106.0 - 15.0 * land;
                    p.width = 61.0;
                    p.x = self.swing * (10.0 * jump - 4.0 * pre + 4.0 * after);
                    p.y = (8.0 * pre - 22.0 * jump + 13.0 * land - 5.0 * after) * [1.0, 0.82, 1.09][self.chime];
                    p.stretch = -0.121 * pre + 0.09 * jump - 0.146 * land + 0.034 * after;
                    p.roll = self.swing * (-8.0 * jump + 4.0 * land - 2.0 * after);
                    p.difference = self.swing * 5.0 * jump;
                    p.lead = self.swing;
                    p.gap = 61.0 + 2.0 * jump;
                    p.gaze = 0.35;
                }
                Pose::Error => {
                    let soft = self.error == Some(Chip::NoSpeech);
                    let confused = self.error == Some(Chip::NotUnderstood);
                    let hesitate = hit(a, 0.0, 146.0, 210.0, 449.0);
                    let drop = hit(a, 180.0, 445.0, 445.0, 1100.0);
                    let look = ramp(a, 775.0, 1500.0);
                    p.x = dir * ((if soft { 6.0 } else { 11.0 }) * shake(a) + (if soft { 6.0 } else { 1.0 }) * look);
                    p.y = 11.0 + 10.0 * drop - (if soft { 11.0 } else { 6.0 }) * look - 10.0 * hesitate;
                    p.height = 34.0
                        + (if soft {
                            45.0
                        } else if confused {
                            28.0
                        } else {
                            6.0
                        }) * look
                        + (if soft {
                            43.0
                        } else if confused {
                            32.0
                        } else {
                            13.0
                        }) * hesitate;
                    p.width = 68.0 - if soft || confused { 6.0 * look } else { 0.0 };
                    p.difference = dir
                        * ((if confused {
                            15.0
                        } else if soft {
                            11.0
                        } else {
                            2.0
                        }) * look
                            + 8.0 * hesitate);
                    p.roll = -dir
                        * ((if confused {
                            7.0
                        } else if soft {
                            6.0
                        } else {
                            2.0
                        }) * look
                            + 3.0 * hesitate);
                    p.slope = (if soft { 16.0 } else { 19.0 })
                        * (1.0 - 0.66 * hesitate)
                        * (1.0
                            - look
                                * if soft {
                                    0.73
                                } else if confused {
                                    0.63
                                } else {
                                    0.07
                                });
                    p.bow = -1.0;
                    p.cap = 0.11;
                    p.gaze = 0.33;
                }
                Pose::Unreachable => {
                    let search = hit(a, 188.0, 295.0, 961.0, 1190.0) - 0.82 * hit(a, 1050.0, 1180.0, 1750.0, 2050.0);
                    p.x = dir * (22.0 * search + 7.0 * shake(a));
                    p.y = 5.0 - 11.0 * search.abs();
                    p.height = 62.0 + 10.0 * search.abs();
                    p.difference = dir * 14.0 * search;
                    p.roll = -dir * 6.0 * search;
                    p.cap = 0.53;
                    p.slope = 5.0;
                    p.gaze = 0.72;
                }
                Pose::MicrophoneOff | Pose::VoiceOff => {
                    let air = self.drift.breath(now);
                    p.height = 10.0 + 1.1 * air;
                    p.width = 65.0 - 3.0 * air;
                    p.bow = -6.8 + 2.0 * air;
                    p.y = 13.0;
                    p.roll = dir * 2.1;
                    still_closed = true;
                }
                Pose::Busy => {
                    let wait = hit(a, 195.0, 280.0, 782.0, 1070.0);
                    p.height = 61.0 + 9.0 * wait - 8.0 * hit(a, 345.0, 430.0, 430.0, 715.0);
                    p.gap = 57.0;
                    p.x = dir * (17.0 * wait - 3.0 * hit(a, 110.0, 195.0, 195.0, 275.0) + 8.0 * shake(a));
                    p.y = -5.0 + 6.0 * wait;
                    p.cap = 0.65;
                    p.difference = dir * (5.0 + 9.0 * wait);
                    p.roll = -dir * 4.8;
                    p.gaze = 0.57;
                }
            }
        }
        let [x, y, cock] = self.glance(now);
        p.x += x * p.gaze;
        p.y += p.gaze * (y + 2.0 * hit(age(now, self.glance_since), 0.0, 38.0, 38.0, 148.0));
        p.roll -= cock * p.gaze;
        p.difference += cock * p.gaze;
        if p.gaze > 0.0 && x.abs() > 2.0 {
            p.lead = x.signum();
        }
        let [dx, dy, dh, roll] = self.drift.offset(now);
        let air = self.drift.breath(now);
        p.x += dx;
        p.y += -3.1 * air + dy;
        p.roll += roll;
        p.height += (3.0 * air + dh) * if still_closed { 0.24 } else { 1.0 };
        if self.opening && a < 370.0 {
            let u = ramp(a, 49.0, 157.0);
            let tip = hit(a, 90.0, 176.0, 176.0, 368.0);
            p.y += 10.0 * (1.0 - u) - 5.0 * tip;
            p.height = mix(9.0, p.height, u) + 13.0 * tip;
            p.difference *= u;
            p.roll *= u;
            p.width = mix(66.0, p.width, u);
            p.stretch *= u;
        }
        p
    }

    pub fn step(&mut self, now: u64, dt: f32, input: f32) {
        let listening = self.pose == Pose::Listening;
        if listening && !self.sound.voiced && input > 0.105 {
            self.blink_at = self.blink_at.max(now + 260);
        }
        self.sound.step(now, dt, input, listening);
        if self.sound.start == Some(now) {
            self.notice = self.choices.pick(Family::Notice, &[6, 3, 1]);
        }
        if self.sound.tail == Some(now) {
            self.release = self.choices.pick(Family::Release, &[4, 3, 2]);
        }
        if self.sound.accent == Some(now) {
            self.stress = self.choices.pick(Family::Stress, &[5, 3, 2]);
        }
        if self.pose == Pose::Timer && input > 0.35 && age(now, self.ring) > 580.0 {
            self.ring = Some(now);
            self.swing *= -1.0;
            self.chime = self.choices.pick(Family::Chime, &[5, 3, 2]);
        }
        let dim = self.performance.map_or(0.0, |p| p.dim(now));
        if dim != self.dim {
            self.dim = mix(dim, self.dim, (-dt / 65.0).exp());
            if self.dim < 0.0001 {
                self.dim = 0.0;
            }
        }
        self.idle(now);
        let p = self.pair(now);
        let turning = self.pose == Pose::Thinking && age(now, self.turned) < 220.0;
        let rate = if self.leaving.is_some() {
            51.0
        } else if self.opening && now - self.start < 360 {
            36.0
        } else if turning {
            34.0
        } else {
            match self.pose {
                Pose::VoiceOff | Pose::MicrophoneOff => 17.0,
                Pose::Error => 23.0,
                Pose::Timer => 37.0,
                _ => 31.0,
            }
        };
        for (i, side) in [-1.0, 1.0].into_iter().enumerate() {
            let target = if let Some((at, eyes)) = self.leaving {
                let mut e = eyes[i];
                let t = (now - at) as f32 - i as f32 * 10.0;
                let u = ramp(t, 54.0, 142.0);
                let up = if matches!(self.pose, Pose::MicrophoneOff | Pose::VoiceOff) { 0.0 } else { hit(t, 0.0, 37.0, 37.0, 95.0) };
                let [dx, dy, ..] = self.drift.offset(now);
                e.x += dx * 0.5 - 0.7 * u;
                e.y += dy * 0.46 - 2.0 * up + 10.0 * u;
                e.width = mix(e.width, 66.0, u);
                e.height = mix(e.height + 6.0 * up, 9.0, u);
                e.bow = mix(e.bow, -3.0, u);
                e.tilt *= 1.0 - u;
                e.lean *= 1.0 - u;
                e.lid *= 1.0 - u;
                e
            } else {
                p.eye(side, self.pose == Pose::Thinking)
            };
            let lead = side == p.lead;
            let horizontal = if turning { 47.0 } else { 35.0 };
            self.motors[i].step(target, dt * 0.001, rate * if lead { 1.0 } else { 0.8 }, horizontal * if lead { 1.0 } else { 0.87 });
        }
    }

    pub fn eyes(&self, now: u64) -> [Eye; 2] {
        std::array::from_fn(|i| {
            let mut eye = self.motors[i].eye;
            if eye.height > 138.0 {
                eye.height = 138.0 + 6.0 * ((eye.height - 138.0) / 6.0).tanh();
            }
            eye.tilt *= 1.0 - ramp(eye.height / eye.width, 0.78, 1.04);
            let time = age(now, self.blink_since) - if i == self.blink_side { 0.0 } else { 8.0 };
            let [close, hold, open] = [[70.0, 24.0, 139.0], [61.0, 18.0, 114.0], [88.0, 40.0, 179.0]][self.blink_kind];
            let weight = hit(time, 0.0, close, close + hold, close + hold + open);
            let shut = weight * (0.94 + 0.06 * weight);
            eye.y += shut * 3.6;
            eye.width = mix(eye.width, 67.0, shut * 0.65);
            eye.height = mix(eye.height, 9.0, shut);
            eye.bow = mix(eye.bow, -1.5, shut);
            eye.tilt *= 1.0 - shut;
            eye.lean *= 1.0 - shut;
            eye.lid *= 1.0 - shut;
            eye
        })
    }
}

fn shake(a: f32) -> f32 {
    hit(a, 127.0, 254.0, 254.0, 462.0) - 0.69 * hit(a, 365.0, 493.0, 493.0, 746.0) + 0.18 * hit(a, 661.0, 820.0, 820.0, 1010.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::Motion;

    #[test]
    fn returning_speech_defers_an_idle_blink_but_a_committed_blink_finishes() {
        let mut a = Actor::new(Pose::Listening, 97, 0);
        a.blink_at = u64::MAX;
        for t in (8..9048).step_by(8) {
            a.step(t, 8.0, 0.0);
        }
        a.blink_at = 9046;
        a.step(9050, 8.0, 0.11);
        assert!(a.blink_since.is_none());
        assert_eq!(a.blink_at, 9310);
        a.close(9500, 0);
        a.step(9510, 8.0, 0.0);
        a.step(9520, 8.0, 0.8);
        assert_eq!(a.blink_since, Some(9500));
        assert!(a.eyes(9582).iter().all(|e| e.height < 10.0));
        assert!(a.eyes(9800).iter().all(|e| e.height > 25.0));
    }

    #[test]
    fn retargets_keep_every_motor_and_its_velocity() {
        let mut actor = Actor::new(Pose::Speaking, 7, 0);
        for n in 1..900 {
            let now = 8 * n;
            actor.step(now, 8.0, if n % 27 < 9 { 0.8 } else { 0.0 });
            let motors = actor.motors;
            let eyes = actor.eyes(now);
            match n % 37 {
                0 => actor.leave(now),
                4 => actor.show(Pose::Wake, now, false),
                8 => actor.show(Pose::Listening, now, false),
                12 => actor.show(Pose::Thinking, now, false),
                17 => actor.filler(now, now + 600),
                23 => actor.show(Pose::Speaking, now, false),
                33 => actor.hold(true, now),
                _ => continue,
            }
            assert_eq!(actor.motors, motors);
            assert_eq!(actor.eyes(now), eyes);
        }
    }

    #[test]
    fn the_timer_hold_relaxes_once_and_stays_alive() {
        let mut m = Motion::new(Pose::Timer, 97, 1000);
        m.figure(3990);
        m.hold(true, 4000);
        let mut shortest = 150.0_f32;
        let mut seen = false;
        for t in (4000..6000).step_by(16) {
            for eye in m.figure(t).eyes {
                shortest = shortest.min(eye.height);
                seen |= eye.bow > 11.5;
            }
        }
        assert!(seen && shortest > 23.0, "{shortest}");
    }

    #[test]
    fn thought_changes_and_small_adjustments_do_not_repeat() {
        let mut choices = Choices { seed: 97, last: [255; 9] };
        for family in [Family::Drift, Family::Thought, Family::Release] {
            let mut last = None;
            for _ in 0..500 {
                let next = choices.pick(family, &[5, 3, 2]);
                assert_ne!(last, Some(next));
                last = Some(next);
            }
        }
    }
}
