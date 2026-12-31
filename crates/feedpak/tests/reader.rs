use feedpak::Package;
use song::*;
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
};
use zip::{ZipWriter, write::SimpleFileOptions};

#[test]
fn examples() {
    let root = Path::new("../../docs/reference/examples");
    let minimal = Package::open(&root.join("minimal.feedpak")).unwrap().song;
    let a = &minimal.arrangements[0];
    assert_eq!(a.count(), 4);
    assert_eq!(a.notes[2].techniques, [Technique::Hammer]);
    assert_eq!(a.notes[0].sustain.as_millis(), 250);
    let extended = Package::open(&root.join("extended.feedpak")).unwrap().song;
    assert_eq!(extended.stems.iter().filter(|s| s.enabled).count(), 3);
    assert!(!extended.stems[0].enabled);
    assert_eq!(extended.arrangements.len(), 2);
    let chord = &extended.arrangements[0].chords[0];
    assert_eq!(chord.notes.len(), 3);
    assert_eq!(chord.notes[0].at, chord.at);
    assert_eq!(chord.name.as_deref(), Some("Em"));
    assert_eq!(
        extended.arrangements[0].anchors,
        [Anchor {
            at: Position(0.),
            fret: 1,
            width: 4
        }]
    );
    let shape = &extended.arrangements[0].handshapes[0];
    assert_eq!(shape.name, "Em");
    assert_eq!((shape.start, shape.end), (Position(2.5), Position(3.5)));
    assert!(!extended.beats.is_empty());
    assert_eq!(extended.arrangements[1].instrument, Instrument::Bass);
}
fn archive(name: &str, manifest: &str, extra: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("riff-{}-{name}.sloppak", std::process::id()));
    let mut w = ZipWriter::new(File::create(&path).unwrap());
    for (p, s) in [
        ("manifest.yaml", manifest),
        (
            "c.jsonc",
            r#"{/*c*/"capo":5,"notes":[{"s":3,"t":1,"f":0}],// x
 "description":"//"}"#,
        ),
        (extra, ""),
    ] {
        w.start_file(p, SimpleFileOptions::default()).unwrap();
        w.write_all(s.as_bytes()).unwrap();
    }
    w.finish().unwrap();
    path
}
const BASE: &str = "title: Test
artist: Test
duration: 2
arrangements: [{id: bass, file: c.jsonc, tuning: [-2,0,0,0,0,0], capo: 2}]
stems: [{id: full, file: s.wav, default: 'YeS'}]
";
#[test]
fn legacy() {
    let p = archive("ok", BASE, "s.wav");
    let song = Package::open(&p).unwrap().song;
    let a = &song.arrangements[0];
    assert_eq!(a.tuning.labels(a.instrument), ["D", "A", "D", "G"]);
    assert_eq!(a.tuning.capo, 2);
    assert!(song.stems[0].enabled);
    assert_eq!(a.notes[0].string, StringIndex(3));
    fs::remove_file(p).unwrap();
}

#[test]
fn versioned_bass_tuning_padding() {
    let manifest = format!(
        "{}feedpak_version: 1.13.0",
        BASE.replace("-2,0,0,0,0,0", "0,0,0,0,0,0")
    );
    for (name, manifest, expected) in [
        ("inferred-bass", manifest.clone(), &["E", "A", "D", "G"][..]),
        (
            "explicit-bass",
            manifest.replace("id: bass,", "id: bass, type: bass,"),
            &["B", "E", "A", "D", "G", "C"][..],
        ),
    ] {
        let archive = archive(name, &manifest, "s.wav");
        let p = archive.with_extension("feedpak");
        fs::rename(archive, &p).unwrap();
        let song = Package::open(&p).unwrap().song;
        let a = &song.arrangements[0];
        assert_eq!(a.tuning.labels(a.instrument), expected);
        assert_eq!(a.notes[0].string, StringIndex(3));
        fs::remove_file(p).unwrap();
    }
}

#[test]
fn invalid() {
    for (name, m, extra, err) in [
        ("escape", BASE.to_string(), "../s.wav", "unsafe"),
        (
            "version",
            format!("{BASE}feedpak_version: 2.0.0"),
            "s.wav",
            "unsupported",
        ),
        ("missing", BASE.into(), "other", "s.wav"),
    ] {
        let p = archive(name, &m, extra);
        assert!(format!("{:#}", Package::open(&p).err().unwrap()).contains(err));
        fs::write(&p, b"bad").unwrap();
        assert!(Package::open(&p).is_err());
        fs::remove_file(p).unwrap();
    }
}

