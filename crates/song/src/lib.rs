//! Positions in seconds from the first audio frame, independent of display order.
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct Position(pub f64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StringIndex(pub u8);

#[derive(Debug)]
pub struct Syllable {
    pub at: Position,
    pub duration: Duration,
    pub text: String,
    pub joins_next: bool,
    pub ends_line: bool,
}

#[derive(Debug)]
pub struct Song {
    pub metadata: Metadata,
    pub arrangements: Vec<Arrangement>,
    pub stems: Vec<Stem>,
    pub beats: Vec<Beat>,
    pub sections: Vec<Section>,
}
#[derive(Debug)]
pub struct Metadata {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub year: Option<u32>,
    pub duration: Duration,
}
#[derive(Debug)]
pub struct Stem {
    pub id: String,
    pub path: String,
    pub codec: String,
    pub enabled: bool,
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Instrument {
    Guitar,
    Bass,
}
#[derive(Debug)]
pub struct Arrangement {
    pub id: String,
    pub name: String,
    pub instrument: Instrument,
    pub tuning: Tuning,
    pub notes: Vec<Note>,
    pub chords: Vec<Chord>,
    pub anchors: Vec<Anchor>,
    pub handshapes: Vec<HandShape>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub at: Position,
    pub fret: u8,
    pub width: u8,
}

impl Arrangement {
    pub fn count(&self) -> usize {
        self.notes.len() + self.chords.iter().map(|c| c.notes.len()).sum::<usize>()
    }
}
#[derive(Debug)]
pub struct Tuning {
    pub offsets: Vec<i16>,
    pub capo: u8,
    pub cents: f32,
}
impl Tuning {
    /// Frequency of a fretted string, including tuning offsets, capo and fine tuning.
    pub fn frequency(&self, instrument: Instrument, string: StringIndex, fret: u8) -> Option<f32> {
        let open: &[i16] = match (instrument, self.offsets.len()) {
            (Instrument::Bass, 4) => &[28, 33, 38, 43],
            (Instrument::Bass, 5) => &[23, 28, 33, 38, 43],
            (Instrument::Bass, 6) => &[23, 28, 33, 38, 43, 48],
            (Instrument::Guitar, 6) => &[40, 45, 50, 55, 59, 64],
            (Instrument::Guitar, 7) => &[35, 40, 45, 50, 55, 59, 64],
            (Instrument::Guitar, 8) => &[30, 35, 40, 45, 50, 55, 59, 64],
            _ => return None,
        };
        let index = usize::from(string.0);
        let midi = *open.get(index)? as f32
            + f32::from(*self.offsets.get(index)?)
            + f32::from(self.capo)
            + f32::from(fret)
            + self.cents / 100.0;
        let hz = 440.0 * 2.0_f32.powf((midi - 69.0) / 12.0);
        hz.is_finite().then_some(hz)
    }

    pub fn labels(&self, instrument: Instrument) -> Vec<&'static str> {
        let base: &[i16] = match (instrument, self.offsets.len()) {
            (Instrument::Bass, 5) => &[11, 4, 9, 2, 7],
            (Instrument::Bass, 6) => &[11, 4, 9, 2, 7, 0],
            (_, 7) => &[11, 4, 9, 2, 7, 11, 4],
            (_, 8) => &[6, 11, 4, 9, 2, 7, 11, 4],
            _ => &[4, 9, 2, 7, 11, 4],
        };
        self.offsets
            .iter()
            .zip(base)
            .map(|(&o, b)| {
                [
                    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
                ][(o.rem_euclid(12) + b) as usize % 12]
            })
            .collect()
    }
}

#[derive(Debug)]
pub struct Beat {
    pub at: Position,
    pub measure: Option<u32>,
}
#[derive(Debug)]
pub struct Section {
    pub at: Position,
    pub name: String,
}
#[derive(Debug)]
pub struct Note {
    pub at: Position,
    pub string: StringIndex,
    pub fret: u8,
    pub sustain: Duration,
    pub techniques: Vec<Technique>,
}
#[derive(Debug)]
pub struct Chord {
    pub at: Position,
    pub template: Option<i32>,
    pub name: Option<String>,
    pub notes: Vec<Note>,
}
#[derive(Debug)]
pub struct HandShape {
    pub start: Position,
    pub end: Position,
    pub name: String,
}
#[derive(Debug, PartialEq)]
pub enum Technique {
    Slide(i16),
    UnpitchedSlide(i16),
    Bend { peak: f32, kind: BendKind },
    Hammer,
    Pull,
    Harmonic,
    Pinch,
    PalmMute,
    Mute,
    Vibrato,
    Tremolo,
    Accent,
    Ghost,
    Tap,
    Link,
    HandMute,
    Pop,
    Slap,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BendKind {
    #[default]
    Up,
    Release,
    PreBend,
    PreBendRelease,
    RoundTrip,
}

#[cfg(test)]
mod tuning_tests {
    use super::{Instrument, StringIndex, Tuning};

    #[test]
    fn frequencies_include_instrument_offsets_capo_and_cents() {
        let guitar = Tuning {
            offsets: vec![0; 6],
            capo: 0,
            cents: 0.0,
        };
        assert!(
            (guitar
                .frequency(Instrument::Guitar, StringIndex(0), 0)
                .unwrap()
                - 82.4069)
                .abs()
                < 0.01
        );
        assert!(
            (guitar
                .frequency(Instrument::Guitar, StringIndex(5), 0)
                .unwrap()
                - 329.6276)
                .abs()
                < 0.01
        );
        let bass = Tuning {
            offsets: vec![-2, 0, 0, 0],
            capo: 2,
            cents: 100.0,
        };
        assert!(
            (bass.frequency(Instrument::Bass, StringIndex(0), 0).unwrap() - 43.6535).abs() < 0.01
        );
        assert!(
            bass.frequency(Instrument::Bass, StringIndex(4), 0)
                .is_none()
        );

        for (instrument, strings, first_hz, last_hz) in [
            (Instrument::Guitar, 7, 61.735, 329.628),
            (Instrument::Guitar, 8, 46.249, 329.628),
            (Instrument::Bass, 5, 30.868, 98.0),
            (Instrument::Bass, 6, 30.868, 130.813),
        ] {
            let tuning = Tuning {
                offsets: vec![0; strings],
                capo: 0,
                cents: 0.0,
            };
            assert!(
                (tuning.frequency(instrument, StringIndex(0), 0).unwrap() - first_hz).abs() < 0.01
            );
            assert!(
                (tuning
                    .frequency(instrument, StringIndex((strings - 1) as u8), 0)
                    .unwrap()
                    - last_hz)
                    .abs()
                    < 0.01
            );
        }
    }
}
