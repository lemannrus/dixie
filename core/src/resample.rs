//! Tiny streaming resamplers for mono f32 audio. Good enough for speech.

pub enum Resampler {
    Passthrough,
    /// Box-filter decimation (averages the input samples that fall into each output slot).
    Down { step: f64, phase: f64, acc: f32, n: u32 },
    /// Linear interpolation, keeps the previous chunk's last sample for continuity.
    Up { step: f64, pos: f64, prev: f32 },
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        let step = from as f64 / to as f64;
        if from == to {
            Self::Passthrough
        } else if from > to {
            Self::Down { step, phase: 0.0, acc: 0.0, n: 0 }
        } else {
            Self::Up { step, pos: 0.0, prev: 0.0 }
        }
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        match self {
            Self::Passthrough => out.extend_from_slice(input),
            Self::Down { step, phase, acc, n } => {
                for &s in input {
                    *acc += s;
                    *n += 1;
                    *phase += 1.0;
                    if *phase >= *step {
                        out.push(*acc / *n as f32);
                        *acc = 0.0;
                        *n = 0;
                        *phase -= *step;
                    }
                }
            }
            Self::Up { step, pos, prev } => {
                // Virtual sequence: index 0 = prev, index k = input[k-1].
                let len = input.len();
                if len == 0 {
                    return;
                }
                while *pos < len as f64 {
                    let i = pos.floor() as usize;
                    let frac = (*pos - i as f64) as f32;
                    let a = if i == 0 { *prev } else { input[i - 1] };
                    let b = input[i];
                    out.push(a + (b - a) * frac);
                    *pos += *step;
                }
                *pos -= len as f64;
                *prev = input[len - 1];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(from: u32, to: u32, total: usize, chunk: usize) -> Vec<f32> {
        let mut r = Resampler::new(from, to);
        let input: Vec<f32> = (0..total).map(|i| (i as f32 * 0.01).sin()).collect();
        let mut out = Vec::new();
        for c in input.chunks(chunk) {
            r.process(c, &mut out);
        }
        out
    }

    #[test]
    fn down_48k_to_16k_length() {
        let out = run(48_000, 16_000, 48_000, 512);
        assert!((out.len() as i64 - 16_000).abs() <= 1, "{}", out.len());
    }

    #[test]
    fn down_44k_to_16k_length() {
        let out = run(44_100, 16_000, 44_100, 441);
        assert!((out.len() as i64 - 16_000).abs() <= 1, "{}", out.len());
    }

    #[test]
    fn up_24k_to_48k_length_and_continuity() {
        let out = run(24_000, 48_000, 24_000, 1000);
        assert!((out.len() as i64 - 48_000).abs() <= 2, "{}", out.len());
        let max_jump = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(max_jump < 0.02, "discontinuity {max_jump}");
    }

    #[test]
    fn passthrough() {
        assert_eq!(run(16_000, 16_000, 100, 7).len(), 100);
    }
}
