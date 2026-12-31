//! Independent, read-only package import.
mod source;
mod wire;
use anyhow::{Context, Result, bail, ensure};
use song::*;
use source::{MIB, Source};
use std::{path::Path, time::Duration};
use wire::*;

pub struct Package {
    pub song: Song,
    source: Source,
    cover: Option<String>,
    preview: Option<String>,
    lyrics: Option<String>,
}
impl Package {
    pub fn open(path: &Path) -> Result<Self> {
        let mut source =
            Source::open(path).with_context(|| format!("opening {}", path.display()))?;
        let m: Manifest = yaml_serde::from_slice(
            &source
                .read("manifest.yaml", MIB / 4)
                .context("reading manifest.yaml")?,
        )
        .context("invalid manifest.yaml")?;
        let legacy =
            m.feedpak_version.is_none() || path.extension().is_some_and(|x| x == "sloppak");
        let version = semver::Version::parse(m.feedpak_version.as_deref().unwrap_or("1.0.0"))
            .context("invalid feedpak_version")?;
        ensure!(
            version.major == 1,
            "unsupported Feedpak {version}, expected 1.x"
        );
        ensure!(
            !m.stems.is_empty() && m.stems.len() <= 64,
            "expected 1–64 stems"
        );
        let mut stems = Vec::new();
        for a in m.stems {
            source
                .check(&a.file)
                .with_context(|| format!("checking {}", a.file))?;
            let enabled = match a.default.to_ascii_lowercase().as_str() {
                "true" | "on" | "yes" => true,
                "false" | "off" | "no" | "" => false,
                _ => bail!("invalid default for stem {}", a.id),
            };
            let codec = a
                .codec
                .unwrap_or_else(|| {
                    match a
                        .file
                        .rsplit('.')
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .as_str()
                    {
                        "ogg" => "vorbis".into(),
                        "wav" => "pcm".into(),
                        other => other.into(),
                    }
                })
                .to_ascii_lowercase();
            ensure!(
                !stems.iter().any(|s: &Stem| s.id == a.id),
                "duplicate stem {}",
                a.id
            );
            stems.push(Stem {
                id: a.id,
                path: a.file,
                codec,
                enabled,
            });
        }
        if stems.iter().any(|s| s.enabled && s.id != "full") {
            for s in &mut stems {
                if s.id == "full" {
                    s.enabled = false
                }
            }
        }
        let mut budget = 32 * MIB;
        let mut chart = |path: &str| -> Result<Chart> {
            let mut bytes = source
                .read(path, budget.min(12 * MIB))
                .with_context(|| format!("reading {path}"))?;
            budget -= bytes.len() as u64;
            if path.ends_with(".jsonc") {
                comments(&mut bytes).with_context(|| format!("invalid {path}"))?;
            }
            serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))
                .with_context(|| format!("parsing {path}"))
        };
        let mut arrangements = vec![];
        let mut grid = None;
        for e in m.arrangements {
            if e.drum_tab.is_some()
                || e.r#type
                    .as_deref()
                    .is_some_and(|k| !matches!(k, "guitar" | "lead" | "rhythm" | "bass"))
            {
                continue;
            }
            if e.file.is_none() && e.notation.is_some() {
                continue;
            }
            let file = e.file.as_deref().context("missing arrangement file")?;
            let mut c = chart(file)?;
            let arr = arrangement(e, &mut c, legacy)?;
            grid.get_or_insert_with(|| c.timeline());
            arrangements.push(arr);
        }
        if let Some(path) = m.song_timeline {
            let c = chart(&path)?;
            ensure!(
                c.version.unwrap_or(1) == 1,
                "unsupported timeline version in {path}"
            );
            grid = Some(c.timeline())
        }
        let (beats, sections) = grid.unwrap_or_default();
        let metadata = Metadata {
            title: m.title,
            artist: m.artist,
            album: m.album,
            year: m.year,
            duration: Duration::try_from_secs_f64(m.duration)?,
        };
        Ok(Self {
            song: Song {
                metadata,
                stems,
                arrangements,
                beats,
                sections,
            },
            source,
            cover: m.cover,
            preview: m.preview,
            lyrics: m.lyrics.or_else(|| {
                m.lyric_tracks
                    .into_iter()
                    .find(|track| track.kind == "original")
                    .map(|track| track.file)
            }),
        })
    }
    /// Read the primary vocal track only when starting practice.
    pub fn lyrics(&mut self) -> Result<Vec<Syllable>> {
        let Some(path) = &self.lyrics else {
            return Ok(Vec::new());
        };
        let bytes = self
            .source
            .read(path, 2 * MIB)
            .with_context(|| format!("reading lyrics from {path}"))?;
        let entries: Vec<Lyric> =
            serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))
                .with_context(|| format!("parsing lyrics in {path}"))?;
        let mut syllables = entries
            .into_iter()
            .filter_map(|entry| entry.syllable().transpose())
            .collect::<Result<Vec<_>>>()
            .with_context(|| format!("invalid lyrics in {path}"))?;
        syllables.sort_by(|a, b| a.at.0.total_cmp(&b.at.0));
        Ok(syllables)
    }

    /// Optional media is only read on request, so missing artwork doesn't block practice.
    pub fn cover(&mut self) -> Result<Option<Vec<u8>>> {
        self.cover
            .as_deref()
            .map(|path| {
                self.source
                    .read(path, 8 * MIB)
                    .with_context(|| format!("reading cover {path}"))
            })
            .transpose()
    }

    pub fn preview(&mut self) -> Result<Option<Vec<u8>>> {
        self.preview
            .as_deref()
            .map(|path| {
                self.source
                    .read(path, 32 * MIB)
                    .with_context(|| format!("reading preview {path}"))
            })
            .transpose()
    }

    /// Override the default mix without ever layering the full recording.
    pub fn select_stems(&mut self, ids: &[String]) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        ensure!(
            ids.len() == 1 || !ids.iter().any(|id| id == "full"),
            "select full alone or a set of instrument stems"
        );
        for id in ids {
            ensure!(
                self.song.stems.iter().any(|s| &s.id == id),
                "unknown stem {id}, see --inspect"
            )
        }
        for stem in &mut self.song.stems {
            stem.enabled = ids.contains(&stem.id);
        }
        Ok(())
    }
    pub fn audio(&mut self, index: usize) -> Result<Vec<u8>> {
        let s = self.song.stems.get(index).context("unknown stem")?;
        ensure!(
            matches!(s.codec.as_str(), "pcm" | "vorbis"),
            "unsupported codec {} for {} (expected PCM WAV or Ogg Vorbis)",
            s.codec,
            s.path
        );
        self.source
            .read(&s.path, 192 * MIB)
            .with_context(|| format!("reading {}", s.path))
    }
}
fn arrangement(e: Entry, c: &mut Chart, legacy: bool) -> Result<Arrangement> {
    let name = e.name.unwrap_or_else(|| e.id.clone());
    let mut offsets = e.tuning.or(c.tuning.take());
    let bass = match e.r#type.as_deref() {
        Some(k) => k == "bass",
        None => {
            format!("{} {}", e.id, name).to_lowercase().contains("bass")
                || offsets.as_ref().is_some_and(|v| v.len() < 6)
        }
    };
    let mut offsets = offsets
        .take()
        .unwrap_or_else(|| vec![0; if bass { 4 } else { 6 }]);
    ensure!(
        (4..=8).contains(&offsets.len()),
        "invalid tuning for {name}"
    );
    // Some versioned exports also carry legacy padding on inferred bass parts.
    if bass
        && (legacy || e.r#type.is_none())
        && offsets.len() == 6
        && offsets[4..] == [0, 0]
        && c.notes
            .iter()
            .chain(c.chords.iter().flat_map(|g| &g.notes))
            .all(|n| n.s < 4)
    {
        offsets.truncate(4);
    }
    let n = offsets.len();
    let mut notes = c
        .notes
        .drain(..)
        .map(|h| h.note(None, n))
        .collect::<Result<Vec<_>>>()?;
    let mut chords = vec![];
    for g in c.chords.drain(..) {
        let notes = g
            .notes
            .into_iter()
            .map(|h| h.note(Some(g.t), n))
            .collect::<Result<_>>()?;
        chords.push(Chord {
            at: Position(g.t),
            template: g.id,
            name: g
                .id
                .and_then(|id| template_name(&c.templates, id))
                .map(str::to_owned),
            notes,
        });
    }
    let mut anchors: Vec<_> = c
        .anchors
        .drain(..)
        .filter_map(HandPosition::anchor)
        .collect();
    anchors.sort_by(|a, b| a.at.0.total_cmp(&b.at.0));
    let mut handshapes: Vec<_> = c
        .handshapes
        .drain(..)
        .filter_map(|span| span.named(&c.templates))
        .collect();
    notes.sort_by(|a, b| a.at.0.total_cmp(&b.at.0));
    chords.sort_by(|a, b| a.at.0.total_cmp(&b.at.0));
    handshapes.sort_by(|a, b| a.start.0.total_cmp(&b.start.0));
    Ok(Arrangement {
        id: e.id,
        name,
        instrument: if bass {
            Instrument::Bass
        } else {
            Instrument::Guitar
        },
        tuning: Tuning {
            offsets,
            capo: e.capo.or(c.capo).unwrap_or_default(),
            cents: e.cents.or(c.cents).unwrap_or_default(),
        },
        notes,
        chords,
        anchors,
        handshapes,
    })
}

// Leave quoted strings and strict JSON punctuation intact, including trailing commas.
fn comments(b: &mut [u8]) -> Result<()> {
    let mut i = 0;
    let mut quoted = false;
    while i < b.len() {
        match b[i] {
            b'"' => quoted = !quoted,
            b'\\' if quoted => i += 1,
            b'/' if !quoted => {
                let start = i;
                match b.get(i + 1) {
                    Some(b'/') => {
                        while i < b.len() && !matches!(b[i], b'\r' | b'\n') {
                            i += 1
                        }
                    }
                    Some(b'*') => {
                        i += 2;
                        i += b[i..]
                            .windows(2)
                            .position(|w| w == b"*/")
                            .context("unterminated block comment")?
                            + 2;
                    }
                    _ => bail!("invalid JSONC comment"),
                }
                b[start..i].fill(b' ');
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    Ok(())
}
