// Copyright © 2026 Mayank Singh. All rights reserved.
use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;

pub const TARGET_RATE: u32 = 16_000;

pub struct Recorder {
    stop: Arc<AtomicBool>,
    buf: Arc<Mutex<Vec<f32>>>,
    level: Arc<AtomicU32>,
    rate: u32,
    handle: Option<JoinHandle<()>>,
}

pub fn list_input_devices() -> Vec<String> {
    cpal::default_host().input_devices().map(|d| d.filter_map(|x| x.name().ok()).collect()).unwrap_or_default()
}

fn build<T>(dev: &cpal::Device, cfg: &cpal::StreamConfig, buf: Arc<Mutex<Vec<f32>>>, level: Arc<AtomicU32>) -> Result<cpal::Stream>
where T: SizedSample, f32: FromSample<T> {
    let ch = cfg.channels as usize;
    let stream = dev.build_input_stream(
        cfg,
        move |data: &[T], _| {
            let mut peak = 0f32;
            let mut b = buf.lock().unwrap();
            for frame in data.chunks(ch) {
                let m = frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / ch as f32;
                peak = peak.max(m.abs());
                b.push(m);
            }
            level.store(peak.to_bits(), Ordering::Relaxed);
        },
        |e| log::error!("audio stream error: {e}"),
        None,
    )?;
    Ok(stream)
}

impl Recorder {
    /// Starts capturing from the named device (or the default). The stream lives on its own thread.
    pub fn start(device_name: Option<&str>) -> Result<Recorder> {
        let host = cpal::default_host();
        let dev = match device_name {
            Some(n) => host.input_devices()?.find(|d| d.name().map(|x| x == n).unwrap_or(false)),
            None => None,
        }
        .or_else(|| host.default_input_device())
        .ok_or_else(|| anyhow!("No microphone available"))?;
        let supported = dev.default_input_config().map_err(|e| anyhow!("Microphone unavailable: {e}"))?;
        let rate = supported.sample_rate().0;
        let fmt = supported.sample_format();
        let cfg: cpal::StreamConfig = supported.into();

        let stop = Arc::new(AtomicBool::new(false));
        let buf = Arc::new(Mutex::new(Vec::with_capacity(rate as usize * 30)));
        let level = Arc::new(AtomicU32::new(0));
        let (tx, rx) = mpsc::sync_channel::<Result<(), String>>(1);
        let (s2, b2, l2) = (stop.clone(), buf.clone(), level.clone());
        let handle = std::thread::spawn(move || {
            let built = match fmt {
                SampleFormat::F32 => build::<f32>(&dev, &cfg, b2, l2),
                SampleFormat::I16 => build::<i16>(&dev, &cfg, b2, l2),
                SampleFormat::U16 => build::<u16>(&dev, &cfg, b2, l2),
                SampleFormat::I32 => build::<i32>(&dev, &cfg, b2, l2),
                other => Err(anyhow!("Unsupported sample format {other:?}")),
            };
            match built.and_then(|s| s.play().map(|_| s).map_err(|e| anyhow!("{e}"))) {
                Ok(stream) => {
                    let _ = tx.send(Ok(()));
                    while !s2.load(Ordering::Relaxed) { std::thread::sleep(std::time::Duration::from_millis(10)); }
                    drop(stream);
                }
                Err(e) => { let _ = tx.send(Err(e.to_string())); }
            }
        });
        rx.recv().map_err(|_| anyhow!("audio thread died"))?.map_err(|e| anyhow!(e))?;
        Ok(Recorder { stop, buf, level, rate, handle: Some(handle) })
    }

    pub fn level(&self) -> f32 { f32::from_bits(self.level.load(Ordering::Relaxed)) }

    /// 16 kHz mono copy of what has been recorded so far (recording continues).
    pub fn snapshot(&self) -> Vec<f32> {
        let raw = self.buf.lock().unwrap().clone();
        resample(&raw, self.rate, TARGET_RATE)
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() { let _ = h.join(); }
    }

    /// Stops recording and returns 16 kHz mono samples.
    pub fn finish(mut self) -> Vec<f32> {
        self.shutdown();
        let raw = std::mem::take(&mut *self.buf.lock().unwrap());
        resample(&raw, self.rate, TARGET_RATE)
    }

    pub fn cancel(mut self) { self.shutdown(); }
}

/// Box-filter downsample / linear upsample to mono target rate.
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() { return input.to_vec(); }
    let ratio = from as f64 / to as f64;
    let out_len = (input.len() as f64 / ratio) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let start = i as f64 * ratio;
        if ratio > 1.0 {
            let (a, b) = (start as usize, ((start + ratio) as usize).min(input.len()).max(start as usize + 1));
            out.push(input[a..b].iter().sum::<f32>() / (b - a) as f32);
        } else {
            let a = start as usize;
            let frac = (start - a as f64) as f32;
            let n = input.get(a + 1).copied().unwrap_or(input[a]);
            out.push(input[a] * (1.0 - frac) + n * frac);
        }
    }
    out
}

/// Cheap energy-based speech check: true if the clip likely contains speech.
pub fn has_speech(samples: &[f32]) -> bool {
    if samples.len() < (TARGET_RATE as usize) / 4 { return false; }
    let win = 320; // 20 ms
    let loud = samples.chunks(win).filter(|w| (w.iter().map(|s| s * s).sum::<f32>() / w.len() as f32).sqrt() > 0.012).count();
    loud >= 5
}
