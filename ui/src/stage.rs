#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::time::Duration;

use crate::motion::{Motion, Source};
use crate::voice::Overlay;
use crate::voice_render::{self, Area, Label};

pub const BUFFERS: usize = 2;
const FRAME_FALLBACK: Duration = Duration::from_millis(100);
const BUSY_RETRY: Duration = Duration::from_millis(4);

pub struct Stage {
    motion: Motion,
    overlay: Overlay,
    label: Option<Label>,
    under: Option<Vec<u8>>,
    drawn: [Area; BUFFERS],
    filled: [bool; BUFFERS],
    shown: Area,
    awaiting: Option<(u64, u64)>,
    worst: Duration,
    frames: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Painted {
    pub damage: Area,
    pub labelled: bool,
}

impl Stage {
    pub fn enter(overlay: Overlay, label: Option<Label>, under: Option<Vec<u8>>, seed: u64, now: u64) -> Option<Stage> {
        let pose = overlay.look.as_ref()?.pose;
        Some(Stage {
            motion: Motion::new(pose, seed, now),
            overlay,
            label,
            under,
            drawn: [Area::EMPTY; BUFFERS],
            filled: [false; BUFFERS],
            shown: Area::EMPTY,
            awaiting: None,
            worst: Duration::ZERO,
            frames: 0,
        })
    }

    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    pub fn show(&mut self, overlay: Overlay, label: Option<Label>, now: u64) {
        let Some(pose) = overlay.look.as_ref().map(|look| look.pose) else {
            return;
        };
        self.motion.show(pose, now);
        if overlay.listening_run.is_none() {
            self.motion.microphone_closed(now);
        }
        self.overlay = overlay;
        self.label = label;
        self.filled = [false; BUFFERS];
    }

    pub fn resumes(&self) -> bool {
        self.motion.leaving()
    }

    pub fn leave(&mut self, under: Option<Vec<u8>>, now: u64) {
        if self.motion.leaving() {
            if self.under != under {
                self.under = under;
                self.filled = [false; BUFFERS];
            }
            return;
        }
        self.motion.leave(now);
        if self.overlay.look.as_ref().and_then(|look| look.chip).is_some_and(|chip| chip.listens()) {
            self.label = None;
        }
        self.under = under;
        self.filled = [false; BUFFERS];
    }

    pub fn leaving(&self) -> bool {
        self.motion.leaving()
    }

    pub fn gone(&self, now: u64) -> bool {
        self.motion.gone(now)
    }

    pub fn opaque(&self, now: u64) -> bool {
        self.under.is_some() || self.motion.covers(now)
    }

    pub fn level(&mut self, source: Source, level: u8, at: u64) {
        self.motion.level(source, level, at);
    }

    pub fn filler(&mut self, at: u64, until: u64, levels: Vec<u8>, now: u64) {
        self.motion.filler(at, until, levels, now);
    }

    pub fn due(&self, now: u64) -> bool {
        self.awaiting.is_none_or(|(_, since)| now >= since + FRAME_FALLBACK.as_millis() as u64)
    }

    pub fn wait(&self, now: u64) -> Duration {
        match self.awaiting {
            Some((_, since)) => Duration::from_millis((since + FRAME_FALLBACK.as_millis() as u64).saturating_sub(now)),
            None => BUSY_RETRY,
        }
    }

    pub fn callback(&mut self, serial: u64) {
        if self.awaiting.is_some_and(|(awaited, _)| serial >= awaited) {
            self.awaiting = None;
        }
    }

    pub fn committed(&mut self, serial: u64, now: u64, took: Duration) {
        self.awaiting = Some((serial, now));
        self.worst = self.worst.max(took);
        self.frames += 1;
    }

    pub fn summary(&self) -> String {
        format!("{} frames, the longest {} ms", self.frames, self.worst.as_millis())
    }

    pub fn paint(&mut self, index: usize, target: &mut [u8], now: u64) -> Painted {
        let figure = self.motion.figure(now);
        let label = self.label.as_ref().map(|label| (label, figure.label));
        let content = voice_render::content(&figure, self.label.as_ref());
        let full = !self.filled[index] || figure.backdrop < 1.0;
        let damage = if full { Area::WHOLE } else { content.union(self.shown) };
        let repaint = if full { Area::WHOLE } else { content.union(self.drawn[index]) };
        voice_render::paint(&figure, label, self.under.as_deref(), repaint, target);
        self.filled[index] = figure.backdrop >= 1.0;
        self.drawn[index] = content;
        self.shown = if full { Area::WHOLE } else { content };
        Painted { damage, labelled: label.is_some_and(|(_, alpha)| alpha >= 1.0) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::BACKDROP_IN;
    use crate::voice::{Chip, Look, Pose};
    use crate::voice_render::BUFFER_BYTES;

    fn listening() -> Overlay {
        let look = Look { pose: Pose::Listening, chip: Some(Chip::Listening), words: None };
        Overlay { look: Some(look), badge: None, listening_run: Some(1) }
    }

    fn whole(stage: &mut Stage, at: u64) -> Vec<u8> {
        let mut target = vec![0; BUFFER_BYTES];
        stage.paint(0, &mut target, at);
        target
    }

    #[test]
    fn two_buffers_painted_in_turn_show_what_a_fresh_one_would() {
        let mut stage = Stage::enter(listening(), None, None, 5, 1_000).expect("a look");
        let mut same = Stage::enter(listening(), None, None, 5, 1_000).expect("a look");
        let mut buffers = [vec![7; BUFFER_BYTES], vec![9; BUFFER_BYTES]];
        for frame in 0..90 {
            let at = 1_000 + frame * 33;
            let index = frame as usize % BUFFERS;
            let painted = stage.paint(index, &mut buffers[index], at);
            assert!(buffers[index] == whole(&mut same, at), "frame {frame}");
            same.filled = [false; BUFFERS];
            if at < 1_000 + BACKDROP_IN {
                assert_eq!(painted.damage, Area::WHOLE, "frame {frame}");
            } else if frame > 20 {
                assert!(painted.damage != Area::WHOLE && !painted.damage.is_empty(), "frame {frame}");
            }
        }
    }

    #[test]
    fn a_frame_waits_for_its_callback_but_not_for_ever() {
        let mut stage = Stage::enter(listening(), None, None, 1, 1_000).expect("a look");
        assert!(stage.due(1_000));
        stage.committed(4, 1_000, Duration::from_millis(3));
        assert!(!stage.due(1_050));
        stage.callback(3);
        assert!(!stage.due(1_050));
        stage.callback(4);
        assert!(stage.due(1_050));
        stage.committed(5, 1_050, Duration::from_millis(9));
        assert!(stage.due(1_150));
        assert_eq!(stage.summary(), "2 frames, the longest 9 ms");
    }

    #[test]
    fn leaving_over_another_screen_ends_on_its_picture() {
        let mut stage = Stage::enter(listening(), None, None, 1, 1_000).expect("a look");
        whole(&mut stage, 3_000);
        assert!(stage.opaque(3_000));
        let clock = [1, 2, 3, 255].repeat(BUFFER_BYTES / 4);
        stage.leave(Some(clock.clone()), 3_000);
        assert!(stage.leaving() && stage.opaque(3_100) && !stage.gone(3_100));
        assert!(stage.gone(3_600));
        assert!(whole(&mut stage, 3_600) == clock);
    }
}
