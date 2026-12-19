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
