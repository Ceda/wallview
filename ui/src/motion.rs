#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::collections::VecDeque;

use crate::voice::{Playback, Pose};

pub const CENTRE: (f32, f32) = (240.0, 210.0);
pub const EYE_WIDTH: f32 = 60.0;
pub const EYE_HEIGHT: f32 = 108.0;
pub const ERROR_SQUINT: f32 = 0.36;
pub const EYE_SPACING: f32 = 60.0;
pub const LINE_HEIGHT: f32 = 9.0;
pub const CYAN: [u8; 3] = [34, 211, 238];
const BLUE: [u8; 3] = [10, 132, 255];
const VIOLET: [u8; 3] = [139, 92, 246];
const GREY: [u8; 3] = [148, 163, 184];
const EYE_COLORS: [[u8; 3]; 3] = [[120, 227, 244], [232, 246, 255], [183, 155, 248]];
const EYE_COLORS_GREY: [[u8; 3]; 3] = [[196, 205, 218], [220, 226, 234], [176, 186, 204]];

pub const BACKDROP_IN: u64 = 400;
pub const BACKDROP_OUT_AFTER: u64 = 120;
pub const BACKDROP_OUT: u64 = 350;
const EYES_IN_AFTER: u64 = 40;
const EYES_IN: u64 = 300;
const EYES_OUT: u64 = 170;
const EYES_OUT_AFTER: u64 = 120;
const LABEL_IN: u64 = 150;
const LABEL_OUT: u64 = 150;

const SOUND_LEAD: u64 = 50;
const LEVEL_BLOCK: u64 = 32;
const LEVEL_KEPT: u64 = 64;
const LEVEL_WIRE: (f32, f32) = (-70.0, -10.0);
const LEVEL_IN: (f32, f32) = (-54.0, -12.0);
const LEVEL_OUT: (f32, f32) = (-46.0, -10.0);
const LEVEL_SHAPE: f32 = 1.35;
const MAX_LEVELS: usize = 128;

mod acting;
pub mod expression;
mod light;
mod rhythm;

