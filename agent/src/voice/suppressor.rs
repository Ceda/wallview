use num_complex::Complex;

use super::aec::fft::Fft;

pub const FRAME: usize = 256;
pub const HOP: usize = FRAME / 2;
const BINS: usize = FRAME / 2 + 1;
const NOISE_RISE: f32 = 0.0005;
const NOISE_FALL: f32 = 0.02;
const NOISE_MARGIN: f32 = 3.0;
const SMOOTHING: f32 = 0.98;
const GAIN_FLOOR: f32 = 0.1;
const POWER_FLOOR: f32 = 1e-30;
const INVERSE_SCALE: f32 = 1.0 / FRAME as f32;

pub struct Suppressor {
    fft: Fft<f32>,
    window: Vec<f32>,
    input: Vec<f32>,
    fill: usize,
    noise: Vec<f32>,
    gain: Vec<f32>,
    started: bool,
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
            noise: vec![0.0; BINS],
            gain: vec![1.0; BINS],
            started: false,
            spectrum: vec![Complex::default(); BINS],
            scratch: vec![0.0; FRAME],
            overlap: vec![0.0; HOP],
            block: vec![0.0; HOP],
        }
    }

    pub fn reset(&mut self) {
        self.fill = 0;
        self.started = false;
        self.noise.fill(0.0);
        self.gain.fill(1.0);
        self.overlap.fill(0.0);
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
        for ((bin, noise), gain) in self.spectrum.iter_mut().zip(&mut self.noise).zip(&mut self.gain) {
            let power = bin.norm_sqr();
            if !self.started {
                *noise = power;
            }
            let rate = if power < NOISE_MARGIN * *noise { NOISE_FALL } else { NOISE_RISE };
            *noise = (*noise + rate * (power - *noise)).max(POWER_FLOOR);
            let ratio = power / *noise;
            let prior = SMOOTHING * *gain * *gain * ratio + (1.0 - SMOOTHING) * (ratio - 1.0).max(0.0);
            *gain = (prior / (1.0 + prior)).max(GAIN_FLOOR);
            *bin *= *gain;
        }
        self.started = true;
        self.fft.inverse(&self.spectrum, &mut self.scratch);
        for (index, output) in self.block.iter_mut().enumerate() {
            *output = self.overlap[index] + self.scratch[index] * self.window[index] * INVERSE_SCALE;
            self.overlap[index] = self.scratch[HOP + index] * self.window[HOP + index] * INVERSE_SCALE;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN_START: [f32; 16] = [0.0e+00, 2.465689e-08, -2.723675e-06, -4.896269e-06, -2.144534e-06, 4.185941e-06, 2.65647e-05, -3.291168e-05, -3.841218e-05, -2.60431e-05, 5.909577e-06, -4.5936e-05, -7.28775e-06, 1.839955e-05, -8.691387e-05, 1.526531e-04];
    const GOLDEN_BURST: [f32; 64] = [-1.868385e-01, -1.81735e-01, -1.561353e-01, -1.519712e-01, -1.417371e-01, -1.282368e-01, -1.126157e-01, -1.080552e-01, -1.093887e-01, -8.950722e-02, -6.831889e-02, -6.651433e-02, -5.84206e-02, -4.73249e-02, -3.613382e-02, -3.129136e-02, 2.282267e-03, -1.070083e-03, 9.548604e-03, 1.22451e-02, 3.139983e-02, 3.330376e-02, 5.612357e-02, 7.098505e-02, 7.580538e-02, 9.125025e-02, 1.047725e-01, 1.202075e-01, 1.179088e-01, 1.389211e-01, 1.51585e-01, 1.555348e-01, 1.614381e-01, 1.818547e-01, 1.905159e-01, 1.842903e-01, -1.831715e-01, -1.923782e-01, -1.804198e-01, -1.67443e-01, -1.555206e-01, -1.473906e-01, -1.375005e-01, -1.132572e-01, -1.045057e-01, -1.100693e-01, -8.02209e-02, -6.704626e-02, -6.344384e-02, -5.416086e-02, -4.621957e-02, -3.71127e-02, -2.492905e-02, -1.171059e-02, -7.979576e-03, 8.373139e-03, 2.380186e-02, 2.902932e-02, 3.710124e-02, 6.119569e-02, 7.411336e-02, 7.564185e-02, 8.436607e-02, 1.083465e-01];
    const GOLDEN_RELEASE: [f32; 64] = [-2.847979e-02, -2.111662e-02, -5.410472e-03, 4.104269e-03, 1.816485e-02, 2.357177e-02, 3.143591e-02, 5.27513e-02, 5.552318e-02, 6.911005e-02, 7.735e-02, 7.693177e-02, 7.427162e-03, 7.075863e-03, 7.402951e-03, 2.648169e-03, 4.537825e-03, 5.567357e-03, 7.911303e-03, 7.599677e-03, 1.947345e-02, 1.858071e-02, -2.72045e-02, -9.497749e-03, -9.825892e-03, 6.982745e-03, 4.344127e-03, 1.51444e-03, -3.88829e-03, 8.415848e-03, -7.217342e-03, 2.34071e-03, 4.918038e-03, 3.328603e-03, 9.778558e-03, 7.091336e-03, -7.098232e-03, 4.251788e-03, 1.703928e-03, -6.732026e-03, -1.024135e-02, 1.122617e-02, 4.854388e-03, -5.54998e-03, -1.293348e-03, -7.561705e-03, 1.682759e-03, -5.16375e-03, 3.927402e-03, -1.15567e-02, 6.980886e-03, -2.043553e-03, 5.163151e-03, -6.169485e-03, -5.935924e-03, -6.305503e-03, -5.752636e-03, -3.997518e-04, 5.906056e-04, 3.763772e-03, 5.271028e-03, 2.968197e-03, 9.856072e-03, -2.798562e-03];

    const GOLDEN_TOLERANCE: f32 = 1e-6;

    fn golden_input() -> Vec<f32> {
        let mut state = 12345u32;
        (0..1536)
            .map(|index| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let mut value = f64::from((state >> 16) as u16 as i16) / 32768.0 * 0.01;
                if (640..1100).contains(&index) {
                    value += 0.2 * f64::from(index % 37 - 18) / 18.0;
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

    fn largest_error(output: &[f32], start: usize, expected: &[f32]) -> f32 {
        expected.iter().enumerate().map(|(index, value)| (output[start + index] - value).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn matches_the_python_reference_on_a_golden_vector() {
        let output = run_all(&mut Suppressor::new(), &golden_input());
        assert_eq!(output.len(), (1536 - FRAME) / HOP * HOP + HOP);
        for (start, expected) in [(0, &GOLDEN_START[..]), (704, &GOLDEN_BURST[..]), (1088, &GOLDEN_RELEASE[..])] {
            let error = largest_error(&output, start, expected);
            assert!(error < GOLDEN_TOLERANCE, "{start}: {error}");
        }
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
        let per_frame = elapsed.as_secs_f64() / frames as f64;
        let real_time = elapsed.as_secs_f64() / 60.0;
        println!("{frames} frames, {:.2} us per frame, {:.3} % of real time", per_frame * 1e6, real_time * 100.0);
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
