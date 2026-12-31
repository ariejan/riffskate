mod awake;
mod browser;
mod catalog;
mod covers;
mod detection;
mod library;
mod picker;
mod preferences;
mod preview;
mod scoring;
mod tuner;
use anyhow::{Context, Result};
mod desktop;
use clap::Parser;
use feedpak::Package;
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about = "Offline guitar and bass practice")]
struct Args {
    song: Option<PathBuf>,
    /// Select a stem by id instead of package defaults. Repeat to mix parts.
    #[arg(long, requires = "song", conflicts_with = "inspect")]
    stem: Vec<String>,
    /// Print available audio outputs and exit
    #[arg(long, conflicts_with = "song")]
    list_outputs: bool,
    #[arg(long, group = "part")]
    bass: bool,
    #[arg(long, group = "part")]
    lead: bool,
    #[arg(long, group = "part")]
    rhythm: bool,
    #[arg(long)]
    fullscreen: bool,
    /// Advance the chart by this many milliseconds (negative delays it)
    #[arg(long, default_value_t = 0, allow_hyphen_values = true)]
    offset_ms: i32,
    #[arg(long, requires = "song")]
    inspect: bool,
}
fn main() -> Result<()> {
    let args = Args::parse();
    if args.list_outputs {
        let names = audio::output_devices()?;
        if names.is_empty() {
            println!("No output devices reported")
        }
        for name in names {
            println!("{name}")
        }
        return Ok(());
    }
    if !args.inspect {
        return desktop::run(args);
    }
    let package = Package::open(args.song.as_deref().context("supply a package path")?)?;
    let song = &package.song;
    let m = &song.metadata;
    println!(
        "{} — {}  {:.3} s",
        m.title,
        m.artist,
        m.duration.as_secs_f64()
    );
    if let Some(album) = &m.album {
        println!("Album: {album}")
    }
    if let Some(year) = m.year {
        println!("Year: {year}")
    }
    for a in &song.arrangements {
        println!(
            "{} ({}, {:?})  {}  {:?}  capo {}  {} cents  {} notes ({} chords)",
            a.name,
            a.id,
            a.instrument,
            a.tuning.labels(a.instrument).join(" "),
            a.tuning.offsets,
            a.tuning.capo,
            a.tuning.cents,
            a.count(),
            a.chords.len()
        );
    }
    for s in &song.stems {
        println!(
            "Stem {}  {}  {}  enabled={}",
            s.id, s.path, s.codec, s.enabled
        )
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn paints_frets_without_a_device() {
    use eframe::egui;
    let ctx = egui::Context::default();
    let song = Package::open(std::path::Path::new(
        "../../docs/reference/examples/extended.feedpak",
    ))
    .unwrap()
    .song;
    let render = |t| {
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let view = renderer::View {
                now: song::Position(t),
                speed: 200.,
                inverted: false,
            };
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 600.));
            view.paint(ui.painter(), rect, &song, &song.arrangements[0]);
        });
        out.textures_delta.clear();
        out.shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) if t.galley.text() == "0" => Some(t.pos.x),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let first = render(0.);
    assert!(!first.is_empty());
    let second = render(0.5);
    assert!((first[0] - second[0] - 100.).abs() < 1.);
    assert_eq!(render(0.), first);
}

#[cfg(test)]
#[test]
fn paints_chord_names_when_seeking_into_a_handshape() {
    use eframe::egui;
    let ctx = egui::Context::default();
    let mut song = Package::open(std::path::Path::new(
        "../../docs/reference/examples/extended.feedpak",
    ))
    .unwrap()
    .song;
    let render = |song: &song::Song, seconds| {
        let mut frame = ctx.run_ui(Default::default(), |ui| {
            renderer::View {
                now: song::Position(seconds),
                speed: 200.,
                inverted: false,
            }
            .paint(
                ui.painter(),
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 600.)),
                song,
                &song.arrangements[0],
            );
        });
        frame.textures_delta.clear();
        frame
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Em" => Some(t.pos.x),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(render(&song, 2.5), [204.]);
    assert_eq!(render(&song, 3.3), [72.]);
    assert!(render(&song, 5.).is_empty());
    song.arrangements[0].handshapes.clear();
    assert_eq!(render(&song, 2.5), [204.]);
}

