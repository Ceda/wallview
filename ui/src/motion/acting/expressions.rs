use super::{hit, mix, ramp, Pair};
use crate::motion::expression::{Cue, Emotion, Strength};

#[derive(Clone, Copy, Debug)]
pub(super) struct Performance {
    pub cue: Cue,
    pub since: u64,
    pub joined: bool,
}

impl Performance {
    pub fn dim(self, now: u64) -> f32 {
        if self.cue.emotion == Emotion::Hushed {
            0.33 * hit((now - self.since) as f32, 0.0, 440.0, 1640.0, 3090.0)
        } else {
            0.0
        }
    }

    pub fn play(self, pair: &mut Pair, now: u64, beat: f32, tail: f32, level: f32) {
        let t = (now - self.since) as f32;
        let strong = self.cue.strength == Strength::Strong;
        match self.cue.emotion {
            Emotion::Pleased => pair.pleased(t, strong),
            Emotion::Excited => {
                let dip = hit(t, 0.0, 85.0, 85.0, 210.0);
                let lift = hit(t, 85.0, 247.0, 421.0, 860.0);
                pair.y += 6.0 * dip - (13.0 + 2.0 * beat) * lift;
                pair.height += 12.0 * lift - 16.0 * dip;
                pair.width += 6.0 * lift;
                pair.bow += 4.0 * lift;
                pair.gap += 5.0 * lift;
            }
            Emotion::Laughing => {
                let grin = hit(t, 0.0, 206.0, 630.0, 1030.0);
                let bounce = hit(t, 56.0, 196.0, 196.0, 376.0) + 0.75 * hit(t, 380.0, 520.0, 520.0, 733.0);
                pair.height = mix(pair.height, 40.0 - 9.0 * bounce, grin);
                pair.y -= 5.0 * grin + 8.0 * bounce;
                pair.bow += 14.0 * grin;
                pair.width += 6.0 * grin;
                pair.difference *= 1.0 - 0.85 * grin;
            }
            Emotion::Sighing => {
                let breath = hit(t, 0.0, 165.0, 165.0, 390.0);
                let settle = hit(t, 170.0, 565.0, 685.0, 1340.0);
                pair.y += 11.0 * settle - 4.0 * breath;
                pair.height = mix(pair.height, 54.0, settle);
                pair.slope += 6.0 * settle;
                pair.cap += 0.18 * settle;
            }
            Emotion::Curious => pair.curious(t, pair.lead, beat),
            Emotion::Amazed => pair.amazed(t, strong, beat),
            Emotion::Sorry => pair.sorry(t, strong, beat, tail, level),
            Emotion::Hushed => pair.hushed(t, strong, beat, tail, level, self.joined),
        }
    }
}

impl Pair {
    fn pleased(&mut self, t: f32, strong: bool) {
        let b = if strong { hit(t, 73.0, 253.0, 526.0, 959.0) } else { hit(t, 85.0, 260.0, 440.0, 780.0) };
        let pre = hit(t, 0.0, 66.0, 66.0, 182.0);
        let echo = if strong { hit(t, 342.0, 440.0, 440.0, 596.0) } else { 0.0 };
        self.height = mix(self.height, if strong { 23.0 } else { 35.0 }, b) + 5.0 * pre + 4.0 * echo;
        self.width += (if strong { 9.0 } else { 5.0 }) * b;
        self.bow = (if strong { 18.0 } else { 12.5 }) * b * b + hit(t, 0.0, 110.0, 720.0, 940.0);
        self.difference *= 1.0 - 0.76 * b;
        self.y -= b * (if strong { 12.0 } else { 8.0 }) + 2.0 * pre - 5.0 * echo;
        if strong {
            self.y -= 4.0 * hit(t, 474.0, 585.0, 585.0, 788.0);
        }
        self.roll += 3.0 * self.lead * b;
        self.cap = 0.06 * b;
        self.stretch *= 1.0 - 0.9 * b;
        self.gaze *= 1.0 - 0.8 * b;
    }

    fn amazed(&mut self, t: f32, strong: bool, beat: f32) {
        let gather = hit(t, 0.0, 115.0, 115.0, 214.0);
        let b = hit(t, 115.0, 230.0, 613.0, 1124.0);
        let settle = hit(t, 425.0, 522.0, 522.0, 670.0);
        let echo = hit(t, 555.0, 677.0, 677.0, 900.0);
        let z = if strong { 1.0 } else { 0.65 };
        self.y = mix(self.y, -21.0 * z + 5.0 * settle - 3.0 * echo - 2.0 * beat, b) + 11.0 * gather;
        self.height = mix(self.height, (if strong { 137.0 } else { 124.0 }) - 4.0 * settle + 2.0 * echo, b) - 24.0 * gather;
        self.gap += (if strong { 22.0 } else { 18.0 }) * b - 5.0 * z * gather;
        self.width += (if strong { 18.0 } else { 16.0 }) * b + 3.0 * z * gather;
        self.roll = mix(self.roll, self.lead * (1.9 * echo - 1.6 * settle), b);
        self.difference *= 1.0 - 0.89 * b;
        self.stretch *= 1.0 - b;
        self.gaze *= 1.0 - b;
    }

