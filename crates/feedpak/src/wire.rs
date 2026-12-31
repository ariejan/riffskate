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
    pub cover: Option<String>,
    pub preview: Option<String>,
    pub lyrics: Option<String>,
    #[serde(default)]
    pub lyric_tracks: Vec<LyricTrack>,
    pub song_timeline: Option<String>,
}
#[derive(Deserialize)]
pub struct LyricTrack {
    pub kind: String,
    pub file: String,
}

#[derive(Deserialize)]
pub struct Lyric {
    pub t: f64,
    pub d: f64,
    pub w: String,
}

impl Lyric {
    pub fn syllable(self) -> Result<Option<Syllable>> {
        let word = self.w.trim();
        let text = word.trim_end_matches(['+', '-']).trim_end();
        if text.is_empty() {
            return Ok(None);
        }
        Ok(Some(Syllable {
            at: Position(self.t),
            duration: Duration::try_from_secs_f64(self.d).context("invalid syllable duration")?,
            text: text.split_whitespace().collect::<Vec<_>>().join(" "),
            joins_next: word.ends_with('-'),
            ends_line: word.ends_with('+'),
        }))
    }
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
    pub templates: Vec<Template>,
    pub anchors: Vec<HandPosition>,
    pub handshapes: Vec<ShapeSpan>,
    pub beats: Vec<Pulse>,
    pub sections: Vec<Part>,
    pub version: Option<u32>,
}
#[derive(Deserialize)]
pub struct HandPosition {
    time: f64,
    fret: i32,
    width: Option<i32>,
}

impl HandPosition {
    pub fn anchor(self) -> Option<Anchor> {
        let fret = u8::try_from(self.fret).ok()?.max(1);
        let width = self
            .width
            .and_then(|w| u8::try_from(w).ok())
            .filter(|w| *w > 0)
            .unwrap_or(4);
        Some(Anchor {
            at: Position(self.time),
            fret,
            width,
        })
    }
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
pub struct Template {
    name: Option<String>,
    #[serde(rename = "displayName")]
    display_name: Option<String>,
}

pub fn template_name(templates: &[Template], id: i32) -> Option<&str> {
    let template = templates.get(usize::try_from(id).ok()?)?;
    [template.display_name.as_deref(), template.name.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|name| !name.is_empty())
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ShapeSpan {
    chord_id: i32,
    start_time: f64,
    end_time: f64,
}
impl ShapeSpan {
    pub fn named(self, templates: &[Template]) -> Option<HandShape> {
        let name = template_name(templates, self.chord_id)?;
        (self.start_time < self.end_time).then(|| HandShape {
            start: Position(self.start_time),
            end: Position(self.end_time),
            name: name.to_owned(),
        })
    }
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
    bt: Option<u8>,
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
    ghost: bool,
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
            (self.ghost, Ghost),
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
            let kind = match self.bt {
                Some(1) => BendKind::Release,
                Some(2) => BendKind::PreBend,
                Some(3) => BendKind::PreBendRelease,
                Some(4) => BendKind::RoundTrip,
                _ => BendKind::Up,
            };
            techniques.push(Bend { peak: b, kind });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_chord_template_display_name() {
        let chart: Chart = serde_json::from_str(
            r#"{"templates":[{"name":"C","displayName":"C/G"},{"name":"Dm","displayName":" "},{}]}"#,
        )
        .unwrap();
        let name = |id| template_name(&chart.templates, id);
        assert_eq!(name(0), Some("C/G"));
        assert_eq!(name(1), Some("Dm"));
        for id in [-1, 2, 3] {
            assert_eq!(name(id), None);
        }
    }

    #[test]
    fn reads_ghost_and_bend_intent_on_fretted_hits() {
        let hit: Hit =
            serde_json::from_str(r#"{"s":2,"f":10,"ghost":true,"bn":1.5,"bt":4}"#).unwrap();
        let note = hit.note(Some(4.), 6).unwrap();
        assert_eq!(note.at, Position(4.));
        assert_eq!(
            note.techniques,
            [
                Technique::Ghost,
                Technique::Bend {
                    peak: 1.5,
                    kind: BendKind::RoundTrip
                },
            ]
        );

        let hit: Hit = serde_json::from_str(r#"{"s":2,"f":10,"t":4,"mt":true,"bn":2}"#).unwrap();
        assert_eq!(
            hit.note(None, 6).unwrap().techniques,
            [
                Technique::Mute,
                Technique::Bend {
                    peak: 2.,
                    kind: BendKind::Up
                }
            ]
        );
    }
}
