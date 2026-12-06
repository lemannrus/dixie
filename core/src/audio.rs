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
    /// Hold speech (keep it queued) while the user is talking.
    muted: AtomicBool,
    /// UI sounds (PTT beep): mixed in even while speech is muted.
    cue: Mutex<VecDeque<f32>>,
    /// Set by the first mic callback after the stream opened.
    mic_live: AtomicBool,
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
        if self.speaker_on.load(Relaxed)
            && !self.recently_played(SPEAKER_IDLE_MS)
            && self.out.cue.lock().unwrap().is_empty()
        {
            self.set_speaker(false);
        }
    }

    /// Hold (true) or release (false) queued speech playback.
    pub fn set_muted(&self, muted: bool) {
        self.out.muted.store(muted, Relaxed);
    }

    /// True once the mic stream is actually delivering audio.
    pub fn mic_live(&self) -> bool {
        self.out.mic_live.load(Relaxed)
    }

    /// Short walkie-talkie style tone: "mic is open, talk now".
    pub fn beep(&self) {
        self.tone(880.0, 0.07);
    }

    /// Lower, longer cue: Dixie stopped listening.
    pub fn beep_low(&self) {
        self.tone(440.0, 0.12);
    }

    fn tone(&self, freq: f32, secs: f32) {
        let rate = self.out.rate as f32;
        let len = (rate * secs) as usize;
        let fade = (rate * 0.01) as usize;
        let tone = (0..len).map(|i| {
            let env = (i.min(len - i) as f32 / fade as f32).min(1.0);
            (i as f32 * 2.0 * std::f32::consts::PI * freq / rate).sin() * 0.2 * env
        });
        self.out.cue.lock().unwrap().extend(tone);
        self.set_speaker(true);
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
    mic: Option<Mic>,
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
        // Prefer 48 kHz (PipeWire's graph rate on the Deck) so nothing gets resampled.
        let in_cfg = prefer_rate(
            input.default_input_config().context("mic config")?,
            input.supported_input_configs().ok().map(|c| c.collect()).unwrap_or_default(),
        );
        let out_cfg = prefer_rate(
            output.default_output_config().context("speaker config")?,
            output.supported_output_configs().ok().map(|c| c.collect()).unwrap_or_default(),
        );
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
            muted: AtomicBool::new(false),
            cue: Mutex::new(VecDeque::new()),
            mic_live: AtomicBool::new(false),
        });
        Ok(Self { input, in_cfg, output, out_cfg, out, mic_tx, mic: None, speaker: None })
    }

    fn apply(&mut self, cmd: Ctl) {
        let result = match cmd {
            Ctl::Mic(true) if self.mic.is_none() => {
                self.out.mic_live.store(false, Relaxed);
                self.open_mic().map(|m| self.mic = Some(m))
            }
            Ctl::Mic(false) => {
                self.mic = None;
                self.out.mic_live.store(false, Relaxed);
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

    fn open_mic(&self) -> Result<Mic> {
        if let Some(pw) = pw_record::available() {
            match pw.spawn(self.mic_tx.clone(), self.out.clone()) {
                Ok(child) => {
                    tracing::debug!("mic opened (pw-record)");
                    return Ok(Mic::PwRecord(child));
                }
                Err(e) => tracing::warn!("pw-record failed, falling back to ALSA: {e:#}"),
            }
        }
        self.open_cpal_mic().map(Mic::Cpal)
    }

    fn open_cpal_mic(&self) -> Result<cpal::Stream> {
        let mut cfg: StreamConfig = self.in_cfg.config();
        cfg.buffer_size = pick_buffer(self.in_cfg.buffer_size(), 1024);
        let (dev, tx, out) = (&self.input, self.mic_tx.clone(), self.out.clone());
        let stream = match self.in_cfg.sample_format() {
            SampleFormat::F32 => build_input::<f32>(dev, &cfg, tx, out)?,
            SampleFormat::I16 => build_input::<i16>(dev, &cfg, tx, out)?,
            SampleFormat::U16 => build_input::<u16>(dev, &cfg, tx, out)?,
            SampleFormat::I32 => build_input::<i32>(dev, &cfg, tx, out)?,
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

const PREFERRED_RATE: u32 = 48_000;

fn prefer_rate(
    default: cpal::SupportedStreamConfig,
    supported: Vec<cpal::SupportedStreamConfigRange>,
) -> cpal::SupportedStreamConfig {
    if default.sample_rate().0 == PREFERRED_RATE {
        return default;
    }
    supported
        .into_iter()
        .find(|r| {
            r.channels() == default.channels()
                && r.sample_format() == default.sample_format()
                && (r.min_sample_rate().0..=r.max_sample_rate().0).contains(&PREFERRED_RATE)
        })
        .map(|r| r.with_sample_rate(cpal::SampleRate(PREFERRED_RATE)))
        .unwrap_or(default)
}

pub use pw_record::{node_id, set_mic_target};

/// An open microphone. Dropping it closes the capture.
enum Mic {
    Cpal(#[allow(dead_code)] cpal::Stream),
    PwRecord(#[allow(dead_code)] pw_record::Capture),
}

/// Native PipeWire capture via `pw-record` (Linux).
///
/// Capturing through the ALSA compatibility layer made PipeWire run the whole graph
/// (game audio and the Deck's DSP chain included) in small quanta: +40% CPU while
/// the mic was open. `pw-record` with a relaxed latency costs <1%, delivers 16 kHz
/// mono directly, and can target the raw mic node, bypassing the mic DSP chain.
mod pw_record {
    use super::{Output, MIC_CHUNK, MIC_RATE};
    use anyhow::{Context, Result};
    use std::io::Read;
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::Ordering::Relaxed;
    use std::sync::{Arc, Mutex, OnceLock};
    use tokio::sync::mpsc;

    pub struct PwRecord {
        target: Option<String>,
    }

    pub struct Capture(Child);

    impl Drop for Capture {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// `Some` on Linux when pw-record is installed (checked once).
    pub fn available() -> Option<&'static PwRecord> {
        static PW: OnceLock<Option<PwRecord>> = OnceLock::new();
        PW.get_or_init(|| {
            if !cfg!(target_os = "linux") || std::env::var("DIXIE_MIC_BACKEND").as_deref() == Ok("alsa") {
                return None;
            }
            Command::new("pw-record").arg("--version").output().ok()?.status.success().then(|| {
                // Default source on purpose. The Deck's raw mic node (behind Valve's DSP
                // loopback) is cheaper but unreliable: after a reboot it can deliver
                // pure silence. pw-record with a 100 ms quantum keeps the DSP cheap.
                let target = std::env::var("DIXIE_MIC_TARGET").ok().filter(|s| !s.is_empty());
                tracing::info!("mic backend: pw-record (target: {})", target.as_deref().unwrap_or("default"));
                PwRecord { target }
            })
        })
        .as_ref()
    }

    /// Capture from this node instead of the configured one (the echo canceller).
    /// Takes effect the next time the mic opens.
    static OVERRIDE: Mutex<Option<String>> = Mutex::new(None);

    pub fn set_mic_target(target: Option<&str>) {
        *OVERRIDE.lock().unwrap() = target.map(Into::into);
    }

    /// `object.serial` of the node called `name`, via pw-dump (~30 ms). That is
    /// what a numeric `--target` means in PipeWire 1.x (not the object id).
    pub fn node_id(name: &str) -> Option<u64> {
        let out = Command::new("pw-dump").output().ok()?;
        let objs: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).ok()?;
        objs.iter().find_map(|o| {
            let props = o.pointer("/info/props")?;
            (props.get("node.name")?.as_str()? == name).then(|| props.get("object.serial")?.as_u64())?
        })
    }

    impl PwRecord {
        pub fn spawn(&self, tx: mpsc::Sender<Vec<i16>>, out: Arc<Output>) -> Result<Capture> {
            let mut cmd = Command::new("pw-record");
            cmd.args(["--rate", &MIC_RATE.to_string(), "--channels", "1", "--format", "s16", "--latency", "100ms"]);
            let target = OVERRIDE.lock().unwrap().clone().or_else(|| self.target.clone());
            if let Some(t) = &target {
                // pw-record links a node by name only when the session manager lets it;
                // the Deck's raw mic is reachable only by numeric id (ids change across
                // PipeWire restarts, so resolve on every open).
                let t = node_id(t).map(|id| id.to_string()).unwrap_or_else(|| t.clone());
                cmd.args(["--target", &t]);
            }
            let mut child = cmd
                .arg("-")
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .context("spawn pw-record")?;
            let mut stdout = child.stdout.take().context("pw-record stdout")?;
            std::thread::Builder::new().name("pw-record".into()).spawn(move || {
                // To a pipe pw-record writes Sun AU: ".snd", big-endian data offset, ...
                let mut head = [0u8; 8];
                if stdout.read_exact(&mut head).is_err() {
                    return;
                }
                let skip = if &head[..4] == b".snd" {
                    u32::from_be_bytes([head[4], head[5], head[6], head[7]]).saturating_sub(8) as u64
                } else {
                    0
                };
                if std::io::copy(&mut (&mut stdout).take(skip), &mut std::io::sink()).is_err() {
                    return;
                }
                let mut buf = vec![0u8; MIC_CHUNK * 2];
                while stdout.read_exact(&mut buf).is_ok() {
                    out.mic_live.store(true, Relaxed);
                    let chunk = buf.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
                    let _ = tx.try_send(chunk);
                }
            })?;
            Ok(Capture(child))
        }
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
    out: Arc<Output>,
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
            out.mic_live.store(true, Relaxed);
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
                let muted = out.muted.load(Relaxed);
                let mut buf = out.buf.lock().unwrap();
                let mut cue = out.cue.lock().unwrap();
                for frame in data.chunks_mut(channels) {
                    let speech = if muted {
                        0.0
                    } else {
                        match buf.pop_front() {
                            Some(s) => {
                                active = true;
                                s
                            }
                            None => 0.0,
                        }
                    };
                    sum_sq += speech * speech;
                    frames += 1;
                    let v = T::from_sample(speech + cue.pop_front().unwrap_or(0.0));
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
