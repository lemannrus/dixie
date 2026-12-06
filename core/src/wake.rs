//! Offline wake word ("Дикси") with sherpa-onnx open-vocabulary keyword spotting.
//!
//! Model: sherpa-onnx-streaming-zipformer-small-ru-vosk-int8 (Russian streaming
//! zipformer transducer, ~28 MB). The keyword is given as BPE tokens of that
//! model, so no training is needed; see deploy/fetch-wake-model.sh.

use anyhow::{bail, Context, Result};
use std::path::Path;
use std::sync::mpsc as std_mpsc;
use tokio::sync::mpsc;

/// "дикси" in the model's BPE tokens (sentencepiece encode of bpe.model).
const KEYWORDS: &str = "▁д и к си @дикси\n";

pub struct Wake {
    tx: std_mpsc::SyncSender<Vec<i16>>,
}

impl Wake {
    /// Load the model on a dedicated thread; each detection sends `()` to `hits`.
    pub fn spawn(model_dir: &Path, threshold: f32, hits: mpsc::Sender<()>) -> Result<Self> {
        let file = |name: &str| -> Result<String> {
            let p = model_dir.join(name);
            if !p.is_file() {
                bail!("wake model file missing: {} (run deploy/fetch-wake-model.sh)", p.display());
            }
            Ok(p.to_string_lossy().into_owned())
        };
        let mut cfg = sherpa_onnx::KeywordSpotterConfig::default();
        cfg.model_config.transducer.encoder = Some(file("encoder.int8.onnx")?);
        cfg.model_config.transducer.decoder = Some(file("decoder.onnx")?);
        cfg.model_config.transducer.joiner = Some(file("joiner.int8.onnx")?);
        cfg.model_config.tokens = Some(file("tokens.txt")?);
        cfg.model_config.num_threads = 1;
        cfg.keywords_score = 1.5;
        cfg.keywords_threshold = threshold;
        cfg.keywords_buf = Some(KEYWORDS.into());

        // Bounded: if the detector falls behind, drop audio rather than queue it.
        let (tx, rx) = std_mpsc::sync_channel::<Vec<i16>>(16);
        let (ready_tx, ready_rx) = std_mpsc::channel::<Result<()>>();
        std::thread::Builder::new()
            .name("wake".into())
            .spawn(move || {
                let Some(kws) = sherpa_onnx::KeywordSpotter::create(&cfg) else {
                    let _ = ready_tx.send(Err(anyhow::anyhow!("cannot load wake word model")));
                    return;
                };
                let stream = kws.create_stream();
                let _ = ready_tx.send(Ok(()));
                let mut buf = Vec::new();
                while let Ok(chunk) = rx.recv() {
                    buf.clear();
                    buf.extend(chunk.iter().map(|&s| s as f32 / 32768.0));
                    stream.accept_waveform(16_000, &buf);
                    while kws.is_ready(&stream) {
                        kws.decode(&stream);
                        if kws.get_result(&stream).is_some_and(|r| !r.keyword.is_empty()) {
                            kws.reset(&stream);
                            let _ = hits.try_send(());
                        }
                    }
                }
            })
            .context("spawn wake thread")?;
        ready_rx.recv().context("wake thread died")??;
        tracing::info!("wake word ready (threshold {threshold})");
        Ok(Self { tx })
    }

    /// Feed 16 kHz mono audio. Never blocks.
    pub fn feed(&self, chunk: &[i16]) {
        let _ = self.tx.try_send(chunk.to_vec());
    }
}