#[test]
fn synthetic_audio_scores_an_imported_note_and_chord() {
    // Independently generated test signals exercise the full detector and chart mapping.
    let package = Package::open(std::path::Path::new(
        "../../docs/reference/examples/extended.feedpak",
    ))
    .unwrap();
    let mut score = scoring::Score::new(&package.song.arrangements[0]);
    let rate = 44_100;
    let mut play = |at, frequencies: &[f32]| {
        let signal: Vec<_> = (0..rate / 10)
            .map(|i| {
                let t = std::f32::consts::TAU * i as f32 / rate as f32;
                frequencies
                    .iter()
                    .map(|hz| (hz * t).sin() * 0.16 + (2. * hz * t).sin() * 0.04)
                    .sum()
            })
            .collect();
        score.update(
            song::Position(at),
            &signal,
            rate,
            detection::pitch(&signal, rate),
        );
    };
    play(0.52, &[82.407]);
    play(2.55, &[123.47, 164.81, 196.0]);
    score.finish();
    assert_eq!((score.hits(), score.judged(), score.streak()), (2, 7, 1));
    assert_eq!(format!("{:.1}", score.percent()), "28.6");
}

#[cfg(test)]
mod highway_tests {
    use super::*;
    use eframe::egui::{self, Pos2, Rect, vec2};

    #[derive(Default)]
    struct Frame {
        labels: Vec<(String, Pos2)>,
        blocks: Vec<Pos2>,
        bars: Vec<Pos2>,
    }

