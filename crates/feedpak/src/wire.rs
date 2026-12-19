use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use song::*;
use std::time::Duration;

#[derive(Deserialize)]
pub struct Manifest {
    pub feedpak_version: Option<String>,
    pub title: String,
    pub artist: String,
    pub year: Option<u32>,
    pub album: Option<String>,
    pub duration: f64,
    pub arrangements: Vec<Entry>,
    pub stems: Vec<Audio>,
    pub song_timeline: Option<String>,
}
#[derive(Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: Option<String>,
    pub file: Option<String>,
    pub r#type: Option<String>,
    pub notation: Option<String>,
    pub drum_tab: Option<String>,
    pub tuning: Option<Vec<i16>>,
    pub capo: Option<u8>,
    #[serde(rename = "centOffset")]
    pub cents: Option<f32>,
}
#[derive(Deserialize)]
pub struct Audio {
    pub id: String,
    pub file: String,
    pub codec: Option<String>,
    #[serde(default)]
    pub default: String,
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Chart {
    pub tuning: Option<Vec<i16>>,
    pub capo: Option<u8>,
    #[serde(rename = "centOffset")]
    pub cents: Option<f32>,
    pub notes: Vec<Hit>,
    pub chords: Vec<Group>,
    pub beats: Vec<Pulse>,
    pub sections: Vec<Part>,
    pub version: Option<u32>,
}
#[derive(Deserialize)]
pub struct Pulse {
    time: f64,
    measure: Option<i32>,
}
#[derive(Deserialize)]
pub struct Part {
    time: f64,
    name: String,
}
impl Chart {
    pub fn timeline(self) -> (Vec<Beat>, Vec<Section>) {
        let mut beats: Vec<_> = self
            .beats
            .into_iter()
            .map(|b| Beat {
                at: Position(b.time),
                measure: b.measure.and_then(|m| m.try_into().ok()),
            })
            .collect();
        let mut sections: Vec<_> = self
            .sections
            .into_iter()
            .map(|s| Section {
                at: Position(s.time),
                name: s.name,
            })
            .collect();
        beats.sort_by(|a, b| a.at.0.total_cmp(&b.at.0));
        sections.sort_by(|a, b| a.at.0.total_cmp(&b.at.0));
        (beats, sections)
    }
}
#[derive(Deserialize)]
pub struct Group {
    pub t: f64,
    pub id: Option<i32>,
    pub notes: Vec<Hit>,
}
#[derive(Deserialize)]
pub struct Hit {
    pub t: Option<f64>,
    pub s: u8,
    f: u8,
    #[serde(default)]
    sus: f64,
    sl: Option<i16>,
    slu: Option<i16>,
    bn: Option<f32>,
    #[serde(default)]
    ho: bool,
    #[serde(default)]
    po: bool,
    #[serde(default)]
    hm: bool,
    #[serde(default)]
    hp: bool,
    #[serde(default)]
    pm: bool,
    #[serde(default)]
    mt: bool,
    #[serde(default)]
    vb: bool,
    #[serde(default)]
    tr: bool,
    #[serde(default)]
    ac: bool,
    #[serde(default)]
    tp: bool,
    #[serde(default)]
    ln: bool,
    #[serde(default)]
    fhm: bool,
    #[serde(default)]
    plk: bool,
    #[serde(default)]
    slp: bool,
}
impl Hit {
    pub fn note(self, chord: Option<f64>, strings: usize) -> Result<Note> {
        use Technique::*;
        ensure!(
            (self.s as usize) < strings,
            "string {} outside tuning",
            self.s
        );
        let mut techniques = Vec::new();
        for (flag, tech) in [
            (self.ho, Hammer),
            (self.po, Pull),
            (self.hm, Harmonic),
            (self.hp, Pinch),
            (self.pm, PalmMute),
            (self.mt, Mute),
            (self.vb, Vibrato),
            (self.tr, Tremolo),
            (self.ac, Accent),
            (self.tp, Tap),
            (self.ln, Link),
            (self.fhm, HandMute),
            (self.plk, Pop),
            (self.slp, Slap),
        ] {
            if flag {
                techniques.push(tech)
            }
        }
        if let Some(f) = self.sl.filter(|x| *x >= 0) {
            techniques.push(Slide(f))
        }
        if let Some(f) = self.slu.filter(|x| *x >= 0) {
            techniques.push(UnpitchedSlide(f))
        }
        if let Some(b) = self.bn.filter(|x| *x != 0.) {
            techniques.push(Bend(b))
        }
        Ok(Note {
            at: Position(chord.or(self.t).context("missing note time t")?),
            string: StringIndex(self.s),
            fret: self.f,
            sustain: Duration::try_from_secs_f64(self.sus)?,
            techniques,
        })
    }
}
