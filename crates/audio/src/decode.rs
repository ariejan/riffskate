use anyhow::{Context, Result, ensure};
use audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Async, FixedAsync, Resampler, SincInterpolationParameters, WindowFunction};
use std::io::Cursor;
use symphonia::core::{formats::TrackType, io::MediaSourceStream};

const MAX_FRAMES: usize = 32_000_000;

fn decode(bytes: Vec<u8>) -> Result<(Vec<f32>, u32)> {
    let input = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let mut reader = symphonia::default::get_probe()
        .probe(
            &Default::default(),
            input,
            Default::default(),
            Default::default(),
        )
        .context("expected Ogg Vorbis or PCM WAV")?;
    let track = reader
        .default_track(TrackType::Audio)
        .context("missing audio track")?;
    let id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .context("missing codec parameters")?;
    let mut decoder =
        symphonia::default::get_codecs().make_audio_decoder(params, &Default::default())?;
    let mut scratch = vec![];
    let mut frames = vec![];
    let mut rate = 0;
    while let Some(packet) = reader.next_packet()? {
        if packet.track_id != id {
            continue;
        }
        let buf = decoder.decode(&packet)?;
        let channels = buf.spec().channels().count();
        ensure!((1..=2).contains(&channels), "expected mono or stereo audio");
        let hz = buf.spec().rate();
        ensure!(
            (8000..=192000).contains(&hz) && (rate == 0 || hz == rate),
            "unsupported or changing sample rate {hz}"
        );
        rate = hz;
        let samples = buf.samples_interleaved();
        ensure!(
            frames.len() / 2 + samples / channels <= MAX_FRAMES,
            "decoded track exceeds 32M frames"
        );
        scratch.resize(samples, 0f32);
        buf.copy_to_slice_interleaved(&mut scratch);
        for frame in scratch.chunks_exact(channels) {
            frames.extend_from_slice(&[frame[0], frame[channels - 1]])
        }
    }
    ensure!(!frames.is_empty(), "empty audio track");
    Ok((frames, rate))
}
fn convert(input: Vec<f32>, from: u32, to: u32) -> Result<Vec<f32>> {
    if from == to {
        return Ok(input);
    }
    let ratio = to as f64 / from as f64;
    let len = input.len() / 2;
    ensure!(
        (len as f64 * ratio) <= MAX_FRAMES as f64,
        "converted audio exceeds 32M frames"
    );
    let params = SincInterpolationParameters::new(128, WindowFunction::Blackman2);
    let mut src = Async::<f32>::new_sinc(ratio, 1., &params, 1024, 2, FixedAsync::Input)?;
    let capacity = src.process_all_needed_output_len(len);
    let mut out = vec![0.; capacity * 2];
    let (_, written) = src.process_all_into_buffer(
        &InterleavedSlice::new(&input, 2, len)?,
        &mut InterleavedSlice::new_mut(&mut out, 2, capacity)?,
        len,
        None,
    )?;
    out.truncate(written * 2);
    Ok(out)
}
pub(super) fn mix(stems: impl Iterator<Item = Result<Vec<u8>>>, rate: u32) -> Result<Vec<f32>> {
    let mut mix: Vec<f32> = vec![];
    for (i, data) in stems.enumerate() {
        let (samples, hz) =
            decode(data?).with_context(|| format!("decoding selected stem {}", i + 1))?;
        let track = convert(samples, hz, rate)?;
        if mix.is_empty() {
            mix = track;
            continue;
        }
        mix.resize(mix.len().max(track.len()), 0.);
        for (dst, s) in mix.iter_mut().zip(track) {
            *dst += s
        }
    }
    ensure!(
        !mix.is_empty(),
        "no stems enabled — set default: true on a playable stem"
    );
    ensure!(
        mix.iter().all(|s| s.is_finite()),
        "non-finite sample in recording"
    );
    Ok(mix)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vorbis_and_conversion() {
        let bytes =
            include_bytes!("../../../docs/reference/examples/minimal.feedpak/stems/full.ogg");
        let samples = mix([Ok(bytes.to_vec())].into_iter(), 48000).unwrap();
        assert!(
            (samples.len() as i64 - 192000).abs() < 2048,
            "{}",
            samples.len()
        );
    }
}
#[cfg(test)]
#[test]
fn mono_pcm_mix() {
    let mut wav = b"RIFF".to_vec();
    wav.extend(40u32.to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(44100u32.to_le_bytes());
    wav.extend(88200u32.to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(4u32.to_le_bytes());
    wav.extend(8192i16.to_le_bytes());
    wav.extend((-8192i16).to_le_bytes());
    assert_eq!(
        mix([Ok(wav.clone()), Ok(wav)].into_iter(), 44100).unwrap(),
        [0.5, 0.5, -0.5, -0.5]
    );
}

#[cfg(test)]
#[test]
fn resampling_keeps_impulse_aligned() {
    let mut samples = vec![0.; 64_000];
    samples[32_000] = 1.;
    let output = convert(samples, 32_000, 48_000).unwrap();
    let peak = output
        .as_chunks::<2>()
        .0
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a[0].total_cmp(&b[0]))
        .unwrap()
        .0;
    assert!(peak.abs_diff(24_000) <= 1, "impulse at frame {peak}");
}
