//! Single producer audio capture. The device callback only writes atomics; the UI
//! reads a recent window without holding up the device.
use anyhow::{Context, Result, bail, ensure};
use cpal::{
    FromSample, Sample, SampleFormat,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst},
};

struct Capture {
    slots: Vec<AtomicU32>,
    claimed: AtomicU64,
    written: AtomicU64,
    last_read: AtomicU64,
    failed: AtomicBool,
}

impl Capture {
    fn new(capacity: usize) -> Self {
        Self {
            slots: (0..capacity).map(|_| AtomicU32::new(0)).collect(),
            claimed: AtomicU64::new(0),
            written: AtomicU64::new(0),
            last_read: AtomicU64::new(0),
            failed: AtomicBool::new(false),
        }
    }

    fn write<T: Sample>(&self, data: &[T], channels: usize, channel: usize)
    where
        f32: FromSample<T>,
    {
        // The callback is the sole writer. Publish each frame only after its
        // slot is filled so readers never treat a pending sample as complete.
        let mut next = self.written.load(SeqCst);
        for frame in data.chunks_exact(channels) {
            self.claimed.store(next + 1, SeqCst);
            let sample = f32::from_sample(frame[channel]);
            let sample = if sample.is_finite() {
                sample.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            self.slots[next as usize % self.slots.len()].store(sample.to_bits(), SeqCst);
            next += 1;
            self.written.store(next, SeqCst);
        }
    }

    fn read(&self, out: &mut Vec<f32>, window: usize) -> bool {
        let end = self.written.load(SeqCst);
        if end < window as u64 {
            return false;
        }
        if end == self.last_read.load(SeqCst) {
            return false;
        }
        let start = end - window as u64;
        out.resize(window, 0.0);
        for (offset, sample) in out.iter_mut().enumerate() {
            *sample = f32::from_bits(
                self.slots[(start as usize + offset) % self.slots.len()].load(SeqCst),
            );
        }
        // Reject a window whose slots may have been overwritten while reading.
        if self.claimed.load(SeqCst) > start + self.slots.len() as u64 {
            return false;
        }
        self.last_read.store(end, SeqCst);
        true
    }
}

pub fn input_devices() -> Result<Vec<String>> {
    cpal::default_host()
        .input_devices()
        .context("listing audio input devices")?
        .map(|device| {
            Ok(device
                .description()
                .context("reading audio input device name")?
                .name()
                .to_owned())
        })
        .collect()
}

pub struct Input {
    _stream: cpal::Stream,
    capture: Arc<Capture>,
    rate: u32,
    window: usize,
}

impl Input {
    /// Open a zero-based channel on a named device, or the system default.
    pub fn open(device: Option<&str>, channel: usize) -> Result<Self> {
        let host = cpal::default_host();
        let device = if let Some(name) = device {
            host.input_devices()
                .context("listing audio input devices")?
                .find(|candidate| candidate.description().is_ok_and(|d| d.name() == name))
                .with_context(|| format!("audio input device {name:?} not found"))?
        } else {
            host.default_input_device()
                .context("no default audio input device — select one in system settings")?
        };
        let config = device
            .default_input_config()
            .context("querying default audio input")?;
        let rate = config.sample_rate();
        ensure!(
            (8000..=192000).contains(&rate),
            "unsupported input rate {rate}"
        );
        let channels = config.channels() as usize;
        ensure!(
            channel < channels,
            "input channel {} is out of range for {channels} channels",
            channel.saturating_add(1)
        );
        let window = (rate as usize).div_ceil(10);
        let capture = Arc::new(Capture::new(window * 4));
        let writer = capture.clone();
        let errors = capture.clone();
        let on_error = move |error: cpal::Error| {
            if !matches!(
                error.kind(),
                cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied
            ) {
                errors.failed.store(true, SeqCst);
            }
        };
        macro_rules! build {
            ($ty:ty) => {
                device.build_input_stream(
                    config.config(),
                    move |data: &[$ty], _: &cpal::InputCallbackInfo| {
                        writer.write(data, channels, channel);
                    },
                    on_error,
                    None,
                )?
            };
        }
        let stream = match config.sample_format() {
            SampleFormat::F32 => build!(f32),
            SampleFormat::I16 => build!(i16),
            SampleFormat::U16 => build!(u16),
            SampleFormat::I32 => build!(i32),
            SampleFormat::F64 => build!(f64),
            other => bail!("unsupported input sample format {other:?}"),
        };
        stream.play().context("starting audio input")?;
        Ok(Self {
            _stream: stream,
            capture,
            rate,
            window,
        })
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }
    pub fn failed(&self) -> bool {
        self.capture.failed.load(SeqCst)
    }
    /// Copy the most recent 100 ms of the selected channel into `samples`.
    pub fn read(&self, samples: &mut Vec<f32>) -> bool {
        self.capture.read(samples, self.window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_selected_channel_and_latest_window() {
        let capture = Capture::new(8);
        let mut samples = vec![9.0];
        assert!(!capture.read(&mut samples, 3));
        assert_eq!(samples, [9.0]);
        capture.write(&[0.0_f32, 1.0, 0.25, 0.75, -0.5, 0.5], 2, 0);
        assert!(capture.read(&mut samples, 3));
        assert_eq!(samples, [0.0, 0.25, -0.5]);
        assert!(!capture.read(&mut samples, 3));
        capture.write(&[0.75_f32, 0.8, 1.0, 0.9, -1.0, 0.2], 2, 0);
        assert!(capture.read(&mut samples, 3));
        assert_eq!(samples, [0.75, 1.0, -1.0]);
        capture.write(&[0.1_f32, 0.0, 0.2, 0.0, 0.3, 0.0, 0.4, 0.0], 2, 0);
        assert!(capture.read(&mut samples, 3));
        assert_eq!(samples, [0.2, 0.3, 0.4]);
    }

    #[test]
    fn normalizes_integer_input_and_sanitizes_nonfinite_samples() {
        let capture = Capture::new(8);
        let mut samples = Vec::new();
        capture.write(&[i16::MIN, 0, i16::MAX], 1, 0);
        assert!(capture.read(&mut samples, 3));
        assert_eq!(samples[0], -1.0);
        assert_eq!(samples[1], 0.0);
        assert!(samples[2] > 0.99);
        capture.write(&[f32::NAN], 1, 0);
        assert!(capture.read(&mut samples, 1));
        assert_eq!(samples, [0.0]);
    }
}
