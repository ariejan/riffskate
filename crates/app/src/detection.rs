//! Hardware independent, bounded work for live note and chord feedback.
//!
//! The caller supplies the latest roughly 100 ms of mono input. This module
//! downsamples before doing any quadratic work; it is intended for the UI
//! update loop, never for the audio output callback.

use std::f32::consts::TAU;

const ANALYSIS_RATE: u32 = 8_000;
const MIN_HZ: f32 = 30.0; // B0 is 30.87 Hz.
const MAX_HZ: f32 = 1_600.0;
const SILENCE_RMS: f32 = 0.005;
const MAX_HARMONICS: usize = 6;

fn decimate(samples: &[f32], rate: u32) -> (Vec<f32>, f32) {
    let step = (rate / ANALYSIS_RATE).max(1) as usize;
    let actual_rate = rate as f32 / step as f32;
    let mut reduced = Vec::with_capacity(samples.len() / step);
    for block in samples.chunks_exact(step) {
        reduced.push(block.iter().sum::<f32>() / step as f32);
    }
    if !reduced.is_empty() {
        let mean = reduced.iter().sum::<f32>() / reduced.len() as f32;
        for sample in &mut reduced {
            *sample -= mean;
        }
    }
    (reduced, actual_rate)
}

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt()
}

/// Estimate the fundamental frequency of a monophonic note, in Hz.
///
/// A cumulative mean normalized difference rejects a strong overtone as a
/// fundamental. The final parabolic interpolation removes most lag-bin error.
pub fn pitch(samples: &[f32], rate: u32) -> Option<f32> {
    if !(8_000..=192_000).contains(&rate) || samples.len() < (rate as usize / 20) {
        return None;
    }
    let samples = &samples[samples.len().saturating_sub(rate as usize / 10)..];
    let (signal, sample_rate) = decimate(samples, rate);
    if rms(&signal) < SILENCE_RMS {
        return None;
    }
    let min_lag = (sample_rate / MAX_HZ).floor().max(2.0) as usize;
    let max_lag = ((sample_rate / MIN_HZ).ceil() as usize).min(signal.len() / 2);
    if max_lag <= min_lag + 1 {
        return None;
    }

    let mut difference = vec![0.0; max_lag + 1];
    for (lag, value) in difference.iter_mut().enumerate().take(max_lag + 1).skip(1) {
        // A fixed comparison length keeps the lag scores comparable.
        *value = signal[..signal.len() - max_lag]
            .iter()
            .zip(&signal[lag..lag + signal.len() - max_lag])
            .map(|(a, b)| (a - b) * (a - b))
            .sum();
    }
    let mut running = 0.0;
    for (lag, value) in difference.iter_mut().enumerate().take(max_lag + 1).skip(1) {
        running += *value;
        *value = if running > 0.0 {
            *value * lag as f32 / running
        } else {
            1.0
        };
    }
    let mut candidate = None;
    for lag in min_lag..max_lag {
        if difference[lag] < 0.16 && difference[lag] <= difference[lag + 1] {
            candidate = Some(lag);
            break;
        }
    }
    let lag = candidate.or_else(|| {
        (min_lag..max_lag)
            .min_by(|&a, &b| difference[a].total_cmp(&difference[b]))
            .filter(|&i| difference[i] < 0.20)
    })?;
    let left = difference[lag - 1];
    let center = difference[lag];
    let right = difference[lag + 1];
    let curvature = left - 2.0 * center + right;
    let offset = if curvature.abs() > 1e-8 {
        (0.5 * (left - right) / curvature).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let hz = sample_rate / (lag as f32 + offset);
    (MIN_HZ..=MAX_HZ).contains(&hz).then_some(hz)
}

struct Partial {
    owner: usize,
    frequency: f32,
    harmonic: usize,
    cosine: Vec<f32>,
    sine: Vec<f32>,
    cc: f32,
    ss: f32,
    cs: f32,
    a: f32,
    b: f32,
}

fn partial(owner: usize, harmonic: usize, frequency: f32, sample_rate: f32, len: usize) -> Partial {
    let mut cosine = Vec::with_capacity(len);
    let mut sine = Vec::with_capacity(len);
    let mut cc = 0.0;
    let mut ss = 0.0;
    let mut cs = 0.0;
    for index in 0..len {
        let phase = TAU * frequency * index as f32 / sample_rate;
        // A short fade limits endpoint leakage without discarding most of B0.
        let edge = index.min(len - 1 - index) as f32 / (len as f32 * 0.1);
        let weight = edge.min(1.0);
        let c = phase.cos() * weight;
        let s = phase.sin() * weight;
        cosine.push(c);
        sine.push(s);
        cc += c * c;
        ss += s * s;
        cs += c * s;
    }
    Partial {
        owner,
        frequency,
        harmonic,
        cosine,
        sine,
        cc,
        ss,
        cs,
        a: 0.0,
        b: 0.0,
    }
}

fn fit_chord(samples: &[f32], sample_rate: f32, targets: &[f32], tuning_cents: f32) -> bool {
    let len = samples.len();
    let mut residual = samples.to_vec();
    for (index, sample) in residual.iter_mut().enumerate() {
        let edge = index.min(len - 1 - index) as f32 / (len as f32 * 0.1);
        *sample *= edge.min(1.0);
    }
    let input_energy = residual.iter().map(|x| x * x).sum::<f32>();
    if input_energy <= SILENCE_RMS * SILENCE_RMS * len as f32 {
        return false;
    }

    let mut partials = Vec::new();
    let tuning = 2.0_f32.powf(tuning_cents / 1_200.0);
    for (owner, &target) in targets.iter().enumerate() {
        for harmonic in 1..=MAX_HARMONICS {
            let frequency = target * tuning * harmonic as f32;
            if frequency > sample_rate * 0.45 {
                break;
            }
            partials.push(partial(owner, harmonic, frequency, sample_rate, len));
        }
    }
    // Coordinate descent solves the small, chart-selected harmonic model.
    // Repeated passes handle partials shared by two notes and nearby bass notes.
    for _ in 0..5 {
        for component in &mut partials {
            let mut yc = 0.0;
            let mut ys = 0.0;
            for ((&value, &c), &s) in residual.iter().zip(&component.cosine).zip(&component.sine) {
                yc += (value + component.a * c + component.b * s) * c;
                ys += (value + component.a * c + component.b * s) * s;
            }
            let determinant = component.cc * component.ss - component.cs * component.cs;
            if determinant < 1e-6 {
                continue;
            }
            let a = (yc * component.ss - ys * component.cs) / determinant;
            let b = (ys * component.cc - yc * component.cs) / determinant;
            for ((value, &c), &s) in residual
                .iter_mut()
                .zip(&component.cosine)
                .zip(&component.sine)
            {
                *value += (component.a - a) * c + (component.b - b) * s;
            }
            component.a = a;
            component.b = b;
        }
    }

    let mut exclusive = vec![0.0_f32; targets.len()];
    let mut fundamental = vec![0.0_f32; targets.len()];
    for component in &partials {
        let power = component.a * component.a + component.b * component.b;
        if component.harmonic == 1 {
            fundamental[component.owner] = power;
        }
        if !partials.iter().any(|other| {
            other.owner != component.owner
                && ((other.frequency / component.frequency).log2() * 1_200.0).abs() < 30.0
        }) {
            exclusive[component.owner] = exclusive[component.owner].max(power);
        }
    }
    let strongest_fundamental = fundamental.iter().copied().fold(0.0_f32, f32::max);
    let unexplained = residual.iter().map(|x| x * x).sum::<f32>() / input_energy;
    // An octave doubling can coincide exactly with the lower string's
    // harmonics. Require independent energy for each distinct pitch class.
    let classes: Vec<_> = targets
        .iter()
        .map(|&hz| ((12.0 * (hz / 440.0).log2()).round() as i32).rem_euclid(12))
        .collect();
    strongest_fundamental > 0.0
        && (0..targets.len()).all(|index| {
            (0..targets.len()).any(|member| {
                classes[member] == classes[index]
                    && exclusive[member] >= strongest_fundamental * 0.01
            })
        })
        && unexplained < 0.20
}

/// Check a chart note or chord against the latest mono input.
///
/// `targets` are exact note frequencies in Hz, including octave. `pitch` is
/// the already computed monophonic estimate, which may be absent for chords.
pub fn matches(samples: &[f32], rate: u32, targets: &[f32], pitch: Option<f32>) -> bool {
    if !(8_000..=192_000).contains(&rate)
        || samples.len() < rate as usize / 20
        || targets.is_empty()
        || targets.len() > 12
        || targets
            .iter()
            .any(|&hz| !hz.is_finite() || !(MIN_HZ..=MAX_HZ).contains(&hz))
    {
        return false;
    }
    if targets.len() == 1 {
        return pitch.is_some_and(|hz| {
            hz.is_finite() && (1_200.0 * (hz / targets[0]).log2()).abs() <= 50.0
        });
    }
    let samples = &samples[samples.len().saturating_sub(rate as usize / 10)..];
    let (signal, sample_rate) = decimate(samples, rate);
    rms(&signal) >= SILENCE_RMS
        && [0.0, -25.0, 25.0]
            .into_iter()
            .any(|cents| fit_chord(&signal, sample_rate, targets, cents))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn tone(frequency: f32, harmonics: usize) -> Vec<f32> {
        (0..RATE / 10)
            .map(|index| {
                (1..=harmonics)
                    .map(|h| {
                        (TAU * frequency * h as f32 * index as f32 / RATE as f32).sin() / h as f32
                    })
                    .sum::<f32>()
                    * 0.3
            })
            .collect()
    }

    fn chord(notes: &[f32]) -> Vec<f32> {
        let voices: Vec<_> = notes.iter().map(|&hz| tone(hz, 5)).collect();
        (0..voices[0].len())
            .map(|index| voices.iter().map(|voice| voice[index]).sum::<f32>() / notes.len() as f32)
            .collect()
    }

    #[test]
    fn pitch_covers_low_bass_and_harmonic_rich_guitar() {
        for hz in [30.87, 41.20, 82.41, 440.0, 1_318.51] {
            let estimated = pitch(&tone(hz, 5), RATE).unwrap();
            assert!(
                (1_200.0 * (estimated / hz).log2()).abs() < 30.0,
                "{hz}: {estimated}"
            );
        }
    }

    #[test]
    fn pitch_rejects_silence_and_noise() {
        assert_eq!(pitch(&vec![0.0; 4_800], RATE), None);
        let noise: Vec<_> = (0..4_800)
            .scan(123_456_789_u32, |state, _| {
                *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                Some((*state as f32 / u32::MAX as f32 - 0.5) * 0.6)
            })
            .collect();
        assert_eq!(pitch(&noise, RATE), None);
    }

    #[test]
    fn single_note_requires_the_right_octave() {
        let signal = tone(440.0, 5);
        let measured = pitch(&signal, RATE);
        assert!(matches(&signal, RATE, &[440.0], measured));
        assert!(!matches(&signal, RATE, &[220.0], measured));
        assert!(!matches(&signal, RATE, &[440.0], None));
    }

    #[test]
    fn chord_needs_every_note_and_no_extra_note() {
        let expected = [130.81, 164.81, 196.00];
        assert!(matches(&chord(&expected), RATE, &expected, None));
        let slightly_sharp: Vec<_> = expected
            .iter()
            .map(|hz| hz * 2.0_f32.powf(25.0 / 1_200.0))
            .collect();
        assert!(matches(&chord(&slightly_sharp), RATE, &expected, None));
        assert!(!matches(&chord(&expected[..2]), RATE, &expected, None));
        assert!(!matches(
            &chord(&[130.81, 164.81, 220.0]),
            RATE,
            &expected,
            None
        ));
        assert!(!matches(
            &chord(&[130.81, 164.81, 196.00, 220.0]),
            RATE,
            &expected,
            None
        ));
    }

    #[test]
    fn power_chord_needs_both_root_and_fifth() {
        let expected = [82.407, 123.471];
        assert!(matches(&chord(&expected), RATE, &expected, None));
        for note in expected {
            assert!(!matches(&tone(note, 5), RATE, &expected, None));
        }
    }

    #[test]
    fn open_guitar_chord_with_octave_doublings() {
        let expected = [82.41, 123.47, 164.81, 207.65, 246.94, 329.63];
        assert!(matches(&chord(&expected), RATE, &expected, None));
        assert!(!matches(
            &chord(&[82.41, 123.47, 164.81, 246.94, 329.63]),
            RATE,
            &expected,
            None
        ));
        assert!(!matches(
            &chord(&[123.47, 207.65, 246.94]),
            RATE,
            &expected,
            None
        ));
        assert!(!matches(
            &chord(&[82.41, 164.81, 207.65, 329.63]),
            RATE,
            &expected,
            None
        ));
        let slightly_sharp: Vec<_> = expected
            .iter()
            .map(|hz| hz * 2.0_f32.powf(20.0 / 1_200.0))
            .collect();
        assert!(matches(&chord(&slightly_sharp), RATE, &expected, None));
        let pure: Vec<_> = expected.iter().map(|&hz| tone(hz, 1)).collect();
        let pure_chord: Vec<_> = (0..pure[0].len())
            .map(|index| pure.iter().map(|voice| voice[index]).sum::<f32>() / pure.len() as f32)
            .collect();
        assert!(matches(&pure_chord, RATE, &expected, None));
    }
}
