//! Positions in seconds from the first audio frame, independent of display order.
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct Position(pub f64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StringIndex(pub u8);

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
    pub handshapes: Vec<HandShape>,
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