    fn sorry(&mut self, t: f32, strong: bool, beat: f32, tail: f32, level: f32) {
        let catch = hit(t, 0.0, 88.0, 88.0, 228.0);
        let b = hit(t, 53.0, 300.0, 875.0, 1630.0);
        let look = hit(t, 562.0, 794.0, 794.0, 1213.0);
        let z = if strong { 1.0 } else { 0.69 };
        let carry = ramp(t, 495.0, 815.0);
        let sympathy = carry * (1.0 - b);
        self.y = mix(self.y, self.y * 0.43 + 7.0 + tail * 2.0, sympathy);
        self.height = mix(self.height, 49.0 + 2.0 * level - 2.0 * tail, carry);
        self.width += 5.0 * sympathy;
        self.difference *= 1.0 - 0.6 * sympathy;
        self.gaze *= 1.0 - 0.63 * sympathy;
        self.stretch *= 1.0 - 0.48 * sympathy;
        self.x = mix(self.x, -self.lead * (4.4 - 3.0 * look), b);
        self.y = mix(self.y, z * (22.0 - 8.0 * look + 3.2 * tail - 2.0 * beat), b) - 3.4 * catch;
        self.height = mix(self.height, (if strong { 31.0 } else { 39.0 }) + 4.0 * look + 2.0 * level, b);
        self.width += 7.0 * b;
        self.gap -= b * if strong { 5.0 } else { 3.0 };
        self.slope = (if strong { 23.0 } else { 18.0 }) * b + 12.5 * sympathy;
        self.bow = -1.85 * b - 1.6 * sympathy;
        self.cap = 0.13 * b + 0.1 * sympathy;
        self.roll = mix(self.roll, self.lead * (2.0 - 3.5 * look), b);
        self.difference = mix(self.difference, self.lead * (2.0 + 3.5 * look), b);
        self.gaze *= 1.0 - 0.93 * b;
        self.stretch *= 1.0 - 0.89 * b;
    }

    fn hushed(&mut self, t: f32, strong: bool, beat: f32, tail: f32, level: f32, joined: bool) {
        let mut b = hit(t, 30.0, 440.0, 1370.0, 2090.0);
        let breath = hit(t, 435.0, 1080.0, 1080.0, 1800.0);
        let z = if strong { 1.0 } else { 0.66 };
        b += 0.53 * (1.0 - b) * hit(t, 650.0, 1100.0, 2760.0, 4140.0);
        if joined {
            b += 0.72 * (1.0 - b) * (1.0 - ramp(t, 0.0, 230.0));
        }
        self.x = mix(self.x, self.lead * (4.5 - 2.0 * breath), b);
        self.y = mix(self.y, z * (14.0 + 3.0 * breath) - 1.9 * beat + tail * 2.0, b);
        self.height = mix(self.height, (if strong { 39.0 } else { 45.0 }) + 2.0 * level + 1.5 * breath, b);
        self.gap -= b * ((if strong { 15.0 } else { 12.0 }) + breath * 1.6);
        self.width += 2.0 * b;
        self.difference = mix(self.difference, 0.6 * self.lead, b);
        self.bow = b * 1.1;
        self.roll = mix(self.roll, -self.lead * 0.45, b);
        self.cap = 0.33 * b;
        self.lean = self.lead * 0.4 * b;
        self.stretch *= 1.0 - 0.86 * b;
        self.gaze *= 1.0 - 0.95 * b;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::acting::Actor;
    use crate::voice::Pose;
    use Emotion::*;
    use Strength::*;

    fn pair(emotion: Emotion, strength: Strength, at: u64) -> Pair {
        let mut p = Pair::new(1.0);
        Performance { cue: Cue { emotion, strength }, since: 0, joined: false }.play(&mut p, at, 0.0, 0.0, 0.0);
        p
    }

    #[test]
    fn the_corrected_key_drawings_have_different_silhouettes() {
        let light = pair(Pleased, Light, 340);
        assert_eq!((light.width, light.height, light.bow), (65.0, 35.0, 13.5));
        assert!(pair(Pleased, Strong, 340).height < light.height);
        assert!(pair(Amazed, Light, 115).height < 90.0);
        for (strength, width, gap) in [(Light, 76.0, 78.0), (Strong, 78.0, 82.0)] {
            let surprise = pair(Amazed, strength, 580);
            assert_eq!((surprise.width, surprise.gap), (width, gap));
        }
        let question = pair(Curious, Light, 500);
        assert!(question.difference > 25.0 && question.roll < -11.0);
        let regret = pair(Sorry, Light, 400);
        assert_eq!((regret.height, regret.slope), (39.0, 18.0));
        for t in (820..9300).step_by(17) {
            let rest = pair(Sorry, Light, t);
            assert!(rest.slope >= 12.49 && rest.height <= 49.1);
        }
        let quiet = pair(Hushed, Strong, 1080);
        assert!(quiet.bow >= 0.0 && quiet.roll.abs() < 1.0 && quiet.gap < 45.0);
        assert_eq!((quiet.height, quiet.cap), (40.5, 0.33));
    }

    #[test]
    fn expressions_never_reset_velocity_or_freeze_the_face() {
        for emotion in [Pleased, Curious, Amazed, Sorry, Hushed, Excited, Laughing, Sighing] {
            let mut actor = Actor::new(Pose::Speaking, 19, 0);
            actor.perform(0, Cue::light(emotion));
            let mut first = actor.eyes(0);
            for t in (1..=7000).step_by(10) {
                actor.step(t, 10.0, 0.0);
                if t % 100 == 91 {
                    let eyes = actor.eyes(t);
                    assert_ne!(eyes, first, "{emotion:?} {t}");
                    first = eyes;
                }
                if t == 3201 {
                    let motors = actor.motors;
                    let pair = actor.eyes(t);
                    actor.perform(t, Cue::light(Hushed));
                    actor.cancel_performance();
                    assert_eq!(motors, actor.motors);
                    assert_eq!(pair, actor.eyes(t));
                }
            }
        }
    }
}