use acting::Actor;
use expression::{Delivery, Direction, Emotion};
use light::{Fade, Light};
use rhythm::Envelope;

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn ramp(t: f32, start: f32, end: f32) -> f32 {
    let x = ((t - start) / (end - start)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
fn hit(t: f32, start: f32, peak: f32, release: f32, end: f32) -> f32 {
    ramp(t, start, peak) * (1.0 - ramp(t, release, end))
}
fn age(now: u64, since: Option<u64>) -> f32 {
    since.map_or(f32::INFINITY, |t| now.saturating_sub(t) as f32)
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Eye {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub tilt: f32,
    pub bow: f32,
    pub lid: f32,
    pub lean: f32,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Figure {
    pub backdrop: f32,
    pub label: f32,
    pub opacity: f32,
    pub eyes: [Eye; 2],
    pub colors: [[u8; 3]; 3],
    pub band: f32,
    pub glow: [u8; 3],
    pub glow_alpha: f32,
    pub tilted: f32,
    pub halo: f32,
    pub halo_outer: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Microphone,
    Speech,
}

#[derive(Clone, Debug)]
struct Filler {
    at: u64,
    until: u64,
    levels: Vec<u8>,
}

fn wire_to_level(raw: u8, (low, high): (f32, f32)) -> f32 {
    let decibels = LEVEL_WIRE.0 + f32::from(raw) / 255.0 * (LEVEL_WIRE.1 - LEVEL_WIRE.0);
    ((decibels - low) / (high - low)).clamp(0.0, 1.0).powf(LEVEL_SHAPE)
}

fn opens_eyes(pose: Pose) -> bool {
    matches!(pose, Pose::Wake | Pose::Listening | Pose::Announcement | Pose::Timer)
}

fn resting_glow(pose: Pose) -> ([u8; 3], f32) {
    match pose {
        Pose::Wake | Pose::Listening => (CYAN, 0.7),
        Pose::Thinking => (BLUE, 0.7),
        Pose::Speaking | Pose::Announcement => (VIOLET, 0.75),
        Pose::Timer => (VIOLET, 0.7),
        Pose::Error | Pose::Busy => (GREY, 0.5),
        Pose::Unreachable => (GREY, 0.4),
        Pose::MicrophoneOff | Pose::VoiceOff => (GREY, 0.0),
    }
}

fn block_at(levels: &VecDeque<(u64, u8)>, at: u64) -> Option<(u64, u8)> {
    levels.iter().rev().copied().find(|&(start, _)| start <= at).filter(|&(start, _)| at - start < LEVEL_KEPT)
}

fn heard_at(levels: &VecDeque<(u64, u8)>, at: u64) -> Option<u8> {
    block_at(levels, at).map(|(_, raw)| raw)
}

#[derive(Debug)]
pub struct Motion {
    pose: Pose,
    actor: Actor,
    last: u64,
    leaving: Option<u64>,
    backdrop: Fade,
    opacity: Fade,
    label: Fade,
    next_label: Option<u64>,
    light: Light,
    microphone: VecDeque<(u64, u8)>,
    speech: VecDeque<(u64, u8)>,
    envelope: Envelope,
    run: u64,
    delivery: Delivery,
    filler: Option<Filler>,
}

impl Motion {
    pub fn new(pose: Pose, seed: u64, now: u64) -> Self {
        let mut m = Self {
            pose,
            actor: Actor::new(pose, seed, now),
            last: now,
            leaving: None,
            backdrop: Fade::default(),
            opacity: Fade::default(),
            label: Fade::fixed(1.0),
            next_label: None,
            light: Light::new(pose, now),
            microphone: VecDeque::with_capacity(MAX_LEVELS),
            speech: VecDeque::with_capacity(MAX_LEVELS),
            envelope: Envelope::default(),
            run: 0,
            delivery: Delivery::default(),
            filler: None,
        };
        m.open(now, true);
        m
    }

    fn open(&mut self, now: u64, fresh: bool) {
        self.backdrop.set(now, 1.0, BACKDROP_IN, 0);
        if fresh && opens_eyes(self.pose) {
            self.opacity.set(now, 1.0, EYES_IN, EYES_IN_AFTER);
        } else {
            self.opacity.set(now, 1.0, BACKDROP_IN, 0);
        }
    }

    #[cfg(test)]
    pub fn pose(&self) -> Pose {
        self.pose
    }

    pub fn still(pose: Pose) -> Figure {
        let mut figure = Figure { backdrop: 1.0, opacity: 1.0, label: 1.0, ..Figure::default() };
        let (height, tilt, y) = match pose {
            Pose::Error => (EYE_HEIGHT * ERROR_SQUINT, 15.0, 9.0),
            Pose::MicrophoneOff | Pose::VoiceOff => (LINE_HEIGHT, 0.0, 0.0),
            Pose::Unreachable | Pose::Busy => (64.0, 0.0, 0.0),
            Pose::Thinking => (80.0, 0.0, -21.0),
            _ => (EYE_HEIGHT, 0.0, 0.0),
        };
        figure.eyes = [-1.0, 1.0].map(|side| Eye {
            x: CENTRE.0 + side * EYE_SPACING,
            y: CENTRE.1 + y,
            width: EYE_WIDTH,
            height,
            tilt: side * tilt,
            ..Eye::default()
        });
        figure.tilted = tilt / 15.0;
        Light::new(pose, 0).apply(&mut figure, 1000, true);
        figure
    }

    pub fn show(&mut self, pose: Pose, now: u64) {
        if self.leaving.is_none() && pose == self.pose {
            return;
        }
        self.advance(now);
        let fresh = self.leaving.is_some() && self.opacity.sample(now).0 <= 0.001;
        if matches!(self.pose, Pose::Speaking | Pose::Announcement | Pose::Timer) {
            self.speech.clear();
        }
        self.delivery.stop();
        self.pose = pose;
        if self.leaving.take().is_some() {
            self.open(now, fresh);
            if fresh {
                self.label_appear(now);
            } else {
                self.label.set(now, 1.0, LABEL_IN, 0);
            }
        }
        self.filler = None;
        self.envelope = Envelope::default();
        self.light.change(Some(pose), now);
        self.actor.show(pose, now, fresh);
    }

    pub fn describe(&mut self, chip: Option<crate::voice::Chip>) {
        self.actor.describe(chip);
    }

    pub fn for_run(&mut self, run: u64) {
        if self.run != run {
            self.microphone.clear();
            self.speech.clear();
            self.envelope = Envelope::default();
            self.filler = None;
            self.actor.new_run();
            self.run = run;
            self.delivery = Delivery::default();
        }
    }

    pub fn playback(&mut self, state: Playback, now: u64) {
        self.for_run(state.run);
        self.hold(state.held, now);
        self.delivery.requested = state.reply_requested && !state.held && !self.leaving();
        let answer = state.expression.filter(|_| !state.held && !self.leaving() && self.pose == Pose::Speaking);
        if self.delivery.started && self.delivery.answer != answer && self.delivery.answer.is_some() {
            self.actor.cancel_performance();
        }
        self.delivery.answer = answer;
        if !self.delivery.requested && answer != Some(Emotion::Curious) {
            self.actor.cancel_question();
        }
    }

    pub fn direct(&mut self, run: u64, at: u64, direction: Direction<'_>) {
        if run == self.run && run != 0 && self.pose == Pose::Speaking && !self.leaving() && !self.actor.holding() {
            if !self.delivery.failed && direction.failed() {
                self.actor.cancel_performance();
            }
            self.delivery.schedule(self.last, at, direction);
        }
    }

    pub fn hold(&mut self, held: bool, now: u64) {
        if self.leaving() || !matches!(self.pose, Pose::Timer | Pose::Speaking | Pose::Announcement) || self.actor.holding() == held {
            return;
        }
        self.advance(now);
        self.actor.hold(held, now);
        self.envelope = Envelope::default();
        if held {
            self.delivery.stop();
            self.speech.clear();
        }
    }

    pub fn leave(&mut self, now: u64) {
        if self.leaving() {
            return;
        }
        self.advance(now);
        self.actor.leave(now);
        self.delivery.stop();
        self.leaving = Some(now);
        self.filler = None;
        self.light.change(None, now);
        self.next_label = None;
        self.label.set(now, 0.0, LABEL_OUT, 0);
        self.backdrop.set(now, 0.0, BACKDROP_OUT, BACKDROP_OUT_AFTER);
        let delay = if matches!(self.pose, Pose::VoiceOff | Pose::MicrophoneOff) { 0 } else { EYES_OUT_AFTER };
        self.opacity.set(now, 0.0, EYES_OUT, delay);
        self.speech.clear();
        self.microphone.clear();
    }

    pub fn leaving(&self) -> bool {
        self.leaving.is_some()
    }
    pub fn gone(&self, now: u64) -> bool {
        self.leaving.is_some_and(|t| now >= t + BACKDROP_OUT_AFTER + BACKDROP_OUT)
    }
    pub fn covers(&self, now: u64) -> bool {
        !self.leaving() && self.backdrop.sample(now).0 >= 1.0
    }
    pub fn label_shows(&self, now: u64) -> bool {
        self.label.sample(now).0 > 0.0
    }
    pub fn label_now(&mut self) {
        self.label = Fade::fixed(1.0);
        self.next_label = None;
    }
    pub fn label_appear(&mut self, now: u64) {
        self.label = Fade::default();
        self.label.set(now, 1.0, BACKDROP_IN, 0);
        self.next_label = None;
    }
    pub fn label_in(&mut self, now: u64, after_out: u64) {
        if after_out == 0 {
            self.label = Fade::default();
            self.label.set(now, 1.0, LABEL_IN, 0);
            self.next_label = None;
        } else {
            self.label.set(now, 0.0, after_out, 0);
            self.next_label = Some(now + after_out);
        }
    }

    pub fn level(&mut self, source: Source, level: u8, at: u64) {
        let queue = match source {
            Source::Microphone => &mut self.microphone,
            Source::Speech => &mut self.speech,
        };
        if queue.back().is_some_and(|&(t, _)| at < t) {
            return;
        }
        if queue.len() == MAX_LEVELS {
            queue.pop_front();
        }
        queue.push_back((at, level));
    }

    pub fn microphone_closed(&mut self, now: u64) {
        self.microphone.clear();
        self.light.microphone_closed(now);
    }

    pub fn filler(&mut self, at: u64, until: u64, levels: Vec<u8>, now: u64) {
        if self.pose != Pose::Thinking || self.leaving() || until <= now {
            return;
        }
        self.advance(now);
        self.actor.filler(now, until);
        self.filler = Some(Filler { at, until, levels });
    }

    fn filler_level(&self, at: u64) -> f32 {
        let Some(f) = self.filler.as_ref().filter(|f| at >= f.at && at < f.until) else { return 0.0 };
        f.levels.get(((at - f.at) / LEVEL_BLOCK) as usize).map_or(0.0, |x| wire_to_level(*x, LEVEL_OUT))
    }

    fn advance(&mut self, now: u64) {
        if let Some(at) = self.next_label.filter(|&t| t <= now) {
            self.label = Fade::default();
            self.label.set(at, 1.0, LABEL_IN, 0);
            self.next_label = None;
        }
        let output = matches!(self.pose, Pose::Speaking | Pose::Announcement | Pose::Timer);
        self.last = self.last.max(now.saturating_sub(100));
        while self.last < now {
            let dt = (now - self.last).min(8);
            self.last += dt;
            let t = self.last;
            let ahead = t + SOUND_LEAD;
            let mic =
                if self.pose == Pose::Listening { heard_at(&self.microphone, t).map_or(0.0, |x| wire_to_level(x, LEVEL_IN)) } else { 0.0 };
            let present = if output { heard_at(&self.speech, t).map_or(0.0, |x| wire_to_level(x, LEVEL_OUT)) } else { 0.0 };
            if self.pose == Pose::Speaking && !self.leaving() && !self.actor.holding() {
                if let Some(cue) = self.delivery.present(t, present > 0.01) {
                    self.actor.perform(t, cue);
                }
            }
            let value = match self.pose {
                Pose::Speaking | Pose::Announcement => self.envelope.sample(block_at(&self.speech, ahead)),
                Pose::Timer => heard_at(&self.speech, ahead).map_or(0.0, |x| wire_to_level(x, LEVEL_OUT)),
                Pose::Thinking => self.filler_level(ahead),
                _ => mic,
            };
            self.light.step(t, dt as f32, mic, present);
            self.actor.step(t, dt as f32, value);
        }
        for queue in [&mut self.microphone, &mut self.speech] {
            while queue.front().is_some_and(|(at, _)| now.saturating_sub(*at) > LEVEL_KEPT + LEVEL_BLOCK) {
                queue.pop_front();
            }
        }
    }

    pub fn figure(&mut self, now: u64) -> Figure {
        self.advance(now);
        let eyes = self.actor.eyes(now);
        let mut figure = Figure {
            eyes,
            backdrop: self.backdrop.sample(now).0,
            opacity: self.opacity.sample(now).0,
            label: self.label.sample(now).0,
            tilted: ((eyes[0].tilt.abs() - 2.0) / 15.0).clamp(0.0, 1.0),
            ..Figure::default()
        };
        self.light.apply(&mut figure, now, false);
        figure.glow_alpha *= 1.0 - self.actor.dim();
        figure
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POSES: [Pose; 11] = [
        Pose::Wake,
        Pose::Listening,
        Pose::Thinking,
        Pose::Speaking,
        Pose::Announcement,
        Pose::Timer,
        Pose::Error,
        Pose::Unreachable,
        Pose::MicrophoneOff,
        Pose::VoiceOff,
        Pose::Busy,
    ];
    const START: u64 = 1_000_000;
    const SECOND: usize = 63;

    fn run(motion: &mut Motion, from: u64, to: u64) -> Vec<Figure> {
        (from..=to).step_by(16).map(|at| motion.figure(at)).collect()
    }

    fn moved(a: &Figure, b: &Figure) -> f32 {
        a.eyes
            .iter()
            .zip(&b.eyes)
            .map(|(a, b)| (a.x - b.x).abs().max((a.y - b.y).abs()).max((a.width - b.width).abs()).max((a.height - b.height).abs()))
            .fold(0.0, f32::max)
    }

    #[test]
    fn each_live_answer_shapes_the_eyes_only_after_the_first_audible_frame() {
        use crate::voice::{Message, Voice};
        for name in ["excited", "whispers", "laughs", "sighs", "curious"] {
            let line = serde_json::json!({"type":"voice","run":4,"phase":"speaking","expression":name});
            let mut voice = Voice::default();
            voice.apply(Message::parse(&line.to_string()).unwrap(), START, true);
            let mut actor = Motion::new(Pose::Speaking, 19, START);
            let mut neutral = Motion::new(Pose::Speaking, 19, START);
            actor.playback(voice.playback(START), START);
            neutral.playback(Playback { run: 4, ..Playback::default() }, START);
            for motion in [&mut actor, &mut neutral] {
                motion.level(Source::Speech, 0, START + 128);
                motion.level(Source::Speech, 191, START + 180);
            }
            assert_eq!(moved(&actor.figure(START + 179), &neutral.figure(START + 179)), 0.0);
            let change = (180..700).step_by(16).map(|t| moved(&actor.figure(START + t), &neutral.figure(START + t))).fold(0.0, f32::max);
            assert!(change > 1.0, "{name} produced no visible change");
            let previous = actor.figure(START + 700).eyes;
            actor.playback(Playback { run: 4, ..Playback::default() }, START + 700);
            assert_eq!(previous, actor.figure(START + 700).eyes);
        }
    }

    #[test]
    fn a_question_starts_once_on_the_presented_voice_and_cancels_without_a_jump() {
        let mut m = Motion::new(Pose::Speaking, 19, START);
        let question = Playback { run: 4, reply_requested: true, ..Playback::default() };
        m.playback(question, START);
        m.level(Source::Speech, 0, START + 128);
        m.level(Source::Speech, 191, START + 180);
        m.figure(START + 179);
        assert!(!m.delivery.started);
        m.figure(START + 180);
        assert!(m.delivery.started);
        let pair = m.figure(START + 720).eyes;
        assert!((pair[0].height - pair[1].height).abs() > 38.0);
        let cancel = Playback { reply_requested: false, ..question };
        m.playback(cancel, START + 720);
        assert_eq!(pair, m.figure(START + 720).eyes);
        m.playback(question, START + 721);
        m.level(Source::Speech, 191, START + 800);
        let rest = m.figure(START + 1360).eyes;
        assert!((rest[0].height - rest[1].height).abs() < 25.0);
    }

    #[test]
    fn a_late_request_or_future_audio_from_another_run_cannot_trigger_a_question() {
        let mut m = Motion::new(Pose::Speaking, 19, START);
        m.for_run(4);
        m.level(Source::Speech, 164, START + 600);
        m.for_run(5);
        m.figure(START + 611);
        assert!(!m.delivery.started);
        m.level(Source::Speech, 180, START + 640);
        m.figure(START + 660);
        assert!(m.delivery.started);
        m.playback(Playback { run: 5, reply_requested: true, ..Playback::default() }, START + 700);
        let pair = m.figure(START + 1240).eyes;
        assert!((pair[0].height - pair[1].height).abs() < 25.0);
    }

    #[test]
    fn expressive_clips_require_live_speech_and_the_right_run_and_dim_without_flicker() {
        use expression::{Cue, Emotion, Evidence, Strength};
        let cue =
            Direction { author: Some(Cue { emotion: Emotion::Hushed, strength: Strength::Strong }), evidence: Evidence::CertifiedDelivery };
        let mut m = Motion::new(Pose::Speaking, 7, START);
        m.for_run(11);
        m.direct(10, START + 32, cue);
        m.level(Source::Speech, 192, START + 32);
        run(&mut m, START, START + 1000);
        assert_eq!(m.actor.dim(), 0.0);
        m.direct(11, START + 1130, cue);
        run(&mut m, START + 1000, START + 1600);
        assert_eq!(m.actor.dim(), 0.0);
        m.direct(11, START + 1800, cue);
        m.level(Source::Speech, 188, START + 1800);
        run(&mut m, START + 1600, START + 2550);
        assert!(m.actor.dim() > 0.31);
        let before = m.figure(START + 2550);
        m.leave(START + 2550);
        assert_eq!(m.figure(START + 2550).glow_alpha, before.glow_alpha);
        assert_eq!(m.figure(START + 2550).eyes, before.eyes);
        m.show(Pose::Speaking, START + 2600);
        m.for_run(12);
        run(&mut m, START + 2600, START + 3200);
        assert!(m.actor.dim() < 0.001);
    }

    fn stillest(frames: &[Figure]) -> f32 {
        frames
            .windows(SECOND)
            .map(|window| window.iter().map(|frame| moved(&window[0], frame)).fold(0.0, f32::max))
            .fold(f32::MAX, f32::min)
    }

    #[test]
    fn no_pose_ever_stands_still() {
        for pose in POSES {
            for seed in 1..6 {
                let mut motion = Motion::new(pose, seed, START);
                let frames = run(&mut motion, START, START + 30_000);
                let least = stillest(&frames[60..]);
                assert!(least >= 2.5, "{pose:?} seed {seed}: {least} px in a second");
            }
        }
    }

    #[test]
    fn no_hundred_milliseconds_are_static_even_in_silent_holds() {
        for pose in POSES {
            let mut m = Motion::new(pose, 97, START);
            for t in (START..START + 20_000).step_by(100) {
                if t == START + 9_000 {
                    m.hold(true, t);
                }
                let first = m.figure(t);
                let mut largest = 0.0_f32;
                for offset in [17, 33, 50, 67, 83, 100] {
                    largest = largest.max(moved(&first, &m.figure(t + offset)));
                }
                assert!(largest > 0.001, "{pose:?} at {t}");
            }
        }
    }

    #[test]
    fn reversal_preserves_opacity_and_its_derivative() {
        let mut m = Motion::new(Pose::Listening, 11, 0);
        for (now, leaving) in [(140, true), (167, false), (422, true), (580, false)] {
            let values = [m.opacity.sample(now), m.backdrop.sample(now)];
            if leaving {
                m.leave(now);
            } else {
                m.show(Pose::Wake, now);
            }
            assert_eq!([m.opacity.sample(now), m.backdrop.sample(now)], values);
        }
    }

    #[test]
    fn the_eyes_stay_alive_after_any_change_of_pose() {
        for from in POSES {
            for to in POSES {
                let mut motion = Motion::new(from, 4, START);
                run(&mut motion, START, START + 1_500);
                motion.show(to, START + 1_504);
                let frames = run(&mut motion, START + 1_504, START + 8_000);
                let least = stillest(&frames);
                assert!(least >= 2.5, "{from:?} to {to:?}: {least} px in a second");
            }
        }
    }

    #[test]
    fn a_listening_face_cocks_its_head_to_both_sides() {
        let mut motion = Motion::new(Pose::Listening, 2, START);
        let frames = run(&mut motion, START + 16, START + 20_000);
        let taller: Vec<f32> = frames[60..].iter().map(|frame| frame.eyes[1].height - frame.eyes[0].height).collect();
        assert!(taller.iter().any(|difference| *difference > 14.0), "{taller:?}");
        assert!(taller.iter().any(|difference| *difference < -14.0), "{taller:?}");
    }

    #[test]
    fn a_refusal_shakes_the_head_once() {
        for pose in [Pose::Error, Pose::Unreachable, Pose::Busy] {
            let mut motion = Motion::new(Pose::Listening, 1, START);
            run(&mut motion, START, START + 1_000);
            motion.show(pose, START + 1_000);
            let middle: Vec<f32> =
                run(&mut motion, START + 1_000, START + 2_100).iter().map(|frame| (frame.eyes[0].x + frame.eyes[1].x) / 2.0).collect();
            let turns = middle.windows(3).filter(|at| (at[1] - at[0]) * (at[2] - at[1]) < 0.0).count();
            assert!(turns >= 3, "{pose:?}: {turns} turns");
        }
    }

    #[test]
    fn the_eyes_widen_before_they_close_to_leave() {
        let mut motion = Motion::new(Pose::Wake, 1, START);
        motion.actor.blink_at = u64::MAX;
        run(&mut motion, START, START + 2_000);
        let resting = motion.figure(START + 2_000).eyes[0].height;
        motion.leave(START + 2_000);
        let frames = run(&mut motion, START + 2_000, START + 2_208);
        let tallest = frames.iter().map(|frame| frame.eyes[0].height).fold(0.0, f32::max);
        assert!(tallest > resting + 2.0, "{tallest} {resting}");
        assert!(frames.last().expect("frames").eyes[0].height < 20.0);
    }

    #[test]
    fn the_eyes_rise_into_place_when_they_wake() {
        let mut motion = Motion::new(Pose::Wake, 1, START);
        let sunk = motion.figure(START + 16).eyes[0].y;
        let woken = motion.figure(START + 700).eyes[0].y;
        assert!(sunk > woken + 4.0, "{sunk} {woken}");
    }

    #[test]
    fn one_eye_blinks_a_little_after_the_other() {
        let mut motion = Motion::new(Pose::Wake, 1, START);
        run(&mut motion, START, START + 1_000);
        motion.actor.blink_at = START + 1_000;
        let frames = run(&mut motion, START + 1_000, START + 1_200);
        assert!(frames.iter().any(|frame| (frame.eyes[0].height - frame.eyes[1].height).abs() > 10.0));
    }

    #[test]
    fn a_change_of_pose_never_jumps() {
        for from in POSES {
            for to in POSES {
                let mut motion = Motion::new(from, 3, START);
                motion.actor.blink_at = u64::MAX;
                let mut frames = run(&mut motion, START, START + 1_500);
                motion.show(to, START + 1_504);
                frames.extend(run(&mut motion, START + 1_504, START + 3_000));
                for pair in frames.windows(2) {
                    assert!(moved(&pair[0], &pair[1]) <= 34.0, "{from:?} to {to:?}: {}", moved(&pair[0], &pair[1]));
                    assert!((pair[0].opacity - pair[1].opacity).abs() <= 0.12, "{from:?} to {to:?}");
                    assert!((pair[0].backdrop - pair[1].backdrop).abs() <= 0.08, "{from:?} to {to:?}");
                }
            }
        }
    }

    #[test]
    fn the_screen_fades_in_like_the_screensaver() {
        for pose in POSES {
            let mut motion = Motion::new(pose, 1, START);
            let first = motion.figure(START);
            assert_eq!((first.backdrop, first.opacity), (0.0, 0.0), "{pose:?}");
            assert!(!motion.covers(START + BACKDROP_IN - 20), "{pose:?}");
            assert!((motion.figure(START + 200).backdrop - 0.5).abs() < 0.02, "{pose:?}");
            let frames = run(&mut motion, START + 208, START + BACKDROP_IN + 16);
            assert!(frames.windows(2).all(|pair| pair[0].backdrop <= pair[1].backdrop), "{pose:?}");
            assert!(motion.covers(START + BACKDROP_IN), "{pose:?}");
        }
    }

    #[test]
    fn the_screen_leaves_with_the_eyes_first_and_then_the_backdrop() {
        for pose in POSES {
            let mut motion = Motion::new(pose, 1, START);
            run(&mut motion, START, START + 2_000);
            motion.leave(START + 2_000);
            let early = motion.figure(START + 2_100);
            assert_eq!(early.backdrop, 1.0, "{pose:?}");
            assert!(!motion.covers(START + 2_100));
            let frames = run(&mut motion, START + 2_100, START + 2_480);
            assert!(frames.windows(2).all(|pair| pair[0].backdrop >= pair[1].backdrop), "{pose:?}");
            let last = motion.figure(START + 2_470);
            assert_eq!((last.backdrop, last.opacity, last.halo), (0.0, 0.0, 0.0), "{pose:?}");
            assert!(motion.gone(START + 2_470) && !motion.gone(START + 2_460));
        }
    }

    #[test]
    fn a_run_that_comes_while_leaving_goes_on_from_where_it_is() {
        let mut motion = Motion::new(Pose::Speaking, 1, START);
        run(&mut motion, START, START + 2_000);
        motion.leave(START + 2_000);
        let before = motion.figure(START + 2_064);
        motion.show(Pose::Wake, START + 2_064);
        let after = motion.figure(START + 2_080);
        assert!(!motion.leaving());
        assert!((before.backdrop - after.backdrop).abs() < 0.08 && moved(&before, &after) < 12.0);
        let mut late = Motion::new(Pose::Speaking, 1, START);
        run(&mut late, START, START + 2_000);
        late.leave(START + 2_000);
        let before = late.figure(START + 2_300);
        late.show(Pose::Wake, START + 2_300);
        let after = late.figure(START + 2_316);
        assert!((before.backdrop - after.backdrop).abs() < 0.08, "{} {}", before.backdrop, after.backdrop);
    }

    #[test]
    fn an_interrupted_entry_or_exit_never_blinks() {
        for pose in POSES {
            for left_after in [32, 80, 200, 600, 2_000] {
                for back_after in [16, 64, 128, 144, 240, 320, 400] {
                    let mut motion = Motion::new(pose, 3, START);
                    motion.actor.blink_at = u64::MAX;
                    let left = START + left_after;
                    let mut frames = run(&mut motion, START, left);
                    motion.leave(left);
                    frames.extend(run(&mut motion, left, left + back_after));
                    motion.show(Pose::Wake, left + back_after);
                    motion.actor.blink_at = u64::MAX;
                    frames.extend(run(&mut motion, left + back_after, left + back_after + 800));
                    for pair in frames.windows(2) {
                        let case = format!("{pose:?} left after {left_after}, back after {back_after}");
                        assert!((pair[0].backdrop - pair[1].backdrop).abs() <= 0.12, "{case}: backdrop");
                        assert!((pair[0].opacity - pair[1].opacity).abs() <= 0.2, "{case}: opacity");
                        if pair[0].opacity > 0.05 && pair[1].opacity > 0.05 {
                            assert!(moved(&pair[0], &pair[1]) <= 34.0, "{case}: {}", moved(&pair[0], &pair[1]));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_level_that_comes_before_the_speaking_pose_is_kept() {
        let mut motion = Motion::new(Pose::Thinking, 1, START);
        run(&mut motion, START, START + 1_000);
        motion.level(Source::Speech, 200, START + 1_100);
        motion.show(Pose::Speaking, START + 1_008);
        assert_eq!(heard_at(&motion.speech, START + 1_100), Some(200));
    }

    #[test]
    fn a_muted_face_moves_without_ever_peeking() {
        for pose in [Pose::MicrophoneOff, Pose::VoiceOff] {
            let frames = run(&mut Motion::new(pose, 1, START), START, START + 20000);
            assert!(frames.iter().flat_map(|frame| frame.eyes).all(|eye| eye.height <= 13.0));
            assert!(frames.windows(7).all(|w| w.iter().any(|f| moved(&w[0], f) > 0.001)));
        }
    }

    #[test]
    fn a_sleeping_face_has_no_halo() {
        for pose in [Pose::MicrophoneOff, Pose::VoiceOff] {
            let mut motion = Motion::new(pose, 1, START);
            let frames = run(&mut motion, START, START + 8_000);
            assert!(frames.iter().all(|frame| frame.halo == 0.0), "{pose:?}");
            let mut motion = Motion::new(Pose::Speaking, 1, START);
            run(&mut motion, START, START + 1_500);
            motion.show(pose, START + 1_504);
            let frames = run(&mut motion, START + 1_504, START + 9_000);
            assert!(frames[SECOND..].iter().all(|frame| frame.halo == 0.0), "Speaking to {pose:?}");
        }
    }

    #[test]
    fn the_eyes_open_from_lines_and_overshoot_a_little() {
        let mut motion = Motion::new(Pose::Wake, 1, START);
        let first = motion.figure(START + 50);
        assert!(first.eyes[0].height < 12.0, "{}", first.eyes[0].height);
        let tallest = run(&mut motion, START + 50, START + 600).iter().map(|frame| frame.eyes[0].height).fold(0.0, f32::max);
        assert!(tallest > EYE_HEIGHT * 1.04 && tallest < EYE_HEIGHT * 1.2, "{tallest}");
    }

    #[test]
    fn the_eyes_blink() {
        for pose in [Pose::Wake, Pose::Listening, Pose::Thinking, Pose::Speaking, Pose::Error, Pose::Unreachable, Pose::Busy] {
            let mut motion = Motion::new(pose, 2, START);
            let heights: Vec<f32> = run(&mut motion, START + 16, START + 20_000).iter().map(|frame| frame.eyes[0].height).collect();
            let resting = heights[100..].iter().copied().fold(0.0, f32::max);
            let shut = heights[100..].iter().filter(|height| **height < resting * 0.4).count();
            assert!(shut >= 3, "{pose:?}: {shut} shut frames of {resting}");
        }
    }

    #[test]
    fn the_listening_eyes_and_halo_follow_the_microphone() {
        let tallest = |level: u8| {
            let mut motion = Motion::new(Pose::Listening, 1, START);
            run(&mut motion, START, START + 1_000);
            for block in 0..30 {
                motion.level(Source::Microphone, level, START + 1_000 + block * LEVEL_BLOCK);
            }
            let frames = run(&mut motion, START + 1_000, START + 1_500);
            let last = frames.last().copied().expect("frames");
            (last.eyes[0].height, last.halo)
        };
        let (quiet, loud) = (tallest(0), tallest(250));
        assert!(loud.0 > quiet.0 + 8.0, "{quiet:?} {loud:?}");
        assert!(loud.1 > quiet.1 + 0.5, "{quiet:?} {loud:?}");
    }

    #[test]
    fn the_speaking_eyes_lead_the_sound() {
        let mut motion = Motion::new(Pose::Speaking, 1, START);
        run(&mut motion, START, START + 1_000);
        let at = START + 1_200;
        for block in 0..10 {
            motion.level(Source::Speech, 250, at + block * LEVEL_BLOCK);
        }
        let mut still = Motion::new(Pose::Speaking, 1, START);
        run(&mut still, START, START + 1_000);
        let spoken = run(&mut motion, START + 1_016, at + 30);
        let silent = run(&mut still, START + 1_016, at + 30);
        assert!(spoken.last().unwrap().eyes[0].y < silent.last().unwrap().eyes[0].y - 3.0);
    }

    #[test]
    fn a_filler_word_turns_the_thinking_eyes_to_the_person_and_back() {
        let mut motion = Motion::new(Pose::Thinking, 1, START);
        run(&mut motion, START, START + 2_000);
        motion.filler(START + 2_080, START + 2_900, vec![220; 26], START + 2_000);
        let frames = run(&mut motion, START + 2_000, START + 2_600);
        let saying = frames.last().unwrap();
        let middle = (saying.eyes[0].x + saying.eyes[1].x) / 2.0;
        assert!((middle - CENTRE.0).abs() < 5.0, "{middle}");
        assert!(saying.eyes[0].y > CENTRE.1 - 20.0, "{}", saying.eyes[0].y);
        let after = run(&mut motion, START + 2_600, START + 3_600);
        assert!(after.last().unwrap().eyes[0].y < CENTRE.1 - 15.0);
    }

    #[test]
    fn the_error_eyes_tilt_only_once_wider_than_tall() {
        let mut motion = Motion::new(Pose::Listening, 1, START);
        run(&mut motion, START, START + 1_000);
        motion.show(Pose::Error, START + 1_000);
        for frame in run(&mut motion, START + 1_000, START + 2_000) {
            for eye in frame.eyes {
                assert!(eye.tilt.abs() < 3.0 || eye.width > eye.height, "{eye:?}");
            }
        }
        let tilted = motion.figure(START + 2_000);
        assert!(tilted.eyes[0].tilt < -10.0 && tilted.eyes[1].tilt > 10.0);
        assert_eq!(motion.pose(), Pose::Error);
    }

    fn assert_continuous(frames: &[Figure], case: &str) {
        for pair in frames.windows(2) {
            if pair[0].opacity <= 0.05 || pair[1].opacity <= 0.05 {
                continue;
            }
            for (before, after) in pair[0].eyes.iter().zip(&pair[1].eyes) {
                let shift = (before.x - after.x).abs().max((before.y - after.y).abs());
                let opened = (before.height - after.height).abs();
                assert!(shift <= 1.5, "{case}: moved {shift} px in a millisecond");
                assert!(opened <= 5.0, "{case}: opened {opened} px in a millisecond");
            }
        }
    }

    fn every_millisecond(motion: &mut Motion, from: u64, to: u64) -> Vec<Figure> {
        (from..=to).map(|at| motion.figure(at)).collect()
    }

    #[test]
    fn the_eyes_never_jump_when_a_cycle_wraps() {
        for pose in POSES {
            let mut motion = Motion::new(pose, 1, START);
            let frames = every_millisecond(&mut motion, START, START + 16_000);
            assert_continuous(&frames, &format!("{pose:?}"));
        }
    }

    #[test]
    fn a_change_of_pose_keeps_the_eyes_where_they_are() {
        for from in POSES {
            for to in POSES {
                for at in [START + 900, START + 2_100] {
                    let mut motion = Motion::new(from, 3, START);
                    motion.actor.blink_at = u64::MAX;
                    run(&mut motion, START, at - 16);
                    let mut frames = every_millisecond(&mut motion, at - 15, at);
                    motion.show(to, at);
                    frames.extend(every_millisecond(&mut motion, at + 1, at + 700));
                    assert_continuous(&frames, &format!("{from:?} to {to:?} at {}", at - START));
                }
            }
        }
    }

    #[test]
    fn a_blink_goes_on_through_leaving_and_a_change_of_pose() {
        for pose in POSES {
            for into in [20, 70, 100, 150] {
                for leaves in [true, false] {
                    let mut motion = Motion::new(pose, 2, START);
                    motion.actor.blink_at = u64::MAX;
                    run(&mut motion, START, START + 1_984);
                    motion.actor.blink_since = Some(START + 2_000 - into);
                    let mut frames = every_millisecond(&mut motion, START + 1_985, START + 2_000);
                    if leaves {
                        motion.leave(START + 2_000);
                    } else {
                        motion.show(Pose::Thinking, START + 2_000);
                    }
                    frames.extend(every_millisecond(&mut motion, START + 2_001, START + 2_400));
                    assert_continuous(&frames, &format!("{pose:?} {into} ms into a blink, leaves {leaves}"));
                }
            }
        }
    }

    #[test]
    fn a_face_that_cuts_in_refusing_shakes_its_head() {
        for pose in [Pose::Error, Pose::Unreachable, Pose::Busy] {
            let mut motion = Motion::new(pose, 1, START);
            let widest = (START..START + 1_500)
                .step_by(16)
                .map(|at| {
                    let eyes = motion.figure(at).eyes;
                    ((eyes[0].x + eyes[1].x) * 0.5 - CENTRE.0).abs()
                })
                .fold(0.0, f32::max);
            assert!(widest > 5.0, "{pose:?}: {widest}");
        }
    }

    #[test]
    fn both_eyes_shut_together_in_a_blink() {
        let mut motion = Motion::new(Pose::Wake, 1, START);
        run(&mut motion, START, START + 992);
        motion.actor.blink_at = START + 1_000;
        let frames = every_millisecond(&mut motion, START + 1_000, START + 1_300);
        let apart = frames.iter().map(|frame| (frame.eyes[0].height - frame.eyes[1].height).abs()).fold(0.0, f32::max);
        let together = frames.iter().filter(|frame| frame.eyes.iter().all(|eye| eye.height < 12.0)).count();
        assert!(apart < 32.0, "{apart} px apart");
        assert!(together >= 16, "{together} ms shut together");
    }

    #[test]
    fn the_gaze_stops_when_leaving() {
        let mut motion = Motion::new(Pose::Wake, 1, START);
        motion.actor.glance_at = START + 1_000;
        run(&mut motion, START, START + 1_088);
        motion.leave(START + 1_100);
        assert!(motion.actor.glance(START + 1_100).iter().all(|v| v.is_finite()));
        assert_eq!(motion.actor.glance(START + 1_100), motion.actor.glance(START + 1_400));
    }

    #[test]
    fn a_filler_word_cut_short_keeps_the_eyes_where_they_are() {
        for cut in [30, 90, 400, 1_000] {
            for leaves in [true, false] {
                let mut motion = Motion::new(Pose::Thinking, 1, START);
                motion.actor.blink_at = u64::MAX;
                run(&mut motion, START, START + 1_984);
                motion.filler(START + 2_050, START + 2_900, vec![220; 26], START + 2_000);
                let mut frames = every_millisecond(&mut motion, START + 1_985, START + 2_000 + cut);
                if leaves {
                    motion.leave(START + 2_000 + cut);
                    frames.extend(every_millisecond(&mut motion, START + 2_001 + cut, START + 2_100 + cut));
                    motion.show(Pose::Listening, START + 2_100 + cut);
                    frames.extend(every_millisecond(&mut motion, START + 2_101 + cut, START + 2_600 + cut));
                } else {
                    motion.show(Pose::Speaking, START + 2_000 + cut);
                    frames.extend(every_millisecond(&mut motion, START + 2_001 + cut, START + 2_600 + cut));
                }
                assert_continuous(&frames, &format!("cut after {cut}, leaves {leaves}"));
            }
        }
    }

    #[test]
    fn a_still_pose_is_the_same_every_time() {
        for pose in POSES {
            assert_eq!(Motion::still(pose), Motion::still(pose), "{pose:?}");
        }
    }
}
