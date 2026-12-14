use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use super::microphone::{CHUNK_SAMPLES, SAMPLE_RATE};
use super::prelude::{Depth, Device};

const FULL_SCALE: f64 = 32_768.0;
const BOTTOM_DBFS: f64 = -70.0;
const TOP_DBFS: f64 = -10.0;
const HEARD_LIMIT: usize = 200;
const ELLIPSIS: &str = "…";
const START_LATENCY: Duration = Duration::from_millis(12);
pub const OUT_HORIZON: Duration = Duration::from_millis(500);

pub fn level(samples: &[i16]) -> u8 {
    if samples.is_empty() {
        return 0;
    }
    let mean = samples.iter().map(|&sample| f64::from(sample).powi(2)).sum::<f64>() / samples.len() as f64;
    if mean == 0.0 {
        return 0;
    }
    let dbfs = 10.0 * (mean / (FULL_SCALE * FULL_SCALE)).log10();
    (((dbfs - BOTTOM_DBFS) / (TOP_DBFS - BOTTOM_DBFS)).clamp(0.0, 1.0) * 255.0).round() as u8
}

pub fn level_of(bytes: &[u8]) -> u8 {
    let samples: Vec<i16> = bytes.as_chunks::<2>().0.iter().map(|&pair| i16::from_le_bytes(pair)).collect();
    level(&samples)
}

pub fn envelope(samples: &[i16]) -> Vec<u8> {
    samples.chunks(CHUNK_SAMPLES).map(level).collect()
}

pub fn heard_text(text: &str) -> String {
    if text.len() <= HEARD_LIMIT {
        return text.to_string();
    }
    let mut start = text.len() - (HEARD_LIMIT - ELLIPSIS.len());
    while !text.is_char_boundary(start) {
        start += 1;
    }
    format!("{ELLIPSIS}{}", &text[start..])
}

fn duration_of(samples: usize) -> Duration {
    Duration::from_micros(samples as u64 * 1_000_000 / u64::from(SAMPLE_RATE))
}

fn monotonic_micros() -> u64 {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut time) };
    time.tv_sec as u64 * 1_000_000 + time.tv_nsec as u64 / 1000
}

pub fn monotonic_us(at: Instant) -> u64 {
    shifted(monotonic_micros(), Instant::now(), at)
}

pub fn monotonic_ms(at: Instant) -> u64 {
    monotonic_us(at) / 1000
}

fn shifted(now_micros: u64, now: Instant, at: Instant) -> u64 {
    if at >= now {
        now_micros + (at - now).as_micros() as u64
    } else {
        now_micros.saturating_sub((now - at).as_micros() as u64)
    }
}

pub fn level_line(run: u64, input: Option<u8>, output: Option<u8>, at: u64) -> String {
    json!({"type": "voice_level", "run": run, "in": input, "out": output, "at": at}).to_string()
}

pub fn heard_line(run: u64, text: &str) -> String {
    json!({"type": "voice_heard", "run": run, "text": heard_text(text)}).to_string()
}

