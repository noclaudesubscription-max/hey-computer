// Copyright © 2026 Mayank Singh. All rights reserved.
use anyhow::{anyhow, Result};
use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig};
use std::path::Path;

/// Hardware-independent speech engine interface. Implementations can target CPU, CUDA, DirectML, etc.
pub trait SpeechEngine: Send {
    fn transcribe(&self, samples_16k: &[f32]) -> Result<String>;
}

pub struct ParakeetEngine { rec: OfflineRecognizer }

pub fn model_files_present(dir: &str) -> bool {
    ["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"].iter().all(|f| Path::new(dir).join(f).exists())
}

impl ParakeetEngine {
    /// `provider` is "cpu" today; the field exists so other execution providers can be selected later.
    pub fn load(dir: &str, provider: &str) -> Result<Self> {
        if !model_files_present(dir) { return Err(anyhow!("Speech model not found in {dir}")); }
        let p = |f: &str| Some(Path::new(dir).join(f).to_string_lossy().into_owned());
        let mut cfg = OfflineRecognizerConfig::default();
        cfg.feat_config.feature_dim = 128;
        cfg.model_config.transducer = OfflineTransducerModelConfig {
            encoder: p("encoder.int8.onnx"), decoder: p("decoder.int8.onnx"), joiner: p("joiner.int8.onnx"),
        };
        cfg.model_config.tokens = p("tokens.txt");
        cfg.model_config.model_type = Some("nemo_transducer".into());
        cfg.model_config.provider = Some(provider.into());
        cfg.model_config.num_threads = std::thread::available_parallelism().map(|n| n.get().min(8) as i32).unwrap_or(4);
        cfg.decoding_method = Some("greedy_search".into());
        let rec = OfflineRecognizer::create(&cfg).ok_or_else(|| anyhow!("Failed to load speech model"))?;
        Ok(Self { rec })
    }
}

impl SpeechEngine for ParakeetEngine {
    fn transcribe(&self, samples: &[f32]) -> Result<String> {
        let stream = self.rec.create_stream();
        stream.accept_waveform(16_000, samples);
        self.rec.decode(&stream);
        Ok(stream.get_result().map(|r| r.text.trim().to_string()).unwrap_or_default())
    }
}