#[test]
fn rejects_bomb_and_escaping_pointers() {
    let big = archive("compressed", &" ".repeat(300_000), "s.wav");
    assert!(format!("{:#}", Package::open(&big).err().unwrap()).contains("limit"));
    fs::remove_file(big).unwrap();
    for path in [
        "../c.jsonc",
        "/c.jsonc",
        "C:/c.jsonc",
        "a//c.jsonc",
        "a\\c.jsonc",
    ] {
        let bad = archive("pointer", &BASE.replace("c.jsonc", path), "s.wav");
        assert!(format!("{:#}", Package::open(&bad).err().unwrap()).contains("unsafe"));
        fs::remove_file(bad).unwrap();
    }
}
#[test]
fn codec_hint_overrides_extension() {
    let p = archive(
        "codec",
        &BASE.replace("file: s.wav", "file: s.wav, codec: opus"),
        "s.wav",
    );
    let mut pkg = Package::open(&p).unwrap();
    assert!(pkg.audio(0).unwrap_err().to_string().contains("opus"));
    drop(pkg);
    fs::remove_file(p).unwrap();
}
#[test]
fn mixdown_exclusion() {
    let mut p = Package::open(Path::new("../../docs/reference/examples/extended.feedpak")).unwrap();
    assert!(p.select_stems(&["full".into(), "drums".into()]).is_err());
    p.select_stems(&["full".into()]).unwrap();
    assert!(p.song.stems[0].enabled);
    assert_eq!(p.song.stems.iter().filter(|s| s.enabled).count(), 1);
}

#[test]
fn optional_media_uses_checked_archive_paths() {
    let path = archive(
        "media",
        &format!("{BASE}cover: ../outside.png\npreview: s.wav\n"),
        "s.wav",
    );
    let mut pkg = Package::open(&path).unwrap();
    assert!(format!("{:#}", pkg.cover().unwrap_err()).contains("unsafe package path"));
    assert_eq!(pkg.preview().unwrap(), Some(vec![]));
    drop(pkg);
    fs::remove_file(path).unwrap();
}

#[test]
fn feedforge_guitar_types_preserve_multiple_rhythm_parts() {
    let manifest = "feedpak_version: 1.19.0
title: Test
artist: Test
duration: 2
arrangements:
  - {id: lead, type: lead, file: c.jsonc}
  - {id: rhythm, type: rhythm, file: c.jsonc}
  - {id: rhythm-2, type: rhythm, file: c.jsonc}
  - {id: bass, type: bass, file: c.jsonc}
  - {id: drums, type: drums, drum_tab: drums.json}
stems: [{id: full, file: s.wav, default: true}]
";
    let path = archive("feedforge", manifest, "s.wav");
    let song = Package::open(&path).unwrap().song;
    fs::remove_file(path).unwrap();
    let parts: Vec<_> = song
        .arrangements
        .iter()
        .map(|a| (a.id.as_str(), a.instrument))
        .collect();
    assert_eq!(
        parts,
        [
            ("lead", Instrument::Guitar),
            ("rhythm", Instrument::Guitar),
            ("rhythm-2", Instrument::Guitar),
            ("bass", Instrument::Bass),
        ]
    );
}

#[test]
fn optional_lyrics() {
    let root = Path::new("../../docs/reference/examples");
    let mut minimal = Package::open(&root.join("minimal.feedpak")).unwrap();
    assert!(minimal.lyrics().unwrap().is_empty());
    let mut extended = Package::open(&root.join("extended.feedpak")).unwrap();
    let track = extended.lyrics().unwrap();
    assert_eq!(track.len(), 6);
    assert!(track[1].joins_next);
    assert_eq!(track[2].text, "world");
    assert!(track[2].ends_line);
    assert_eq!(track[2].at, Position(1.1));
    assert_eq!(track[2].duration.as_millis(), 300);

    let manifest = format!("{BASE}lyric_tracks: [{{kind: original, file: missing.json}}]");
    let path = archive("lyrics", &manifest, "s.wav");
    let mut pkg = Package::open(&path).unwrap();
    assert!(
        pkg.lyrics()
            .unwrap_err()
            .to_string()
            .contains("missing.json")
    );
    fs::remove_file(path).unwrap();
}
