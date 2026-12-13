use num_complex::Complex;

use super::aec::fft::Fft;

pub const FRAME: usize = 256;
pub const HOP: usize = FRAME / 2;
const BINS: usize = FRAME / 2 + 1;
const SOURCES: usize = 2;
const NOISE_RISE: f32 = 0.0005;
const NOISE_FALL: f32 = 0.02;
const NOISE_MARGIN: f32 = 3.0;
const SMOOTHING: f32 = 0.98;
const GAIN_FLOOR: f32 = 0.1;
const POWER_FLOOR: f32 = 1e-9;
const SILENCE_POWER: f32 = POWER_FLOOR * BINS as f32;
const INVERSE_SCALE: f32 = 1.0 / FRAME as f32;

pub struct Suppressor {
    fft: Fft<f32>,
    window: Vec<f32>,
    input: Vec<f32>,
    fill: usize,
    noise: [Vec<f32>; SOURCES],
    started: [bool; SOURCES],
    source: usize,
    gain: Vec<f32>,
    fresh: bool,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<f32>,
    overlap: Vec<f32>,
    block: Vec<f32>,
}

impl Suppressor {
    pub fn new() -> Self {
        let window = (0..FRAME).map(|index| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * index as f64 / FRAME as f64).cos()).sqrt() as f32).collect();
        Suppressor {
            fft: Fft::new(FRAME),
            window,
            input: vec![0.0; FRAME],
            fill: 0,
            noise: [vec![0.0; BINS], vec![0.0; BINS]],
            started: [false; SOURCES],
            source: 0,
            gain: vec![1.0; BINS],
            fresh: true,
            spectrum: vec![Complex::default(); BINS],
            scratch: vec![0.0; FRAME],
            overlap: vec![0.0; HOP],
            block: vec![0.0; HOP],
        }
    }

    pub fn reset(&mut self) {
        self.fill = 0;
        self.started = [false; SOURCES];
        self.source = 0;
        for noise in &mut self.noise {
            noise.fill(0.0);
        }
        self.gain.fill(1.0);
        self.overlap.fill(0.0);
        self.fresh = true;
    }

    pub fn select(&mut self, source: usize) {
        self.source = source.min(SOURCES - 1);
    }

    #[cfg(test)]
    pub fn source(&self) -> usize {
        self.source
    }

    pub fn pending(&self) -> &[f32] {
        &self.input[..self.fill]
    }

    pub fn run(&mut self, sample: f32) -> Option<&[f32]> {
        self.input[self.fill] = if sample.is_finite() { sample } else { 0.0 };
        self.fill += 1;
        if self.fill < FRAME {
            return None;
        }
        self.process();
        self.input.copy_within(HOP.., 0);
        self.fill = HOP;
        Some(&self.block)
    }

    fn process(&mut self) {
        for ((scratch, &sample), &window) in self.scratch.iter_mut().zip(&self.input).zip(&self.window) {
            *scratch = sample * window;
        }
        self.fft.forward(&self.scratch, &mut self.spectrum);
        let source = self.source;
        let silent = self.spectrum.iter().map(|bin| bin.norm_sqr()).sum::<f32>() < SILENCE_POWER;
        let seeding = !self.started[source];
        if !(silent && seeding) {
            for ((bin, noise), gain) in self.spectrum.iter_mut().zip(&mut self.noise[source]).zip(&mut self.gain) {
                let power = bin.norm_sqr();
                if seeding {
                    *noise = power.max(POWER_FLOOR);
                } else if !silent {
                    let rate = if power < NOISE_MARGIN * *noise { NOISE_FALL } else { NOISE_RISE };
                    *noise = (*noise + rate * (power - *noise)).max(POWER_FLOOR);
                }
                let ratio = power / *noise;
                let prior = SMOOTHING * *gain * *gain * ratio + (1.0 - SMOOTHING) * (ratio - 1.0).max(0.0);
                *gain = (prior / (1.0 + prior)).max(GAIN_FLOOR);
                *bin *= *gain;
            }
            self.started[source] = true;
        }
        self.fft.inverse(&self.spectrum, &mut self.scratch);
        for (index, output) in self.block.iter_mut().enumerate() {
            *output = self.overlap[index] + self.scratch[index] * self.window[index] * INVERSE_SCALE;
            self.overlap[index] = self.scratch[HOP + index] * self.window[HOP + index] * INVERSE_SCALE;
        }
        if self.fresh {
            for ((output, &window), &sample) in self.block.iter_mut().zip(&self.window).zip(&self.input) {
                *output += (1.0 - window * window) * sample;
            }
            self.fresh = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN: &str = include_str!("../../tests/data/suppressor/golden.txt");
    const GOLDEN_TOLERANCE: f32 = 1e-6;
    const GOLDEN_LENGTH: usize = 2048;

    fn golden_source(index: usize) -> usize {
        usize::from((900..1200).contains(&index))
    }

    fn golden_input() -> Vec<f32> {
        let mut state = 12345u32;
        (0..GOLDEN_LENGTH)
            .map(|index| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let mut value = f64::from((state >> 16) as u16 as i16) / 32768.0 * 0.01;
                if (640..1100).contains(&index) {
                    value += 0.2 * f64::from(index as i32 % 37 - 18) / 18.0;
                }
                if !(300..1536).contains(&index) {
                    value = 0.0;
                }
                value as f32
            })
            .collect()
    }

    fn run_all(suppressor: &mut Suppressor, input: &[f32]) -> Vec<f32> {
        input.iter().filter_map(|&sample| suppressor.run(sample).map(<[f32]>::to_vec)).flatten().collect()
    }

    fn noise(count: usize, amplitude: f32, seed: u32) -> Vec<f32> {
        let mut state = seed;
        (0..count)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                f32::from((state >> 16) as u16 as i16) / 32768.0 * amplitude
            })
            .collect()
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn matches_the_python_reference_on_a_golden_vector() {
        let expected: Vec<f32> = GOLDEN.lines().map(|line| line.parse().unwrap()).collect();
        let mut suppressor = Suppressor::new();
        let mut output = Vec::new();
        for (index, &sample) in golden_input().iter().enumerate() {
            suppressor.select(golden_source(index));
            if let Some(block) = suppressor.run(sample) {
                output.extend_from_slice(block);
            }
        }
        assert_eq!(output.len(), expected.len());
        assert_eq!(output.len(), (GOLDEN_LENGTH - FRAME) / HOP * HOP + HOP);
        let error = output.iter().zip(&expected).map(|(value, wanted)| (value - wanted).abs()).fold(0.0, f32::max);
        println!("largest error against the Python reference: {error:e}");
        assert!(error < GOLDEN_TOLERANCE, "{error}");
    }

    #[test]
    fn delivers_a_hop_after_every_hop_once_a_frame_has_arrived() {
        let mut suppressor = Suppressor::new();
        let ready: Vec<usize> = (0..FRAME + 3 * HOP).filter(|_| suppressor.run(0.1).is_some()).collect();
        assert_eq!(ready, [FRAME - 1, FRAME - 1 + HOP, FRAME - 1 + 2 * HOP, FRAME - 1 + 3 * HOP]);
    }

    #[test]
    fn a_reset_forgets_the_past() {
        let mut used = Suppressor::new();
        run_all(&mut used, &noise(6000, 0.3, 1));
        used.reset();
        let quiet = noise(3000, 0.01, 2);
        assert_eq!(run_all(&mut used, &quiet), run_all(&mut Suppressor::new(), &quiet));
    }

    #[test]
    fn takes_steady_noise_down_and_keeps_a_burst() {
        let mut input = noise(16_000, 0.01, 3);
        let burst: Vec<f32> = (0..4000).map(|index| 0.2 * (index as f32 * 0.3).sin()).collect();
        input.extend(burst.iter().zip(noise(4000, 0.01, 4)).map(|(tone, floor)| tone + floor));
        let output = run_all(&mut Suppressor::new(), &input);
        let (before, during) = (rms(&output[8000..16_000]) / rms(&input[8000..16_000]), rms(&output[17_000..19_000]) / rms(&input[17_000..19_000]));
        assert!(before < 0.3, "{before}");
        assert!(during > 0.9, "{during}");
    }

    #[test]
    fn silence_full_scale_and_broken_samples_stay_finite() {
        let mut suppressor = Suppressor::new();
        let mut input = vec![0.0; 20_000];
        input.extend((0..4000).map(|index| if index % 2 == 0 { 1.0 } else { -1.0 }));
        input.extend((0..4000).map(|index| if (index / 32) % 2 == 0 { 1.0 } else { -1.0 }));
        input.extend(vec![0.0; 4000]);
        input.extend([1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0]);
        input.extend(vec![0.0; 2000]);
        input.extend(noise(4000, 1.0, 5));
        let output = run_all(&mut suppressor, &input);
        assert!(output.iter().all(|sample| sample.is_finite() && sample.abs() < 2.0), "{:?}", output.iter().find(|sample| !sample.is_finite() || sample.abs() >= 2.0));
        assert!(output[..20_000 - FRAME].iter().all(|&sample| sample == 0.0));
    }

    #[test]
    fn digital_silence_leaves_the_noise_estimate_alone() {
        let room = noise(24_000, 0.01, 7);
        let mut control = room.clone();
        control.extend(noise(8000, 0.01, 8));
        let mut paused = room;
        paused.extend(vec![0.0; 80_000]);
        paused.extend(noise(8000, 0.01, 8));
        let tail = |input: &[f32]| {
            let output = run_all(&mut Suppressor::new(), input);
            rms(&output[output.len() - 4000..]) / rms(&input[input.len() - 4000..])
        };
        let (kept, wanted) = (tail(&paused), tail(&control));
        assert!((kept - wanted).abs() < 0.1 * wanted, "{kept} {wanted}");
    }

    #[test]
    fn leading_silence_does_not_seed_the_noise_estimate() {
        let room = noise(24_000, 0.01, 9);
        let mut delayed = vec![0.0; 40_064];
        delayed.extend(&room);
        let tail = |input: &[f32]| {
            let output = run_all(&mut Suppressor::new(), input);
            rms(&output[output.len() - 4000..]) / rms(&input[input.len() - 4000..])
        };
        let (after_silence, plain) = (tail(&delayed), tail(&room));
        assert!(after_silence < 1.5 * plain, "{after_silence} {plain}");
    }

    #[test]
    fn a_source_keeps_its_own_noise_estimate() {
        let quiet = noise(32_000, 0.01, 10);
        let loud = noise(32_000, 0.4, 11);
        let mut after = noise(1000, 0.01, 12);
        let tone: Vec<f32> = (0..4000).map(|index| 0.008 * (index as f32 * 0.3).sin()).collect();
        after.extend(tone.iter().zip(noise(4000, 0.01, 13)).map(|(tone, floor)| tone + floor));
        let run = |separate: bool| {
            let mut suppressor = Suppressor::new();
            let mut output = Vec::new();
            for (source, part) in [(0, &quiet), (1, &loud), (0, &after)] {
                suppressor.select(if separate { source } else { 0 });
                output.extend(run_all(&mut suppressor, part));
            }
            let start = output.len() - 2000;
            rms(&output[start..]) / rms(&after[after.len() - 2000..])
        };
        let (separate, shared) = (run(true), run(false));
        assert!(separate > 0.5 && separate > 1.5 * shared, "{separate} {shared}");
    }

    #[test]
    fn the_first_samples_after_a_reset_are_not_faded_in() {
        let input = noise(2000, 0.05, 13);
        let mut suppressor = Suppressor::new();
        run_all(&mut suppressor, &noise(5000, 0.3, 14));
        suppressor.reset();
        let output = run_all(&mut suppressor, &input);
        assert!(output[..4].iter().zip(&input).all(|(value, sample)| (value - sample).abs() < 1e-3), "{:?}", &output[..4]);
        assert!(rms(&output[..HOP]) > 0.5 * rms(&input[..HOP]));
    }

    #[test]
    #[ignore = "timing, run with --release"]
    fn costs_a_small_part_of_real_time() {
        let input = noise(16_000 * 60, 0.05, 6);
        let mut suppressor = Suppressor::new();
        let mut frames = 0;
        let start = std::time::Instant::now();
        for &sample in &input {
            frames += usize::from(suppressor.run(sample).is_some());
        }
        let elapsed = start.elapsed();
        let per_hop = elapsed.as_secs_f64() / frames as f64;
        let real_time = elapsed.as_secs_f64() / 60.0;
        println!("{frames} hops, {:.2} us per hop, {:.3} % of real time", per_hop * 1e6, real_time * 100.0);
        assert!(real_time < 0.05);
    }

    #[test]
    #[ignore = "needs WALLVIEW_SUPPRESS_INPUT and WALLVIEW_SUPPRESS_OUTPUT"]
    fn writes_a_suppressed_recording() {
        let (Some(input), Some(output)) = (std::env::var_os("WALLVIEW_SUPPRESS_INPUT"), std::env::var_os("WALLVIEW_SUPPRESS_OUTPUT")) else {
            return;
        };
        let bytes = std::fs::read(input).unwrap();
        let samples: Vec<f32> = bytes.chunks_exact(4).map(|word| f32::from_le_bytes([word[0], word[1], word[2], word[3]])).collect();
        let mut suppressed = run_all(&mut Suppressor::new(), &samples);
        suppressed.resize(samples.len(), 0.0);
        std::fs::write(output, suppressed.iter().flat_map(|sample| sample.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    }
}