pub fn filler_line(run: u64, at: u64, until: u64, levels: &[u8]) -> String {
    json!({"type": "voice_filler", "run": run, "at": at, "until": until, "levels": levels}).to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutBlock {
    pub at: Instant,
    pub level: u8,
}

#[derive(Default)]
pub struct OutQueue(Mutex<VecDeque<OutBlock>>);

impl OutQueue {
    pub fn push(&self, blocks: impl IntoIterator<Item = OutBlock>) {
        self.0.lock().unwrap().extend(blocks);
    }

    pub fn take_due(&self, horizon: Instant) -> Vec<OutBlock> {
        let mut queue = self.0.lock().unwrap();
        let due = queue.iter().take_while(|block| block.at <= horizon).count();
        queue.drain(..due).collect()
    }

    pub fn release(&self, keep: bool, horizon: Instant) -> Vec<OutBlock> {
        if keep {
            return self.take_due(horizon);
        }
        self.clear();
        Vec::new()
    }

    pub fn clear(&self) {
        self.0.lock().unwrap().clear();
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

pub type FillerEvent = Arc<dyn Fn(Instant, Instant, Vec<u8>) + Send + Sync>;

#[derive(Clone)]
pub struct Tap {
    pub wanted: Arc<AtomicBool>,
    pub queue: Arc<OutQueue>,
    pub filler: FillerEvent,
}

#[derive(Default)]
struct Timeline {
    first_write: Option<Instant>,
    written: usize,
}

impl Timeline {
    fn next_heard(&self, now: Instant, depth: Option<Depth>) -> Instant {
        match depth {
            Some(depth) if matches!(depth.device, Device::Running { .. }) => now + duration_of(depth.queued()),
            Some(Depth { device: Device::Underrun, piped }) => now + START_LATENCY + duration_of(piped.unwrap_or(0)),
            _ => (self.first_write.unwrap_or(now) + START_LATENCY + duration_of(self.written)).max(now),
        }
    }

    fn wrote(&mut self, now: Instant, samples: usize) {
        self.first_write.get_or_insert(now);
        self.written += samples;
    }
}

pub struct OutMeter {
    timeline: Timeline,
    tap: Option<Tap>,
    pending: Vec<i16>,
    last: Option<Instant>,
}

impl OutMeter {
    pub fn new(tap: Option<Tap>) -> OutMeter {
        OutMeter { timeline: Timeline::default(), tap, pending: Vec::new(), last: None }
    }

    pub fn measuring(&self) -> bool {
        self.tap.as_ref().is_some_and(|tap| tap.wanted.load(Ordering::SeqCst))
    }

    pub fn heard_at(&self, now: Instant, depth: Option<Depth>) -> Instant {
        self.timeline.next_heard(now, depth)
    }

    pub fn filler(&self, at: Instant, until: Instant, levels: Vec<u8>) {
        if let Some(tap) = &self.tap {
            (tap.filler)(at, until, levels);
        }
    }

    pub fn record(&mut self, now: Instant, depth: Option<Depth>, stream: usize, heard: &[u8]) {
        let at = self.timeline.next_heard(now, depth);
        self.timeline.wrote(now, stream);
        let Some(tap) = self.tap.as_ref().filter(|tap| tap.wanted.load(Ordering::SeqCst)) else {
            self.pending.clear();
            return;
        };
        if heard.is_empty() {
            return;
        }
        let mut start = at.checked_sub(duration_of(self.pending.len())).unwrap_or(at);
        self.pending.extend(heard.as_chunks::<2>().0.iter().map(|&pair| i16::from_le_bytes(pair)));
        let mut blocks = Vec::new();
        while self.pending.len() >= CHUNK_SAMPLES {
            let samples: Vec<i16> = self.pending.drain(..CHUNK_SAMPLES).collect();
            start = start.max(self.last.map_or(start, |last| last + duration_of(CHUNK_SAMPLES)));
            blocks.push(OutBlock { at: start, level: level(&samples) });
            self.last = Some(start);
            start += duration_of(CHUNK_SAMPLES);
        }
        tap.queue.push(blocks);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock;

    fn tone(amplitude: f64, samples: usize) -> Vec<i16> {
        (0..samples).map(|index| (amplitude * (2.0 * std::f64::consts::PI * 1_000.0 * index as f64 / f64::from(SAMPLE_RATE)).sin()).round() as i16).collect()
    }

    fn bytes(samples: &[i16]) -> Vec<u8> {
        samples.iter().flat_map(|sample| sample.to_le_bytes()).collect()
    }

    fn running(delay: usize, piped: usize) -> Option<Depth> {
        Some(Depth { device: Device::Running { delay }, piped: Some(piped) })
    }

    fn tap(wanted: bool) -> Tap {
        Tap { wanted: Arc::new(AtomicBool::new(wanted)), queue: Arc::new(OutQueue::default()), filler: Arc::new(|_, _, _| {}) }
    }

    #[test]
    fn the_level_maps_minus_seventy_to_minus_ten_dbfs_onto_zero_to_255() {
        assert_eq!(level(&[]), 0);
        assert_eq!(level(&[0; 512]), 0);
        assert_eq!(level(&[1; 512]), 0);
        let dc = |dbfs: f64| vec![(10f64.powf(dbfs / 20.0) * FULL_SCALE).round() as i16; 512];
        assert_eq!(level(&dc(-70.0)), 0);
        assert_eq!(level(&dc(-40.0)), 128);
        assert_eq!(level(&dc(-10.0)), 255);
        assert_eq!(level(&dc(-3.0)), 255);
        assert_eq!(level(&[i16::MAX; 512]), 255);
        let minus_twenty_three = level(&tone(FULL_SCALE / 10.0, 512));
        assert!((minus_twenty_three as i32 - 200).abs() <= 2, "{minus_twenty_three}");
        assert_eq!(level_of(&bytes(&dc(-40.0))), 128);
    }

    #[test]
    fn the_envelope_has_one_value_per_block_and_at_most_47_for_a_second_and_a_half() {
        let phrase = tone(8000.0, 24_000);
        let levels = envelope(&phrase);
        assert_eq!(levels.len(), 47);
        assert!(levels.iter().all(|&value| value > 150));
        assert_eq!(envelope(&[0; 1024]), [0, 0]);
        assert!(envelope(&[]).is_empty());
        let mut faded = tone(8000.0, 512);
        faded.extend(vec![0; 512]);
        let levels = envelope(&faded);
        assert!(levels[0] > 150 && levels[1] == 0);
    }

    #[test]
    fn the_heard_text_is_cut_at_the_start_on_a_character_boundary_within_200_bytes() {
        assert_eq!(heard_text("Turn on the light"), "Turn on the light");
        assert_eq!(heard_text(&"a".repeat(200)), "a".repeat(200));
        let long = format!("{}end", "a".repeat(300));
        let cut = heard_text(&long);
        assert_eq!(cut.len(), 200);
        assert!(cut.starts_with("…aaa") && cut.ends_with("aaaend"));
        let czech = "ž".repeat(150);
        let cut = heard_text(&czech);
        assert!(cut.len() <= 200 && cut.starts_with('…') && cut.chars().skip(1).all(|character| character == 'ž'), "{}", cut.len());
        assert_eq!(heard_text(&"ž".repeat(100)), "ž".repeat(100));
        let mixed = format!("{}š{}", "a".repeat(100), "b".repeat(199));
        let cut = heard_text(&mixed);
        assert!(cut.len() <= 200 && cut.ends_with(&"b".repeat(100)), "{}", cut.len());
    }

    #[test]
    fn the_lines_carry_the_fields_of_the_design() {
        assert_eq!(level_line(12, Some(143), None, 812345), r#"{"at":812345,"in":143,"out":null,"run":12,"type":"voice_level"}"#);
        assert_eq!(level_line(12, None, Some(7), 5), r#"{"at":5,"in":null,"out":7,"run":12,"type":"voice_level"}"#);
        assert_eq!(heard_line(12, "ahoj"), r#"{"run":12,"text":"ahoj","type":"voice_heard"}"#);
        assert_eq!(filler_line(12, 10, 20, &[1, 2]), r#"{"at":10,"levels":[1,2],"run":12,"type":"voice_filler","until":20}"#);
    }

    #[test]
    fn instants_are_shifted_onto_the_monotonic_clock_in_both_directions() {
        let now = Instant::now();
        assert_eq!(shifted(1_000_000, now, now + Duration::from_millis(80)), 1_080_000);
        assert_eq!(shifted(1_000_000, now, now), 1_000_000);
        assert_eq!(shifted(1_000_000, now + Duration::from_millis(30), now), 970_000);
        assert_eq!(shifted(10, now + Duration::from_millis(30), now), 0);
        let ahead = monotonic_ms(Instant::now() + Duration::from_millis(500)) as i64 - clock::monotonic_ms() as i64;
        assert!((498..=502).contains(&ahead), "{ahead}");
    }

    #[test]
    fn a_running_device_stamps_the_queue_a_stopped_one_the_first_write_and_the_samples_before() {
        let now = Instant::now();
        let mut timeline = Timeline::default();
        assert_eq!(timeline.next_heard(now, running(640, 480)), now + Duration::from_micros(1_000_000 * (480 + 160 + 640) / 16_000));
        assert_eq!(timeline.next_heard(now, None), now + START_LATENCY);
        timeline.wrote(now, 1600);
        let later = now + Duration::from_millis(30);
        assert_eq!(timeline.next_heard(later, None), now + START_LATENCY + Duration::from_millis(100));
        let stopped = Some(Depth { device: Device::Other, piped: Some(800) });
        assert_eq!(timeline.next_heard(later, stopped), now + START_LATENCY + Duration::from_millis(100));
        let stalled = now + Duration::from_millis(500);
        assert_eq!(timeline.next_heard(stalled, None), stalled);
        let underrun = Some(Depth { device: Device::Underrun, piped: Some(160) });
        assert_eq!(timeline.next_heard(later, underrun), later + START_LATENCY + Duration::from_millis(10));
    }

    #[test]
    fn answer_blocks_are_stamped_from_the_queue_and_carry_over_between_writes() {
        let now = Instant::now();
        let tap = tap(true);
        let mut meter = OutMeter::new(Some(tap.clone()));
        meter.record(now, running(0, 0), 640, &[]);
        let first = tone(8000.0, 700);
        meter.record(now + Duration::from_millis(5), running(0, 480), 700, &bytes(&first));
        let blocks = tap.queue.take_due(now + Duration::from_secs(10));
        assert_eq!(blocks.len(), 1);
        let heard = now + Duration::from_millis(5) + Duration::from_millis(40);
        assert_eq!(blocks[0].at, heard);
        assert!(blocks[0].level > 150);
        meter.record(now + Duration::from_millis(40), running(0, 480), 400, &bytes(&tone(8000.0, 400)));
        let blocks = tap.queue.take_due(now + Duration::from_secs(10));
        assert_eq!(blocks.len(), 1);
        let carried = Duration::from_micros(1_000_000 * 188 / 16_000);
        let at = now + Duration::from_millis(40) + Duration::from_millis(40) - carried;
        let expected = at.max(heard + Duration::from_millis(32));
        assert_eq!(blocks[0].at, expected);
    }

    #[test]
    fn nothing_is_measured_while_the_ui_has_not_asked_and_the_pending_samples_are_dropped() {
        let now = Instant::now();
        let tap = tap(false);
        let mut meter = OutMeter::new(Some(tap.clone()));
        assert!(!meter.measuring());
        meter.record(now, running(0, 0), 1000, &bytes(&tone(8000.0, 1000)));
        assert_eq!(tap.queue.len(), 0);
        assert!(meter.pending.is_empty());
        tap.wanted.store(true, Ordering::SeqCst);
        assert!(meter.measuring());
        meter.record(now, running(0, 0), 512, &bytes(&tone(8000.0, 512)));
        assert_eq!(tap.queue.len(), 1);
        assert!(!OutMeter::new(None).measuring());
    }

    #[test]
    fn blocks_are_taken_while_they_are_at_most_the_horizon_away() {
        let now = Instant::now();
        let queue = OutQueue::default();
        let block = |milliseconds: u64| OutBlock { at: now + Duration::from_millis(milliseconds), level: 1 };
        queue.push([block(100), block(400), block(600), block(900)]);
        let due = queue.take_due(now + OUT_HORIZON);
        assert_eq!(due.len(), 2);
        assert_eq!(queue.len(), 2);
        assert_eq!(queue.release(true, now + Duration::from_secs(5)).len(), 2);
        queue.push([block(100), block(200)]);
        assert!(queue.release(false, now + Duration::from_secs(5)).is_empty());
        assert_eq!(queue.len(), 0);
    }
}
