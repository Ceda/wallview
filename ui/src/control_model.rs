use std::collections::VecDeque;
use std::time::Duration;

use crate::control::{self, Slider, Target};
use crate::control_view::{Controls, Header, Limit, Pressed, Unsaved};
use crate::gesture::Phase;
use crate::reported::{Adjusted, Reported, Voice};
use crate::slider::Scale;

const CONFIRM: Duration = Duration::from_secs(3);
const NOTE: Duration = Duration::from_secs(4);
const LIMIT_HOLD: Duration = Duration::from_millis(1500);
const BRIGHTNESS_INTERVAL: Duration = Duration::from_millis(34);
const VOLUME_INTERVAL: Duration = Duration::from_millis(125);
const TOGGLE_INTERVAL: Duration = Duration::from_millis(500);
const WAKE_FLOOR: Duration = Duration::from_millis(1);
const VOICES: [Voice; control::SEGMENTS] = [Voice::Off, Voice::Button, Voice::WakeWord];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Message {
    Slider { slider: Slider, value: u8, end: bool },
    Auto(bool),
    Mute(bool),
    Voice(Voice),
}

impl Message {
    pub fn json(&self) -> String {
        match self {
            Message::Slider { slider, value, end } => {
                let control = if *slider == Slider::Brightness { "brightness" } else { "volume" };
                let phase = if *end { "end" } else { "drag" };
                format!(r#"{{"type":"set","control":"{control}","value":{value},"phase":"{phase}"}}"#)
            }
            Message::Auto(on) => format!(r#"{{"type":"set","control":"auto_brightness","value":{on}}}"#),
            Message::Mute(on) => format!(r#"{{"type":"set","control":"microphone_mute","value":{on}}}"#),
            Message::Voice(voice) => format!(r#"{{"type":"set","control":"voice_mode","value":"{}"}}"#, voice.key()),
        }
    }

    fn lane(&self) -> Lane {
        match self {
            Message::Auto(_) => Lane::Auto,
            _ => Lane::Voice,
        }
    }

    fn control(&self) -> u8 {
        match self {
            Message::Auto(_) => 0,
            Message::Mute(_) => 1,
            Message::Voice(_) => 2,
            Message::Slider { .. } => 3,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Touch {
    None,
    Slider(Slider),
    Press(Target),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lane {
    Auto,
    Voice,
}

#[derive(Clone, Copy, Debug)]
struct Pending<T> {
    target: T,
    since: Duration,
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    from: f64,
    fill: f64,
    value: u8,
    sent: Option<(u8, Duration)>,
}

#[derive(Default)]
struct Track {
    held: Option<u8>,
    drag: Option<Drag>,
    pending: Option<Pending<u8>>,
    note_until: Option<Duration>,
}

#[derive(Default)]
struct Queue {
    sent_at: Option<Duration>,
    waiting: VecDeque<Message>,
}

impl Queue {
    fn ready(&self, now: Duration) -> bool {
        self.sent_at.is_none_or(|at| now >= at + TOGGLE_INTERVAL)
    }
}

#[derive(Clone, Copy, Debug)]
struct LimitNote {
    kind: Limit,
    until: Option<Duration>,
}

#[derive(Clone, Copy, Debug)]
struct Request<T> {
    target: T,
    clears_adjustment: bool,
    since: Duration,
}

#[derive(Default)]
pub struct Model {
    reported: Option<Reported>,
    brightness: Track,
    volume: Track,
    auto: Option<Request<bool>>,
    auto_note: Option<Duration>,
    voice: Option<Pending<Voice>>,
    voice_note: Option<Duration>,
    mute: Option<Pending<bool>>,
    mute_note: Option<Duration>,
    limit: Option<LimitNote>,
    touch: Option<Touch>,
    auto_queue: Queue,
    voice_queue: Queue,
    outbox: Vec<Message>,
}

fn scale(slider: Slider, reported: &Reported) -> Scale {
    match slider {
        Slider::Brightness => Scale::Brightness(reported.curve),
        Slider::Volume => Scale::Volume,
    }
}

fn limited(reported: &Reported, slider: Slider, value: u8) -> u8 {
    if slider == Slider::Brightness && reported.auto {
        value.clamp(reported.minimum, reported.maximum)
    } else {
        value
    }
}

fn limit_of(reported: &Reported, slider: Slider, value: u8) -> Option<Limit> {
    if slider != Slider::Brightness || !reported.auto {
        None
    } else if value < reported.minimum {
        Some(Limit::Minimum)
    } else if value > reported.maximum {
        Some(Limit::Maximum)
    } else {
        None
    }
}

fn active(until: Option<Duration>, now: Duration) -> bool {
    until.is_some_and(|until| until > now)
}

impl Model {
    pub fn has_state(&self) -> bool {
        self.reported.is_some()
    }

    pub fn disconnected(&mut self) {
        let touch = self.touch;
        let (brightness, volume) = (self.brightness.drag, self.volume.drag);
        *self = Model::default();
        self.touch = touch;
        self.brightness.drag = brightness;
        self.volume.drag = volume;
    }

    pub fn state(&mut self, reported: Reported) {
        self.reported = Some(reported);
        self.settle();
    }

    fn settle(&mut self) {
        let Some(reported) = self.reported else { return };
        for slider in [Slider::Brightness, Slider::Volume] {
            if self.track(slider).pending.is_some_and(|pending| confirmed_slider(&reported, slider, pending.target)) {
                self.track_mut(slider).pending = None;
            }
        }
        if self
            .auto
            .is_some_and(|request| reported.auto == request.target && (!request.clears_adjustment || reported.adjusted == Adjusted::No))
        {
            self.auto = None;
        }
        if self.voice.is_some_and(|pending| reported.voice == pending.target) {
            self.voice = None;
        }
        if self.mute.is_some_and(|pending| reported.muted == pending.target) {
            self.mute = None;
        }
    }

    fn track(&self, slider: Slider) -> &Track {
        match slider {
            Slider::Brightness => &self.brightness,
            Slider::Volume => &self.volume,
        }
    }

    fn track_mut(&mut self, slider: Slider) -> &mut Track {
        match slider {
            Slider::Brightness => &mut self.brightness,
            Slider::Volume => &mut self.volume,
        }
    }

    fn shown(&self, slider: Slider) -> Option<u8> {
        let reported = self.reported.as_ref()?;
        let track = self.track(slider);
        Some(if let Some(drag) = track.drag {
            limited(reported, slider, drag.value)
        } else if let Some(held) = track.held {
            held
        } else if let Some(pending) = track.pending {
            limited(reported, slider, pending.target)
        } else if slider == Slider::Brightness {
            reported.brightness
        } else {
            reported.volume
        })
    }

    fn requested_auto(&self) -> Option<bool> {
        Some(self.auto.map_or(self.reported?.auto, |request| request.target))
    }

    fn requested_mute(&self) -> Option<bool> {
        Some(self.mute.map_or(self.reported?.muted, |pending| pending.target))
    }

    fn requested_voice(&self) -> Option<Voice> {
        Some(self.voice.map_or(self.reported?.voice, |pending| pending.target))
    }

    pub fn touched(&mut self, touch: Touch) {
        self.touch = Some(touch);
        for slider in [Slider::Brightness, Slider::Volume] {
            let held = touch == Touch::Slider(slider);
            if held && self.track(slider).held.is_none() && self.track(slider).drag.is_none() {
                self.track_mut(slider).held = self.shown(slider);
            } else if !held {
                self.track_mut(slider).held = None;
            }
        }
    }

    pub fn slider(&mut self, slider: Slider, phase: Phase, from: f64, x: f64, now: Duration) {
        let Some(reported) = self.reported else { return };
        match phase {
            Phase::Start => {
                let start = self.track(slider).held.or(self.shown(slider)).unwrap_or(0);
                let scale = scale(slider, &reported);
                let track = self.track_mut(slider);
                track.pending = None;
                track.note_until = None;
                track.held = None;
                track.drag = Some(Drag { from, fill: scale.fill(start), value: start, sent: None });
                if slider == Slider::Brightness {
                    self.auto_note = None;
                }
                self.drag_to(slider, x, now);
            }
            Phase::Drag => self.drag_to(slider, x, now),
            Phase::End => self.end_drag(slider, now),
        }
    }

    fn drag_to(&mut self, slider: Slider, x: f64, now: Duration) {
        let Some(reported) = self.reported else { return };
        let Some(drag) = self.track(slider).drag else { return };
        let value = scale(slider, &reported).value_at(drag.fill + (x - drag.from));
        if let Some(drag) = &mut self.track_mut(slider).drag {
            drag.value = value;
        }
        match limit_of(&reported, slider, value) {
            Some(kind) => self.limit = Some(LimitNote { kind, until: None }),
            None => self.release_limit(now),
        }
        self.send_drag(slider, now);
    }

    fn release_limit(&mut self, now: Duration) {
        if let Some(note) = &mut self.limit {
            if note.until.is_none() {
                note.until = Some(now + LIMIT_HOLD);
            }
        }
    }

    fn send_drag(&mut self, slider: Slider, now: Duration) {
        let interval = if slider == Slider::Brightness { BRIGHTNESS_INTERVAL } else { VOLUME_INTERVAL };
        let Some(drag) = self.track(slider).drag else { return };
        let due = drag.sent.is_none_or(|(value, at)| value != drag.value && now >= at + interval);
        if due {
            self.outbox.push(Message::Slider { slider, value: drag.value, end: false });
            if let Some(drag) = &mut self.track_mut(slider).drag {
                drag.sent = Some((drag.value, now));
            }
        }
    }

    fn end_drag(&mut self, slider: Slider, now: Duration) {
        let Some(drag) = self.track_mut(slider).drag.take() else { return };
        self.release_limit(now);
        self.request_slider(slider, drag.value, now);
    }

    fn request_slider(&mut self, slider: Slider, value: u8, now: Duration) {
        self.outbox.push(Message::Slider { slider, value, end: true });
        self.track_mut(slider).note_until = None;
        if slider == Slider::Brightness {
            self.auto_note = None;
        }
        self.track_mut(slider).pending = Some(Pending { target: value, since: now });
        self.settle();
    }

    pub fn finish(&mut self, now: Duration) {
        for slider in [Slider::Brightness, Slider::Volume] {
            self.end_drag(slider, now);
            self.track_mut(slider).held = None;
        }
        self.touch = None;
    }

    pub fn tap(&mut self, target: Target, x: f64, now: Duration) {
        let Some(reported) = self.reported else { return };
        match target {
            Target::Slider(slider) => self.tap_slider(slider, x, now),
            Target::Auto => {
                let clears = reported.auto && reported.adjusted != Adjusted::No && self.auto.is_none();
                let target = clears || !self.requested_auto().unwrap_or(false);
                self.auto = Some(Request { target, clears_adjustment: clears, since: now });
                self.auto_note = None;
                self.brightness.note_until = None;
                self.queue(Message::Auto(target), now);
            }
            Target::Segment(index) => {
                let voice = VOICES[index.min(VOICES.len() - 1)];
                if self.requested_voice() != Some(voice) {
                    self.voice = Some(Pending { target: voice, since: now });
                    self.voice_note = None;
                    self.queue(Message::Voice(voice), now);
                }
            }
            Target::Mute => {
                let target = !self.requested_mute().unwrap_or(false);
                self.mute = Some(Pending { target, since: now });
                self.mute_note = None;
                self.queue(Message::Mute(target), now);
            }
            Target::DisplayOff | Target::Close | Target::Info | Target::Nothing => {}
        }
        self.settle();
    }

    fn tap_slider(&mut self, slider: Slider, x: f64, now: Duration) {
        let Some(reported) = self.reported else { return };
        let Some(current) = self.shown(slider) else { return };
        let scale = scale(slider, &reported);
        let area = if slider == Slider::Brightness { control::BRIGHTNESS } else { control::VOLUME };
        let up = x >= area.x + scale.fill(current);
        let value = scale.step(current, up);
        match limit_of(&reported, slider, value) {
            Some(kind) => self.limit = Some(LimitNote { kind, until: Some(now + LIMIT_HOLD) }),
            None => self.limit = None,
        }
        self.request_slider(slider, value, now);
    }

    fn queue(&mut self, message: Message, now: Duration) {
        let lane = message.lane();
        let queue = if lane == Lane::Auto { &mut self.auto_queue } else { &mut self.voice_queue };
        if message == Message::Mute(true) {
            queue.waiting.retain(|waiting| *waiting != Message::Mute(false));
            queue.sent_at = Some(now);
            self.outbox.push(message);
            return;
        }
        if queue.waiting.back().is_some_and(|waiting| waiting.control() == message.control()) {
            queue.waiting.pop_back();
        }
        queue.waiting.push_back(message);
        self.flush_queue(lane, now);
    }

    fn flush_queue(&mut self, lane: Lane, now: Duration) {
        let queue = if lane == Lane::Auto { &mut self.auto_queue } else { &mut self.voice_queue };
        if queue.ready(now) {
            if let Some(message) = queue.waiting.pop_front() {
                queue.sent_at = Some(now);
                self.outbox.push(message);
            }
        }
    }

    pub fn advance(&mut self, now: Duration) {
        for slider in [Slider::Brightness, Slider::Volume] {
            if let Some(pending) = self.track(slider).pending {
                if now >= pending.since + CONFIRM {
                    let track = self.track_mut(slider);
                    track.pending = None;
                    track.note_until = Some(pending.since + CONFIRM + NOTE);
                }
            }
            if self.track(slider).note_until.is_some_and(|until| until <= now) {
                self.track_mut(slider).note_until = None;
            }
            self.send_drag(slider, now);
        }
        if let Some(request) = self.auto {
            if now >= request.since + CONFIRM {
                self.auto = None;
                self.auto_note = Some(request.since + CONFIRM + NOTE);
            }
        }
        if let Some(pending) = self.voice {
            if now >= pending.since + CONFIRM {
                self.voice = None;
                self.voice_note = Some(pending.since + CONFIRM + NOTE);
            }
        }
        if let Some(pending) = self.mute {
            if now >= pending.since + CONFIRM {
                self.mute = None;
                self.mute_note = Some(pending.since + CONFIRM + NOTE);
            }
        }
        for note in [&mut self.auto_note, &mut self.voice_note, &mut self.mute_note] {
            if note.is_some_and(|until| until <= now) {
                *note = None;
            }
        }
        if self.limit.is_some_and(|note| note.until.is_some_and(|until| until <= now)) {
            self.limit = None;
        }
        self.flush_queue(Lane::Auto, now);
        self.flush_queue(Lane::Voice, now);
    }

    pub fn next_wake(&self, now: Duration) -> Option<Duration> {
        let mut deadlines = Vec::new();
        for (slider, interval) in [(Slider::Brightness, BRIGHTNESS_INTERVAL), (Slider::Volume, VOLUME_INTERVAL)] {
            let track = self.track(slider);
            deadlines.extend(track.pending.map(|pending| pending.since + CONFIRM));
            deadlines.extend(track.note_until);
            if let Some(Drag { value, sent: Some((last, at)), .. }) = track.drag {
                if value != last {
                    deadlines.push(at + interval);
                }
            }
        }
        deadlines.extend(self.auto.map(|request| request.since + CONFIRM));
        deadlines.extend(self.voice.map(|pending| pending.since + CONFIRM));
        deadlines.extend(self.mute.map(|pending| pending.since + CONFIRM));
        deadlines.extend([self.auto_note, self.voice_note, self.mute_note].into_iter().flatten());
        deadlines.extend(self.limit.and_then(|note| note.until));
        for queue in [&self.auto_queue, &self.voice_queue] {
            if let (false, Some(at)) = (queue.waiting.is_empty(), queue.sent_at) {
                deadlines.push(at + TOGGLE_INTERVAL);
            }
        }
        deadlines.into_iter().min().map(|deadline| deadline.saturating_sub(now).max(WAKE_FLOOR))
    }

    pub fn take_messages(&mut self) -> Vec<Message> {
        std::mem::take(&mut self.outbox)
    }

    pub fn controls(&self, now: Duration) -> Option<Controls> {
        let reported = self.reported?;
        let brightness = self.shown(Slider::Brightness)?;
        let volume = self.shown(Slider::Volume)?;
        let unsaved =
            Unsaved { volume: active(self.volume.note_until, now), voice: active(self.voice_note, now), mute: active(self.mute_note, now) };
        let header = if active(self.brightness.note_until, now) || active(self.auto_note, now) {
            Header::NotSaved
        } else {
            match self.limit {
                Some(note) if note.until.is_none_or(|until| until > now) => Header::Limit(note.kind),
                _ => Header::Plain,
            }
        };
        let muted = match self.mute {
            Some(Pending { target: false, .. }) => false,
            _ => reported.muted,
        };
        let pressed = match self.touch {
            Some(Touch::Slider(Slider::Brightness)) if self.brightness.drag.is_none() => Some(Pressed::Brightness),
            Some(Touch::Slider(Slider::Volume)) if self.volume.drag.is_none() => Some(Pressed::Volume),
            Some(Touch::Press(Target::Auto)) => Some(Pressed::Auto),
            Some(Touch::Press(Target::Segment(index))) => Some(Pressed::Segment(index)),
            Some(Touch::Press(Target::Mute)) => Some(Pressed::Mute),
            Some(Touch::Press(Target::Close)) => Some(Pressed::Close),
            _ => None,
        };
        Some(Controls {
            brightness,
            curve: reported.curve,
            auto: self.auto.map_or(reported.auto, |request| request.target),
            adjusted: reported.adjusted,
            volume,
            voice: self.voice.map_or(reported.voice, |pending| pending.target),
            muted,
            header,
            unsaved,
            pressed,
        })
    }
}

fn confirmed_slider(reported: &Reported, slider: Slider, target: u8) -> bool {
    match slider {
        Slider::Brightness => reported.brightness == limited(reported, slider, target),
        Slider::Volume => reported.volume == target,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reported::Curve;

    fn reported() -> Reported {
        Reported {
            brightness: 50,
            auto: false,
            adjusted: Adjusted::No,
            minimum: 10,
            maximum: 80,
            curve: Curve::Perceptual,
            volume: 40,
            voice: Voice::Button,
            muted: false,
        }
    }

    fn at(milliseconds: u64) -> Duration {
        Duration::from_millis(milliseconds)
    }

    fn model_with(reported: Reported) -> Model {
        let mut model = Model::default();
        model.state(reported);
        model
    }

    fn drag(model: &mut Model, slider: Slider, from: f64, xs: &[(f64, u64)]) {
        model.touched(Touch::Slider(slider));
        for (index, (x, time)) in xs.iter().enumerate() {
            let phase = if index == 0 { Phase::Start } else { Phase::Drag };
            model.slider(slider, phase, from, *x, at(*time));
            model.advance(at(*time));
        }
    }

    fn texts(model: &mut Model) -> Vec<String> {
        model.take_messages().iter().map(Message::json).collect()
    }

    #[test]
    fn nothing_is_shown_before_the_first_state() {
        let mut model = Model::default();
        assert_eq!(model.controls(at(0)), None);
        model.tap(Target::Mute, 20.0, at(0));
        model.slider(Slider::Volume, Phase::Start, 100.0, 120.0, at(0));
        assert!(model.take_messages().is_empty());
        model.state(reported());
        assert!(model.controls(at(0)).is_some());
    }

    #[test]
    fn the_sheet_shows_the_reported_state() {
        let model = model_with(Reported { brightness: 70, volume: 12, voice: Voice::WakeWord, muted: true, auto: true, ..reported() });
        let controls = model.controls(at(0)).expect("a state");
        assert_eq!(
            (controls.brightness, controls.volume, controls.voice, controls.muted, controls.auto),
            (70, 12, Voice::WakeWord, true, true)
        );
    }

    #[test]
    fn a_drag_follows_the_finger_relative_to_where_it_landed_and_ends_with_the_last_value() {
        let mut model = model_with(reported());
        let start = Scale::Volume.fill(40);
        drag(&mut model, Slider::Volume, 100.0, &[(110.0, 0), (130.0, 130), (60.0, 260)]);
        let controls = model.controls(at(260)).expect("a state");
        let wanted = Scale::Volume.value_at(start + (60.0 - 100.0));
        assert_eq!(controls.volume, wanted);
        model.slider(Slider::Volume, Phase::End, 100.0, 100.0, at(300));
        let messages = model.take_messages();
        assert_eq!(messages.last(), Some(&Message::Slider { slider: Slider::Volume, value: wanted, end: true }));
        assert!(messages[..messages.len() - 1].iter().all(|message| matches!(message, Message::Slider { end: false, .. })));
    }

    #[test]
    fn drags_keep_to_the_rate_limit_and_the_newest_value_wins() {
        let mut model = model_with(reported());
        model.touched(Touch::Slider(Slider::Brightness));
        model.slider(Slider::Brightness, Phase::Start, 100.0, 104.0, at(0));
        for step in 1..=20u64 {
            model.slider(Slider::Brightness, Phase::Drag, 100.0, 104.0 + step as f64 * 3.0, at(step * 5));
            model.advance(at(step * 5));
        }
        let drags = model.take_messages().len();
        assert!((3..=5).contains(&drags), "{drags} drags in 100 ms at 30 per second");
        model.advance(at(134));
        let last = model.take_messages();
        assert_eq!(last.len(), 1, "the waiting newest value goes out once the interval has passed");
        assert!(model.next_wake(at(134)).is_none_or(|wake| wake > Duration::ZERO));
    }

    #[test]
    fn a_value_that_did_not_change_is_not_sent_again() {
        let mut model = model_with(reported());
        drag(&mut model, Slider::Volume, 100.0, &[(104.0, 0), (104.0, 200), (104.0, 400)]);
        assert_eq!(texts(&mut model).len(), 1);
    }

    #[test]
    fn the_end_is_sent_at_once_and_also_when_the_finger_is_cancelled() {
        let mut model = model_with(reported());
        drag(&mut model, Slider::Brightness, 100.0, &[(110.0, 0), (112.0, 10)]);
        model.take_messages();
        model.finish(at(11));
        let messages = model.take_messages();
        assert_eq!(messages.len(), 1);
        assert!(matches!(messages[0], Message::Slider { slider: Slider::Brightness, end: true, .. }));
        model.finish(at(12));
        assert!(model.take_messages().is_empty());
    }

    #[test]
    fn a_late_state_never_moves_a_slider_under_the_finger() {
        let mut model = model_with(reported());
        model.touched(Touch::Slider(Slider::Volume));
        model.state(Reported { volume: 90, ..reported() });
        assert_eq!(model.controls(at(0)).expect("a state").volume, 40);
        model.slider(Slider::Volume, Phase::Start, 100.0, 110.0, at(0));
        let shown = model.controls(at(0)).expect("a state").volume;
        model.state(Reported { volume: 5, ..reported() });
        assert_eq!(model.controls(at(10)).expect("a state").volume, shown);
    }

    #[test]
    fn a_value_set_on_the_panel_waits_for_the_agent_and_then_follows_it() {
        let mut model = model_with(reported());
        model.tap(Target::Slider(Slider::Volume), 300.0, at(0));
        assert_eq!(texts(&mut model), [r#"{"type":"set","control":"volume","value":45,"phase":"end"}"#]);
        assert_eq!(model.controls(at(100)).expect("a state").volume, 45);
        model.state(Reported { volume: 41, ..reported() });
        assert_eq!(model.controls(at(200)).expect("a state").volume, 45);
        model.state(Reported { volume: 45, ..reported() });
        assert_eq!(model.controls(at(300)).expect("a state").volume, 45);
        model.state(Reported { volume: 20, ..reported() });
        assert_eq!(model.controls(at(400)).expect("a state").volume, 20);
        assert_eq!(model.next_wake(at(400)), None);
    }

    #[test]
    fn a_value_that_is_never_confirmed_returns_and_says_not_saved_for_four_seconds() {
        let mut model = model_with(reported());
        model.tap(Target::Slider(Slider::Volume), 300.0, at(0));
        model.advance(at(2999));
        assert_eq!(model.controls(at(2999)).expect("a state").volume, 45);
        model.advance(at(3000));
        let controls = model.controls(at(3000)).expect("a state");
        assert_eq!((controls.volume, controls.unsaved.volume), (40, true));
        assert_eq!(controls.header, Header::Plain);
        model.advance(at(6999));
        assert!(model.controls(at(6999)).expect("a state").unsaved.volume);
        model.advance(at(7000));
        assert!(!model.controls(at(7000)).expect("a state").unsaved.volume);
        assert_eq!(model.next_wake(at(7000)), None);
    }

    #[test]
    fn brightness_says_not_saved_in_the_line_above_and_so_does_the_auto_chip() {
        let mut model = model_with(reported());
        model.tap(Target::Slider(Slider::Brightness), 300.0, at(0));
        model.advance(at(3000));
        let controls = model.controls(at(3000)).expect("a state");
        assert_eq!((controls.header, controls.brightness), (Header::NotSaved, 50));
        let mut model = model_with(reported());
        model.tap(Target::Auto, 260.0, at(0));
        assert!(model.controls(at(0)).expect("a state").auto);
        model.advance(at(3000));
        assert_eq!(model.controls(at(3000)).expect("a state").header, Header::NotSaved);
        model.advance(at(7000));
        assert_eq!(model.controls(at(7000)).expect("a state").header, Header::Plain);
    }

    #[test]
    fn the_voice_mode_and_mute_say_not_saved_at_their_own_place() {
        let mut model = model_with(reported());
        model.tap(Target::Segment(2), 280.0, at(0));
        assert_eq!(model.controls(at(0)).expect("a state").voice, Voice::WakeWord);
        model.advance(at(3000));
        let controls = model.controls(at(3000)).expect("a state");
        assert_eq!((controls.voice, controls.unsaved), (Voice::Button, Unsaved { voice: true, ..Unsaved::default() }));
        let mut model = model_with(reported());
        model.tap(Target::Mute, 40.0, at(0));
        model.advance(at(3000));
        assert_eq!(model.controls(at(3000)).expect("a state").unsaved, Unsaved { mute: true, ..Unsaved::default() });
    }

    #[test]
    fn muting_is_never_shown_before_the_agent_says_so() {
        let mut model = model_with(reported());
        model.tap(Target::Mute, 40.0, at(0));
        assert_eq!(texts(&mut model), [r#"{"type":"set","control":"microphone_mute","value":true}"#]);
        assert!(!model.controls(at(10)).expect("a state").muted);
        model.advance(at(3000));
        let controls = model.controls(at(3000)).expect("a state");
        assert!(!controls.muted);
        let mut model = model_with(reported());
        model.tap(Target::Mute, 40.0, at(0));
        model.state(Reported { muted: true, ..reported() });
        assert!(model.controls(at(10)).expect("a state").muted);
    }

    #[test]
    fn unmuting_shows_at_once_and_a_late_state_cannot_show_it_muted_again_under_a_pending_unmute() {
        let mut model = model_with(Reported { muted: true, ..reported() });
        model.tap(Target::Mute, 40.0, at(0));
        assert!(!model.controls(at(0)).expect("a state").muted);
        model.state(Reported { muted: true, ..reported() });
        assert!(!model.controls(at(100)).expect("a state").muted);
        model.advance(at(3000));
        assert!(model.controls(at(3000)).expect("a state").muted);
    }

    #[test]
    fn a_second_tap_on_mute_takes_back_the_first() {
        let mut model = model_with(Reported { muted: true, ..reported() });
        model.tap(Target::Mute, 40.0, at(0));
        model.tap(Target::Mute, 40.0, at(100));
        assert_eq!(
            texts(&mut model),
            [r#"{"type":"set","control":"microphone_mute","value":false}"#, r#"{"type":"set","control":"microphone_mute","value":true}"#]
        );
    }

    #[test]
    fn muting_skips_the_waiting_line_and_drops_a_waiting_unmute() {
        let mut model = model_with(Reported { muted: true, ..reported() });
        model.tap(Target::Segment(0), 30.0, at(0));
        model.tap(Target::Mute, 40.0, at(100));
        assert_eq!(texts(&mut model), [r#"{"type":"set","control":"voice_mode","value":"off"}"#]);
        model.tap(Target::Mute, 40.0, at(200));
        assert_eq!(texts(&mut model), [r#"{"type":"set","control":"microphone_mute","value":true}"#]);
        model.advance(at(1000));
        assert!(texts(&mut model).is_empty());
    }

    #[test]
    fn toggles_keep_two_a_second_and_their_order() {
        let mut model = model_with(reported());
        model.tap(Target::Segment(0), 30.0, at(0));
        model.tap(Target::Segment(2), 280.0, at(100));
        model.tap(Target::Segment(1), 150.0, at(150));
        assert_eq!(texts(&mut model), [r#"{"type":"set","control":"voice_mode","value":"off"}"#]);
        model.advance(at(499));
        assert!(model.take_messages().is_empty());
        assert_eq!(model.next_wake(at(499)), Some(at(1)));
        model.advance(at(500));
        assert_eq!(texts(&mut model), [r#"{"type":"set","control":"voice_mode","value":"button"}"#]);
    }

    #[test]
    fn a_tap_on_the_voice_mode_that_is_already_set_sends_nothing() {
        let mut model = model_with(reported());
        model.tap(Target::Segment(1), 150.0, at(0));
        assert!(model.take_messages().is_empty());
    }

    #[test]
    fn the_auto_chip_turns_auto_off_and_on_and_clears_an_adjustment() {
        let mut model = model_with(Reported { auto: true, ..reported() });
        model.tap(Target::Auto, 260.0, at(0));
        assert_eq!(texts(&mut model), [r#"{"type":"set","control":"auto_brightness","value":false}"#]);
        model.state(reported());
        assert!(!model.controls(at(10)).expect("a state").auto);
        model.tap(Target::Auto, 260.0, at(1000));
        assert_eq!(texts(&mut model), [r#"{"type":"set","control":"auto_brightness","value":true}"#]);
        let adjusted = Reported { auto: true, adjusted: Adjusted::Up, brightness: 70, ..reported() };
        let mut model = model_with(adjusted);
        model.tap(Target::Auto, 260.0, at(0));
        assert_eq!(texts(&mut model), [r#"{"type":"set","control":"auto_brightness","value":true}"#]);
        model.state(Reported { adjusted: Adjusted::No, brightness: 40, ..adjusted });
        model.advance(at(3000));
        assert_eq!(model.controls(at(3000)).expect("a state").header, Header::Plain);
    }

    #[test]
    fn a_tap_moves_one_step_towards_the_touch() {
        let mut model = model_with(Reported { curve: Curve::Perceptual, brightness: 50, ..reported() });
        let edge = control::BRIGHTNESS.x + Scale::Brightness(Curve::Perceptual).fill(50);
        model.tap(Target::Slider(Slider::Brightness), edge - 20.0, at(0));
        let down = model.take_messages();
        assert!(matches!(down[..], [Message::Slider { value, end: true, .. }] if value < 50));
        let mut model = model_with(Reported { curve: Curve::Perceptual, brightness: 50, ..reported() });
        model.tap(Target::Slider(Slider::Brightness), edge + 20.0, at(0));
        assert!(matches!(model.take_messages()[..], [Message::Slider { value, end: true, .. }] if value > 50));
    }

    #[test]
    fn with_auto_on_the_shown_value_stops_at_the_limits_and_the_line_above_says_so_for_a_moment_after() {
        let mut model = model_with(Reported { auto: true, brightness: 70, ..reported() });
        model.touched(Touch::Slider(Slider::Brightness));
        model.slider(Slider::Brightness, Phase::Start, 100.0, 106.0, at(0));
        model.slider(Slider::Brightness, Phase::Drag, 100.0, 200.0, at(50));
        let controls = model.controls(at(50)).expect("a state");
        assert_eq!((controls.brightness, controls.header), (80, Header::Limit(Limit::Maximum)));
        let sent = model.take_messages();
        assert!(matches!(sent.last(), Some(Message::Slider { value, end: false, .. }) if *value > 80));
        model.slider(Slider::Brightness, Phase::End, 100.0, 100.0, at(100));
        assert!(matches!(model.take_messages().last(), Some(Message::Slider { value, end: true, .. }) if *value > 80));
        model.state(Reported { auto: true, brightness: 80, ..reported() });
        assert_eq!(model.controls(at(1599)).expect("a state").header, Header::Limit(Limit::Maximum));
        model.advance(at(1600));
        assert_eq!(model.controls(at(1600)).expect("a state").header, Header::Plain);
        assert_eq!(model.next_wake(at(1600)), None);
    }

    #[test]
    fn a_tap_at_the_limit_shows_it_and_without_auto_there_is_no_limit() {
        let mut model = model_with(Reported { auto: true, brightness: 80, curve: Curve::Perceptual, ..reported() });
        let edge = control::BRIGHTNESS.x + Scale::Brightness(Curve::Perceptual).fill(80);
        model.tap(Target::Slider(Slider::Brightness), edge + 10.0, at(0));
        assert_eq!(model.controls(at(0)).expect("a state").header, Header::Limit(Limit::Maximum));
        assert_eq!(model.controls(at(0)).expect("a state").brightness, 80);
        let mut manual = model_with(Reported { brightness: 99, curve: Curve::Perceptual, ..reported() });
        manual.touched(Touch::Slider(Slider::Brightness));
        manual.slider(Slider::Brightness, Phase::Start, 100.0, 108.0, at(0));
        manual.slider(Slider::Brightness, Phase::Drag, 100.0, 300.0, at(50));
        assert_eq!(manual.controls(at(50)).expect("a state").header, Header::Plain);
    }

    #[test]
    fn losing_the_agent_forgets_everything_but_the_finger() {
        let mut model = model_with(reported());
        model.tap(Target::Mute, 40.0, at(0));
        model.tap(Target::Slider(Slider::Volume), 300.0, at(10));
        model.touched(Touch::Slider(Slider::Brightness));
        model.slider(Slider::Brightness, Phase::Start, 100.0, 110.0, at(20));
        model.disconnected();
        assert_eq!(model.controls(at(30)), None);
        assert!(!model.has_state());
        assert!(model.take_messages().is_empty());
        assert_eq!(model.next_wake(at(30)), None);
        model.state(Reported { muted: false, volume: 77, ..reported() });
        let controls = model.controls(at(40)).expect("a state");
        assert_eq!((controls.volume, controls.muted, controls.unsaved), (77, false, Unsaved::default()));
    }

    #[test]
    fn a_refused_request_ends_in_the_state_the_agent_reports() {
        let mut model = model_with(reported());
        model.tap(Target::Slider(Slider::Volume), 300.0, at(0));
        model.state(reported());
        assert_eq!(model.controls(at(100)).expect("a state").volume, 45);
        model.advance(at(3000));
        model.state(reported());
        let controls = model.controls(at(3001)).expect("a state");
        assert_eq!(controls.volume, 40);
    }

    #[test]
    fn the_pressed_state_follows_the_finger_until_the_slider_slides() {
        let mut model = model_with(reported());
        model.touched(Touch::Press(Target::Mute));
        assert_eq!(model.controls(at(0)).expect("a state").pressed, Some(Pressed::Mute));
        model.touched(Touch::Slider(Slider::Volume));
        assert_eq!(model.controls(at(0)).expect("a state").pressed, Some(Pressed::Volume));
        model.slider(Slider::Volume, Phase::Start, 100.0, 110.0, at(0));
        assert_eq!(model.controls(at(0)).expect("a state").pressed, None);
        model.touched(Touch::Press(Target::DisplayOff));
        assert_eq!(model.controls(at(0)).expect("a state").pressed, None);
        model.touched(Touch::None);
        assert_eq!(model.controls(at(0)).expect("a state").pressed, None);
    }
}
