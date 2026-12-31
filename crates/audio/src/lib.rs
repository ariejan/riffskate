//! Single UI writer and single device writer. The callback never waits for the UI.
mod decode;
mod input;
use anyhow::{Context, Result, bail, ensure};
use cpal::{
    ErrorKind, FromSample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
pub use input::{Input, input_devices};
use song::Position;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
    },
    time::Instant,
};

const PLAY: u64 = 1 << 32;
const GENERATION: u64 = 1 << 33;

#[derive(Default)]
struct Shared {
    // One atomic transaction: generation, play bit and target frame.
    command: AtomicU64,
    gain: AtomicU64,
    failed: AtomicBool,
    // The callback publishes a coherent snapshot using an odd/even sequence.
    sequence: AtomicU64,
    ack: AtomicU64,
    start: AtomicU64,
    end: AtomicU64,
    due: AtomicU64,
}
impl Shared {
    fn on_output_error(&self, kind: ErrorKind) {
        // DeviceChanged means CPAL already rerouted the running stream.
        if !matches!(
            kind,
            ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied
        ) {
            self.failed.store(true, SeqCst);
        }
    }
    fn publish(&self, cmd: u64, start: u64, end: u64, due: u64) {
        self.sequence.fetch_add(1, SeqCst);
        self.ack.store(cmd, SeqCst);
        self.start.store(start, SeqCst);
        self.end.store(end, SeqCst);
        self.due.store(due, SeqCst);
        self.sequence.fetch_add(1, SeqCst);
    }
    fn frame(&self, now: u64, len: u64) -> u64 {
        let cmd = self.command.load(SeqCst);
        let target = cmd as u32 as u64;
        if cmd & PLAY == 0 {
            return target;
        }
        loop {
            let seq = self.sequence.load(SeqCst);
            if self.ack.load(SeqCst) != cmd {
                return target;
            }
            let start = self.start.load(SeqCst);
            let end = self.end.load(SeqCst);
            let due = self.due.load(SeqCst);
            if seq.is_multiple_of(2) && seq == self.sequence.load(SeqCst) {
                return (start + now)
                    .saturating_sub(due)
                    .max(target)
                    .min(end)
                    .min(len);
            }
        }
    }
    fn set(&self, target: u64, play: bool) {
        let generation = (self.command.load(SeqCst) & !(GENERATION - 1)).wrapping_add(GENERATION);
        self.command
            .store(generation | target | if play { PLAY } else { 0 }, SeqCst);
    }
}
struct Output {
    samples: Vec<f32>,
    shared: Arc<Shared>,
    last: u64,
    cursor: u64,
}
impl Output {
    fn fill<T: SizedSample + FromSample<f32>>(&mut self, out: &mut [T], channels: usize, due: u64) {
        let cmd = self.shared.command.load(SeqCst);
        out.fill(T::EQUILIBRIUM);
        if cmd & PLAY == 0 {
            return;
        }
        if self.last != cmd {
            self.cursor = cmd as u32 as u64;
            self.last = cmd
        }
        let start = self.cursor;
        let gain = self.shared.gain.load(SeqCst) as f32 / 100.;
        for frame in out.chunks_exact_mut(channels) {
            if self.cursor < self.samples.len() as u64 / 2 {
                let i = self.cursor as usize * 2;
                let l = self.samples[i];
                let r = self.samples[i + 1];
                let sample = |s: f32| T::from_sample((s * gain).clamp(-1., 1.));
                if channels == 1 {
                    frame[0] = sample((l + r) * 0.5)
                } else {
                    frame[0] = sample(l);
                    frame[1] = sample(r)
                }
            }
            self.cursor += 1;
        }
        self.shared.publish(cmd, start, self.cursor, due)
    }
}
pub struct Player {
    _stream: cpal::Stream,
    shared: Arc<Shared>,
    epoch: Instant,
    rate: u32,
    len: u64,
}
pub fn output_devices() -> Result<Vec<String>> {
    cpal::default_host()
        .output_devices()?
        .map(|d| Ok(d.description()?.name().to_owned()))
        .collect()
}
impl Player {
    pub fn open(stems: impl Iterator<Item = Result<Vec<u8>>>) -> Result<Self> {
        Self::open_inner(stems, None)
    }
    /// Play a centered excerpt of the default mix. The buffer itself is cropped
    /// so playback ends even when the UI is not polling.
    pub fn open_excerpt(stems: impl Iterator<Item = Result<Vec<u8>>>) -> Result<Self> {
        Self::open_inner(stems, Some(30))
    }
    fn open_inner(
        stems: impl Iterator<Item = Result<Vec<u8>>>,
        seconds: Option<u32>,
    ) -> Result<Self> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .context("no default output device — select one in system settings")?;
        let config = device
            .default_output_config()
            .context("querying default audio output")?;
        let rate = config.sample_rate();
        ensure!(
            (8000..=192000).contains(&rate),
            "unsupported output rate {rate}"
        );
        let samples = excerpt(decode::mix(stems, rate)?, rate, seconds);
        let len = samples.len() as u64 / 2;
        let shared = Arc::new(Shared::default());
        shared.gain.store(80, SeqCst);
        let mut output = Output {
            samples,
            shared: shared.clone(),
            last: 0,
            cursor: 0,
        };
        let epoch = Instant::now();
        let channels = config.channels() as usize;
        let errors = shared.clone();
        let on_error = move |e: cpal::Error| errors.on_output_error(e.kind());
        macro_rules! build {
            ($ty:ty) => {
                device.build_output_stream(
                    config.config(),
                    move |out: &mut [$ty], info: &cpal::OutputCallbackInfo| {
                        let ts = info.timestamp();
                        let due = epoch.elapsed() + ts.playback.duration_since(ts.callback);
                        output.fill(out, channels, (due.as_secs_f64() * rate as f64) as u64);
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
            other => bail!("unsupported device sample format {other:?}"),
        };
        stream.play()?;
        Ok(Self {
            _stream: stream,
            shared,
            epoch,
            rate,
            len,
        })
    }
    fn frame(&self) -> u64 {
        self.shared.frame(
            (self.epoch.elapsed().as_secs_f64() * self.rate as f64) as u64,
            self.len,
        )
    }
    pub fn position(&self) -> Position {
        Position(self.frame() as f64 / self.rate as f64)
    }
    pub fn duration(&self) -> f64 {
        self.len as f64 / self.rate as f64
    }
    pub fn failed(&self) -> bool {
        self.shared.failed.load(SeqCst)
    }
    pub fn playing(&self) -> bool {
        self.shared.command.load(SeqCst) & PLAY != 0 && self.frame() < self.len
    }
    pub fn toggle(&mut self) {
        let frame = self.frame();
        self.shared
            .set(if frame == self.len { 0 } else { frame }, !self.playing())
    }
    pub fn seek(&mut self, pos: Position) {
        self.shared.set(
            ((pos.0 * self.rate as f64).round() as u64).min(self.len),
            self.playing(),
        )
    }
    pub fn volume(&self) -> u64 {
        self.shared.gain.load(SeqCst)
    }
    pub fn set_volume(&mut self, value: u64) {
        self.shared.gain.store(value.min(100), SeqCst)
    }
}

fn excerpt(samples: Vec<f32>, rate: u32, seconds: Option<u32>) -> Vec<f32> {
    let Some(seconds) = seconds else {
        return samples;
    };
    let frames = samples.len() / 2;
    let wanted = frames.min(rate as usize * seconds as usize);
    let start = (frames - wanted) / 2;
    samples[start * 2..(start + wanted) * 2].to_vec()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_output_switch_keeps_playback_alive() {
        let shared = Shared::default();
        shared.set(10, true);
        let command = shared.command.load(SeqCst);
        shared.publish(command, 10, 20, 100);
        shared.on_output_error(ErrorKind::DeviceChanged);
        assert!(!shared.failed.load(SeqCst));
        assert_eq!(shared.frame(105, 50), 15);

        // A later notification cannot revive a genuinely failed stream.
        shared.on_output_error(ErrorKind::DeviceNotAvailable);
        shared.on_output_error(ErrorKind::DeviceChanged);
        assert!(shared.failed.load(SeqCst));
    }
    #[test]
    fn transport() {
        let s = Arc::new(Shared::default());
        s.gain.store(50, SeqCst);
        let mut device = Output {
            samples: (0..20).map(|i| i as f32 / 20.).collect(),
            shared: s.clone(),
            last: 0,
            cursor: 0,
        };
        let mut buf = [1f32; 8];
        device.fill(&mut buf, 2, 0);
        assert_eq!(buf, [0.; 8]);
        s.set(0, true);
        device.fill(&mut buf, 2, 10);
        assert_eq!(s.frame(9, 10), 0);
        assert_eq!(s.frame(12, 10), 2);
        assert_eq!(s.frame(99, 10), 4);
        s.set(2, false);
        assert_eq!(s.frame(99, 10), 2);
        device.fill(&mut buf, 2, 100);
        assert_eq!(buf, [0.; 8]);
        s.set(2, true);
        device.fill(&mut buf, 2, 102);
        assert_eq!(buf[0], 0.1);
        s.set(8, true);
        assert_eq!(s.frame(103, 10), 8);
        device.fill(&mut buf, 2, 104);
        assert_eq!(buf[0], 0.4);
        assert_eq!(s.frame(108, 10), 10);
        s.set(0, false);
        assert_eq!(s.frame(200, 10), 0);
    }
    #[test]
    fn excerpt_crops_centered_stereo_frames() {
        let samples: Vec<_> = (0..20).map(|i| i as f32).collect();
        assert_eq!(excerpt(samples.clone(), 2, Some(3)), samples[4..16]);
        assert_eq!(excerpt(samples.clone(), 2, Some(30)), samples);
    }
}
