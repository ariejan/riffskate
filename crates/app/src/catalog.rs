//! Recursive, hardware-free discovery of package summaries.
use feedpak::Package;
use song::{Instrument, Tuning};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Debug, Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub year: Option<u32>,
    pub duration: Duration,
    pub cover: Option<eframe::egui::ColorImage>,
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone)]
pub struct Part {
    pub id: String,
    pub name: String,
    pub instrument: Instrument,
    pub tuning: String,
}

/// Find Feedpak and Sloppak packages below `root`, reporting bad packages and
/// unreadable directories without hiding the packages that could be loaded.
pub fn scan(root: &Path) -> (Vec<Entry>, Vec<String>) {
    let mut entries = Vec::new();
    let mut errors = Vec::new();
    visit(root, &mut entries, &mut errors);
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    (entries, errors)
}

fn is_package(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ext.eq_ignore_ascii_case("feedpak") || ext.eq_ignore_ascii_case("sloppak")
        })
}

fn visit(path: &Path, entries: &mut Vec<Entry>, errors: &mut Vec<String>) {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) => {
            errors.push(format!("{}: {error}", path.display()));
            return;
        }
    };
    // Do not follow links: a library can contain cycles or point outside root.
    if metadata.file_type().is_symlink() {
        return;
    }
    if metadata.is_file() {
        if is_package(path) {
            load(path, entries, errors);
        }
        return;
    }
    if !metadata.is_dir() {
        return;
    }
    if is_package(path) || path.join("manifest.yaml").is_file() {
        load(path, entries, errors);
        return;
    }
    let children = match fs::read_dir(path) {
        Ok(children) => children,
        Err(error) => {
            errors.push(format!("reading {}: {error}", path.display()));
            return;
        }
    };
    let mut paths = Vec::new();
    for child in children {
        match child {
            Ok(child) => paths.push(child.path()),
            Err(error) => errors.push(format!("reading {}: {error}", path.display())),
        }
    }
    paths.sort();
    for child in paths {
        visit(&child, entries, errors);
    }
}

fn load(path: &Path, entries: &mut Vec<Entry>, errors: &mut Vec<String>) {
    match Package::open(path) {
        Ok(mut package) => {
            let cover = crate::covers::thumbnail(&mut package);
            let song = package.song;
            if song.arrangements.is_empty() {
                errors.push(format!(
                    "opening {}: package has no playable guitar or bass parts",
                    path.display()
                ));
                return;
            }
            entries.push(Entry {
                cover,
                path: path.to_path_buf(),
                title: song.metadata.title,
                artist: song.metadata.artist,
                album: song.metadata.album,
                year: song.metadata.year,
                duration: song.metadata.duration,
                parts: song
                    .arrangements
                    .into_iter()
                    .map(|arrangement| Part {
                        id: arrangement.id,
                        instrument: arrangement.instrument,
                        name: arrangement.name,
                        tuning: tuning(&arrangement.tuning, arrangement.instrument),
                    })
                    .collect(),
            });
        }
        Err(error) => errors.push(format!("opening {}: {error:#}", path.display())),
    }
}

fn tuning(value: &Tuning, instrument: Instrument) -> String {
    let mut text = value.labels(instrument).join(" ");
    if value.capo != 0 {
        text.push_str(&format!(" · capo {}", value.capo));
    }
    if value.cents != 0.0 {
        text.push_str(&format!(" · {:+} cents", value.cents));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn package(path: &Path, title: &str, tuning: &str) {
        fs::create_dir(path).unwrap();
        fs::write(path.join("manifest.yaml"), format!("title: {title}\nartist: Test\nalbum: Demo\nyear: 2020\nduration: 12.5\narrangements: [{{id: lead, name: Lead, file: lead.json, tuning: {tuning}, capo: 2, centOffset: -12.5}}]\nstems: [{{id: full, file: full.wav, default: true}}]\n")).unwrap();
        fs::write(path.join("lead.json"), "{}").unwrap();
        fs::write(path.join("full.wav"), "").unwrap();
    }

    #[test]
    fn recursive_scan_collects_summaries_and_errors() {
        let temp = tempdir().unwrap();
        let nested = temp.path().join("nested");
        fs::create_dir(&nested).unwrap();
        package(&nested.join("good.feedpak"), "Good", "[0, 0, 0, 0, 0, 0]");
        fs::write(temp.path().join("bad.sloppak"), "not a zip").unwrap();
        fs::write(temp.path().join("ignored.txt"), "noise").unwrap();
        let (found, errors) = scan(temp.path());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].path, nested.join("good.feedpak"));
        assert_eq!(found[0].title, "Good");
        assert_eq!(found[0].artist, "Test");
        assert_eq!(found[0].album.as_deref(), Some("Demo"));
        assert_eq!(found[0].year, Some(2020));
        assert_eq!(found[0].duration, Duration::from_millis(12_500));
        assert_eq!(
            found[0].parts[0].tuning,
            "E A D G B E · capo 2 · -12.5 cents"
        );
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("bad.sloppak"));
    }

    #[test]
    fn root_package_and_missing_root() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("song.sloppak");
        package(&path, "Single", "[0, 0, 0, 0]");
        let (found, errors) = scan(&path);
        assert!(errors.is_empty());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].parts[0].tuning, "E A D G · capo 2 · -12.5 cents");
        let (_, errors) = scan(&temp.path().join("missing"));
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("missing"));
    }

    #[test]
    fn package_without_playable_parts_is_reported() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("no-parts.feedpak");
        fs::create_dir(&path).unwrap();
        fs::write(
            path.join("manifest.yaml"),
            "title: Empty\nartist: Test\nduration: 1\narrangements: []\nstems: [{id: full, file: full.wav, default: true}]\n",
        )
        .unwrap();
        fs::write(path.join("full.wav"), "").unwrap();
        let (found, errors) = scan(temp.path());
        assert!(found.is_empty());
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("no playable guitar or bass parts"));
    }
}
