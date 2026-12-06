//! Microphone capture and speaker playback via cpal.
//! cpal streams are !Send on some platforms, so they live on a dedicated thread.

use crate::resample::Resampler;
use anyhow::{anyhow, bail, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::mpsc;

/// Gemini Live input format: 16 kHz mono s16le.
pub const MIC_RATE: u32 = 16_000;
/// 50 ms of mic audio per message.
const MIC_CHUNK: usize = (MIC_RATE as usize) / 20;

struct Output {
    rate: u32,
    buf: Mutex<VecDeque<f32>>,
    resampler: Mutex<Option<(u32, Resampler)>>,
    level: AtomicU32,
    epoch: Instant,
    last_active_ms: AtomicU64,
}

/// Open/close requests for the audio thread. Streams are closed (not just paused)
/// when idle: an open mic keeps the Deck's mic DSP chain running in PipeWire,
/// which costs games ~40% of a core.
enum Ctl {
    Mic(bool),
    Speaker(bool),
}

/// Speakers close after this much silence; reopening takes a few ms.
const SPEAKER_IDLE_MS: u64 = 2000;

#[derive(Clone)]
pub struct AudioHandle {
    out: Arc<Output>,
    ctl: std::sync::mpsc::Sender<Ctl>,
    mic_on: Arc<AtomicBool>,
    speaker_on: Arc<AtomicBool>,
}

impl AudioHandle {
    /// Finds default mic + speakers (both start closed). Mic chunks (16 kHz i16) go to `mic_tx`.
    pub fn start(mic_tx: mpsc::Sender<Vec<i16>>) -> Result<Self> {
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<Arc<Output>>>();
        let (ctl_tx, ctl_rx) = std::sync::mpsc::channel::<Ctl>();
        std::thread::Builder::new()
            .name("dixie-audio".into())
            .spawn(move || match Engine::new(mic_tx) {
                Ok(mut engine) => {
                    let _ = ready_tx.send(Ok(engine.out.clone()));
                    while let Ok(cmd) = ctl_rx.recv() {
                        engine.apply(cmd);
                    }
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            })?;
        let out = ready_rx.recv().context("audio thread died during startup")??;
        Ok(Self {
            out,
            ctl: ctl_tx,
            mic_on: Arc::new(AtomicBool::new(false)),
            speaker_on: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Open or close the microphone stream.
    pub fn set_mic(&self, on: bool) {
        if self.mic_on.swap(on, Relaxed) != on {
            let _ = self.ctl.send(Ctl::Mic(on));
        }
    }

    fn set_speaker(&self, on: bool) {
        if self.speaker_on.swap(on, Relaxed) != on {
            if !on {
                self.out.level.store(0, Relaxed);
            }
            let _ = self.ctl.send(Ctl::Speaker(on));
        }
    }

    /// Call periodically: closes the speaker stream after a stretch of silence.
    pub fn maintain(&self) {
        if self.speaker_on.load(Relaxed) && !self.recently_played(SPEAKER_IDLE_MS) {
            self.set_speaker(false);
        }
    }

    /// Queue model speech (mono i16 at `rate`) for playback.
    pub fn play(&self, pcm: &[i16], rate: u32) {
        let input: Vec<f32> = pcm.iter().map(|s| *s as f32 / 32768.0).collect();
        let mut resampled = Vec::with_capacity(input.len() * self.out.rate as usize / rate.max(1) as usize + 4);
        {
            let mut rs = self.out.resampler.lock().unwrap();
            if rs.as_ref().map(|(r, _)| *r) != Some(rate) {
                *rs = Some((rate, Resampler::new(rate, self.out.rate)));
            }
            rs.as_mut().unwrap().1.process(&input, &mut resampled);
        }
        self.out.buf.lock().unwrap().extend(resampled);
        self.set_speaker(true);
    }

    /// Drop queued speech immediately (barge-in / interruption).
    pub fn clear(&self) {
        self.out.buf.lock().unwrap().clear();
        *self.out.resampler.lock().unwrap() = None;
    }

    pub fn is_playing(&self) -> bool {
        !self.out.buf.lock().unwrap().is_empty()
    }

    /// Playing now or finished less than `tail_ms` ago (room echo still decaying).
    pub fn recently_played(&self, tail_ms: u64) -> bool {
        if self.is_playing() {
            return true;
        }
        let now = self.out.epoch.elapsed().as_millis() as u64;
        let last = self.out.last_active_ms.load(Relaxed);
        last != 0 && now.saturating_sub(last) < tail_ms
    }

    /// Smoothed output loudness 0..1.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.out.level.load(Relaxed))
    }
}

/// Owns devices and (when open) streams. Lives on the audio thread.
struct Engine {
    input: cpal::Device,
    in_cfg: cpal::SupportedStreamConfig,
    output: cpal::Device,
    out_cfg: cpal::SupportedStreamConfig,
    out: Arc<Output>,
    mic_tx: mpsc::Sender<Vec<i16>>,
    mic: Option<cpal::Stream>,
    speaker: Option<cpal::Stream>,
}

impl Engine {
    fn new(mic_tx: mpsc::Sender<Vec<i16>>) -> Result<Self> {
        let host = cpal::default_host();
        let input = host
            .default_input_device()
            .ok_or_else(|| anyhow!("no default input device (microphone)"))?;
        let output = host
            .default_output_device()
            .ok_or_else(|| anyhow!("no default output device (speakers)"))?;
        let in_cfg = input.default_input_config().context("mic config")?;
        let out_cfg = output.default_output_config().context("speaker config")?;
        tracing::info!(
            "mic: {} ({} Hz, {} ch, {:?}); speakers: {} ({} Hz, {} ch, {:?})",
            input.name().unwrap_or_default(),
            in_cfg.sample_rate().0,
            in_cfg.channels(),
            in_cfg.sample_format(),
            output.name().unwrap_or_default(),
            out_cfg.sample_rate().0,
            out_cfg.channels(),
            out_cfg.sample_format(),
        );
        let out = Arc::new(Output {
            rate: out_cfg.sample_rate().0,
            buf: Mutex::new(VecDeque::new()),
            resampler: Mutex::new(None),
            level: AtomicU32::new(0),
            epoch: Instant::now(),
            last_active_ms: AtomicU64::new(0),
        });
        Ok(Self { input, in_cfg, output, out_cfg, out, mic_tx, mic: None, speaker: None })
    }

    fn apply(&mut self, cmd: Ctl) {
        let result = match cmd {
            Ctl::Mic(true) if self.mic.is_none() => self.open_mic().map(|s| self.mic = Some(s)),
            Ctl::Mic(false) => {
                self.mic = None;
                Ok(())
            }
            Ctl::Speaker(true) if self.speaker.is_none() => self.open_speaker().map(|s| self.speaker = Some(s)),
            Ctl::Speaker(false) => {
                self.speaker = None;
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(e) = result {
            tracing::error!("audio: {e:#}");
        }
    }

    fn open_mic(&self) -> Result<cpal::Stream> {
        let mut cfg: StreamConfig = self.in_cfg.config();
        cfg.buffer_size = pick_buffer(self.in_cfg.buffer_size(), 1024);
        let (dev, tx) = (&self.input, self.mic_tx.clone());
        let stream = match self.in_cfg.sample_format() {
            SampleFormat::F32 => build_input::<f32>(dev, &cfg, tx)?,
            SampleFormat::I16 => build_input::<i16>(dev, &cfg, tx)?,
            SampleFormat::U16 => build_input::<u16>(dev, &cfg, tx)?,
            SampleFormat::I32 => build_input::<i32>(dev, &cfg, tx)?,
            f => bail!("unsupported mic sample format {f:?}"),
        };
        stream.play().context("start mic stream")?;
        tracing::debug!("mic opened");
        Ok(stream)
    }

    fn open_speaker(&self) -> Result<cpal::Stream> {
        let mut cfg: StreamConfig = self.out_cfg.config();
        cfg.buffer_size = pick_buffer(self.out_cfg.buffer_size(), 2048);
        let (dev, out) = (&self.output, self.out.clone());
        let stream = match self.out_cfg.sample_format() {
            SampleFormat::F32 => build_output::<f32>(dev, &cfg, out)?,
            SampleFormat::I16 => build_output::<i16>(dev, &cfg, out)?,
            SampleFormat::U16 => build_output::<u16>(dev, &cfg, out)?,
            SampleFormat::I32 => build_output::<i32>(dev, &cfg, out)?,
            f => bail!("unsupported speaker sample format {f:?}"),
        };
        stream.play().context("start speaker stream")?;
        tracing::debug!("speaker opened");
        Ok(stream)
    }
}

/// Larger buffers = fewer wakeups for the whole PipeWire graph (games included).
fn pick_buffer(supported: &cpal::SupportedBufferSize, want: u32) -> cpal::BufferSize {
    match supported {
        cpal::SupportedBufferSize::Range { min, max } => cpal::BufferSize::Fixed(want.clamp(*min, *max)),
        cpal::SupportedBufferSize::Unknown => cpal::BufferSize::Default,
    }
}

fn build_input<T>(
    dev: &cpal::Device,
    cfg: &StreamConfig,
    tx: mpsc::Sender<Vec<i16>>,
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = cfg.channels as usize;
    let mut resampler = Resampler::new(cfg.sample_rate.0, MIC_RATE);
    let mut mono = Vec::new();
    let mut resampled = Vec::new();
    let mut pending: Vec<i16> = Vec::with_capacity(MIC_CHUNK * 2);

    let stream = dev.build_input_stream(
        cfg,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            mono.clear();
            for frame in data.chunks(channels) {
                let sum: f32 = frame.iter().map(|s| s.to_sample::<f32>()).sum();
                mono.push(sum / channels as f32);
            }
            resampled.clear();
            resampler.process(&mono, &mut resampled);
            pending.extend(resampled.iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16));
            while pending.len() >= MIC_CHUNK {
                let chunk: Vec<i16> = pending.drain(..MIC_CHUNK).collect();
                // Drop audio rather than block the realtime thread if the session lags.
                let _ = tx.try_send(chunk);
            }
        },
        |e| tracing::error!("mic stream error: {e}"),
        None,
    )?;
    Ok(stream)
}

fn build_output<T>(dev: &cpal::Device, cfg: &StreamConfig, out: Arc<Output>) -> Result<cpal::Stream>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = cfg.channels as usize;
    let stream = dev.build_output_stream(
        cfg,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            let mut sum_sq = 0.0f32;
            let mut frames = 0usize;
            let mut active = false;
            {
                let mut buf = out.buf.lock().unwrap();
                for frame in data.chunks_mut(channels) {
                    let s = match buf.pop_front() {
                        Some(s) => {
                            active = true;
                            s
                        }
                        None => 0.0,
                    };
                    sum_sq += s * s;
                    frames += 1;
                    let v = T::from_sample(s);
                    frame.iter_mut().for_each(|x| *x = v);
                }
            }
            let rms = (sum_sq / frames.max(1) as f32).sqrt();
            let target = (rms * 5.0).min(1.0);
            let prev = f32::from_bits(out.level.load(Relaxed));
            // Fast attack, slow release: mouth opens instantly and closes smoothly.
            let next = if target > prev { target } else { prev * 0.85 + target * 0.15 };
            out.level.store(next.to_bits(), Relaxed);
            if active {
                out.last_active_ms.store(out.epoch.elapsed().as_millis().max(1) as u64, Relaxed);
            }
        },
        |e| tracing::error!("speaker stream error: {e}"),
        None,
    )?;
    Ok(stream)
}