    #[test]
    fn lyrics_stay_above_both_practice_views() {
        let mut package = feedpak::Package::open(std::path::Path::new(
            "../../docs/reference/examples/extended.feedpak",
        ))
        .unwrap();
        let lyrics = renderer::Lyrics::new(package.lyrics().unwrap());
        let song = &package.song;
        let area = Rect::from_min_size(egui::pos2(0., 185.), vec2(800., 217.));
        let view = renderer::View {
            now: song::Position(2.6),
            speed: 210.,
            inverted: false,
        };
        for paint in [
            renderer::View::paint_3d_with_lyrics,
            renderer::View::paint_with_lyrics,
        ] {
            let mut frame = egui::Context::default().run_ui(Default::default(), |ui| {
                paint(
                    &view,
                    ui.painter(),
                    area,
                    song,
                    &song.arrangements[0],
                    &lyrics,
                );
            });
            frame.textures_delta.clear();
            let cue = frame
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.text() == "from feed pak" => Some(t),
                    _ => None,
                })
                .unwrap();
            let bounds = Rect::from_min_size(cue.pos, cue.galley.size());
            assert!((bounds.center().x - area.center().x).abs() < 1.);
            assert!(bounds.top() >= area.top() && bounds.bottom() <= area.top() + 40.);
        }
    }

    fn frame(song: &song::Song, part: usize, seconds: f64, inverted: bool, speed: f32) -> Frame {
        let ctx = egui::Context::default();
        let mut frame = ctx.run_ui(Default::default(), |ui| {
            let view = renderer::View {
                now: song::Position(seconds),
                speed,
                inverted,
            };
            view.paint_3d(
                ui.painter(),
                Rect::from_min_size(Pos2::ZERO, vec2(1000., 500.)),
                song,
                &song.arrangements[part],
            );
        });
        frame.textures_delta.clear();
        let mut result = Frame::default();
        for clipped in frame.shapes {
            match clipped.shape {
                egui::Shape::Text(t) => result
                    .labels
                    .push((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5)),
                // Each glass block has one outlined rim, including during slides.
                egui::Shape::Rect(rect) if rect.stroke.width > 0. => {
                    result.blocks.push(rect.rect.center());
                }
                egui::Shape::Path(path) => {
                    let bounds = Rect::from_points(&path.points);
                    match path.points.as_slice() {
                        [a, b, _, d, _, _] if a.y == d.y && a.y > b.y && a.x < d.x => {
                            result.bars.push(bounds.center())
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        result
    }

    fn fixture() -> song::Song {
        Package::open(std::path::Path::new(
            "../../docs/reference/examples/extended.feedpak",
        ))
        .unwrap()
        .song
    }

    #[test]
    fn bass_approaches_the_correct_string_and_rewinds() {
        let mut song = fixture();
        let bass = song
            .arrangements
            .iter()
            .position(|a| a.instrument == song::Instrument::Bass)
            .unwrap();
        song.arrangements[bass].notes.truncate(1);
        let head = |t, inverted, speed| {
            frame(&song, bass, t, inverted, speed)
                .blocks
                .first()
                .copied()
        };
        let early = head(0., false, 210.).unwrap();
        let hit = head(0.5, false, 210.).unwrap();
        assert!(early.y < hit.y && early.x > hit.x);
        assert!(hit.y > 440.);
        let inverted = head(0.5, true, 210.).unwrap();
        assert!((hit.y - inverted.y - 3. * 38.).abs() < 1.);
        assert!(head(0., false, 420.).unwrap().y < early.y);
        assert_eq!(head(0.8, false, 210.), Some(hit));
        assert_eq!(head(1.1, false, 210.), None);
        assert_eq!(head(0., false, 210.), Some(early));
    }

    #[test]
    fn slides_interpolate_on_seek_and_chords_keep_their_shape() {
        let mut song = fixture();
        let note = &mut song.arrangements[0].notes[0];
        note.fret = 7;
        note.techniques = vec![song::Technique::Slide(15)];
        // The active slide is the nearest block, drawn last.
        let slide = |t| *frame(&song, 0, t, false, 210.).blocks.last().unwrap();
        let start = slide(0.5);
        let middle = slide(0.625);
        // The slide midpoint should sit on fret 11, regardless of camera zoom.
        let midpoint = frame(&song, 0, 0.625, false, 210.)
            .labels
            .into_iter()
            .find(|(label, p)| label == "11" && p.y > 468.)
            .unwrap()
            .1;
        assert!((middle.x - midpoint.x).abs() < 1.);
        assert_eq!(start.y, middle.y);
        let chord = frame(&song, 0, 2.5, false, 210.);
        let fret_two = chord
            .labels
            .iter()
            .find(|(label, p)| label == "2" && p.y > 468.)
            .unwrap()
            .1
            .x;
        assert_eq!(chord.blocks.len(), 2);
        assert!(
            chord
                .blocks
                .iter()
                .all(|p| (p.x - fret_two).abs() < 1. && p.y > 300.)
        );
        assert_eq!(chord.bars.len(), 1);
        // The bar spans frets 1–4, centred on the wire between 2 and 3.
        let fret_three = chord
            .labels
            .iter()
            .find(|(label, p)| label == "3" && p.y > 468.)
            .unwrap()
            .1
            .x;
        assert!(
            (chord.bars[0].x - (fret_two + fret_three) / 2.).abs() < 1. && chord.bars[0].y > 300.
        );
        assert!(
            frame(&song, 0, 3.2, false, 210.)
                .labels
                .iter()
                .any(|(label, _)| label == "Em")
        );
        assert!(
            !frame(&song, 0, 3.5, false, 210.)
                .labels
                .iter()
                .any(|(label, _)| label == "Em")
        );
    }

    #[test]
    fn highway_frames_each_passage_and_returns_to_it_on_seek() {
        let mut song = fixture();
        let a = &mut song.arrangements[0];
        a.notes.clear();
        // Keep the fixture's open chord at 2.5 seconds, then jump up the neck.
        a.anchors.push(song::Anchor {
            at: song::Position(8.),
            fret: 17,
            width: 5,
        });
        for fret in [17, 21] {
            a.notes.push(song::Note {
                at: song::Position(10.),
                string: song::StringIndex(0),
                fret,
                sustain: std::time::Duration::from_secs(2),
                techniques: vec![],
            });
        }
        let labels = |at, speed| {
            frame(&song, 0, at, false, speed)
                .labels
                .into_iter()
                .filter_map(|(label, p)| (p.y > 468.).then(|| label.parse::<u8>().unwrap()))
                .collect::<Vec<_>>()
        };
        let low = labels(2., 210.);
        assert_eq!(low, (1..=7).collect::<Vec<_>>());
        let high = labels(11., 210.);
        assert!(high.contains(&17) && high.contains(&21) && high.len() <= 8);
        assert_eq!(labels(2., 210.), low);
        // Long lookahead has to accommodate both positions at once.
        let wide = labels(2., 60.);
        assert!(wide.contains(&2) && wide.contains(&21));
    }
}
