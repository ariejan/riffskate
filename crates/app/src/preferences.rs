use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Lead,
    Rhythm,
    Bass,
    Guitar,
}

/// Fret display selected for practice. Older settings files use the default.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewMode {
    Tab2d,
    #[default]
    Highway3d,
}

impl ViewMode {
    pub fn toggled(self) -> Self {
        match self {
            Self::Tab2d => Self::Highway3d,
            Self::Highway3d => Self::Tab2d,
        }
    }
}

impl Role {
    pub fn classify(instrument: song::Instrument, id: &str, name: &str) -> Self {
        if instrument == song::Instrument::Bass {
            return Self::Bass;
        }
        let label = format!("{id} {name}").to_ascii_lowercase();
        if label.contains("lead") {
            Self::Lead
        } else if label.contains("rhythm") || label.contains("rythm") {
            Self::Rhythm
        } else {
            Self::Guitar
        }
    }
}

/// Apply the same selection rules to catalog summaries and directly opened packages.
pub fn select_part<'a>(
    parts: impl Iterator<Item = (&'a str, &'a str, song::Instrument)>,
    saved: Option<&str>,
    preferred: Option<Role>,
) -> usize {
    let mut fallback = None;
    for (index, (id, name, instrument)) in parts.enumerate() {
        if Some(id) == saved {
            return index;
        }
        if fallback.is_none()
            && preferred.is_some_and(|role| Role::classify(instrument, id, name) == role)
        {
            fallback = Some(index);
        }
    }
    fallback.unwrap_or_default()
}

/// Settings stored outside song packages and restored on the next launch.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub root: PathBuf,
    pub role: Option<Role>,
    pub input: crate::tuner::InputSettings,
    pub view_mode: ViewMode,
    pub inverse_strings: bool,
    favourites: BTreeSet<PathBuf>,
    arrangements: BTreeMap<PathBuf, String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            root: Self::default_root(),
            role: None,
            input: Default::default(),
            view_mode: ViewMode::default(),
            inverse_strings: true,
            favourites: BTreeSet::new(),
            arrangements: BTreeMap::new(),
        }
    }
}

impl Preferences {
    /// Load settings, returning a warning when a damaged or unreadable file was ignored.
    pub fn load() -> (Self, Option<String>) {
        let Some(path) = settings_path() else {
            return (
                Self::default(),
                Some("Unable to locate the user configuration directory".to_owned()),
            );
        };
        match load_from(&path) {
            Ok(settings) => (settings, None),
            Err(error) => (Self::default(), Some(format!("{error:#}"))),
        }
    }

    /// Save settings with a temporary file in the same directory.
    pub fn save(&self) -> Result<()> {
        let path =
            settings_path().ok_or_else(|| anyhow!("locating user configuration directory"))?;
        self.save_to(&path)
    }

    pub fn favourite(&self, path: &Path) -> bool {
        self.favourites.contains(path)
    }

    pub fn toggle(&mut self, path: &Path) {
        if !self.favourites.remove(path) {
            self.favourites.insert(path.to_path_buf());
        }
    }

    pub fn preferred(&self, entry: &crate::catalog::Entry) -> usize {
        select_part(
            entry
                .parts
                .iter()
                .map(|p| (p.id.as_str(), p.name.as_str(), p.instrument)),
            self.arrangement(&entry.path),
            self.role,
        )
    }

    pub fn arrangement(&self, path: &Path) -> Option<&str> {
        self.arrangements.get(path).map(String::as_str)
    }

    pub fn remember(&mut self, path: &Path, id: &str) {
        self.arrangements.insert(path.to_path_buf(), id.to_owned());
    }

    pub fn default_root() -> PathBuf {
        dirs::document_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Riffskate Songs")
    }

    fn save_to(&self, path: &Path) -> Result<()> {
        let parent = path
            .parent()
            .context("preferences path has no parent directory")?;
        fs::create_dir_all(parent)
            .with_context(|| format!("creating settings directory {}", parent.display()))?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)
            .with_context(|| format!("creating temporary settings file in {}", parent.display()))?;
        serde_json::to_writer_pretty(temporary.as_file_mut(), self)
            .with_context(|| format!("serializing preferences for {}", path.display()))?;
        temporary
            .persist(path)
            .with_context(|| format!("saving preferences to {}", path.display()))?;
        Ok(())
    }
}

fn settings_path() -> Option<PathBuf> {
    dirs::config_dir().map(|directory| directory.join("riffskate").join("preferences.json"))
}

fn load_from(path: &Path) -> Result<Preferences> {
    let data = match fs::read(path) {
        Ok(data) => data,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Preferences::default());
        }
        Err(error) => {
            return Err(error)
                .with_context(|| format!("reading preferences from {}", path.display()));
        }
    };
    serde_json::from_slice(&data)
        .with_context(|| format!("parsing preferences from {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_selection_respects_saved_ids_and_missing_parts() {
        use song::Instrument::{Bass, Guitar};
        let parts = [
            ("g1", "Lead", Guitar),
            ("r", "Rhythm", Guitar),
            ("b", "Low", Bass),
        ];
        assert_eq!(select_part(parts.into_iter(), None, Some(Role::Bass)), 2);
        assert_eq!(
            select_part(parts.into_iter(), Some("r"), Some(Role::Bass)),
            1
        );
        assert_eq!(
            select_part(parts.into_iter(), Some("gone"), Some(Role::Rhythm)),
            1
        );
        assert_eq!(
            select_part(parts.into_iter().take(2), None, Some(Role::Bass)),
            0
        );
    }

    #[test]
    fn missing_file_uses_defaults() {
        let directory = tempfile::tempdir().unwrap();
        let preferences = load_from(&directory.path().join("missing.json")).unwrap();
        assert_eq!(preferences.root, Preferences::default_root());
        assert_eq!(preferences.view_mode, ViewMode::Highway3d);
        assert!(preferences.inverse_strings);
        assert!(preferences.input.enabled);
    }

    #[test]
    fn round_trip_and_toggle() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings/preferences.json");
        let song = directory.path().join("example.riff");
        let mut preferences = Preferences {
            root: directory.path().join("songs"),
            role: Some(Role::Bass),
            ..Preferences::default()
        };
        preferences.inverse_strings = false;
        preferences.input.enabled = false;
        preferences.view_mode = ViewMode::Tab2d;
        preferences.toggle(&song);
        preferences.remember(&song, "lead-1");
        preferences.save_to(&path).unwrap();
        let mut loaded = load_from(&path).unwrap();
        assert_eq!(loaded.root, preferences.root);
        assert_eq!(loaded.role, Some(Role::Bass));
        assert!(!loaded.input.enabled);
        assert!(!loaded.inverse_strings);
        assert_eq!(loaded.view_mode, ViewMode::Tab2d);
        assert!(loaded.favourite(&song));
        assert_eq!(loaded.arrangement(&song), Some("lead-1"));
        loaded.toggle(&song);
        assert!(!loaded.favourite(&song));
    }

    #[test]
    fn older_settings_default_to_3d_and_keep_other_choices() {
        let preferences: Preferences = serde_json::from_str(
            r#"{"root":"/songs","role":"Bass","favourites":[],"arrangements":{}}"#,
        )
        .unwrap();
        assert_eq!(preferences.view_mode, ViewMode::Highway3d);
        assert!(preferences.inverse_strings);
        assert!(preferences.input.enabled);
        assert_eq!(preferences.role, Some(Role::Bass));
        assert_eq!(preferences.root, PathBuf::from("/songs"));
        assert_eq!(ViewMode::Highway3d.toggled(), ViewMode::Tab2d);
        assert_eq!(ViewMode::Tab2d.toggled(), ViewMode::Highway3d);
    }

    #[test]
    fn malformed_file_has_contextual_error() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("preferences.json");
        fs::write(&path, "{").unwrap();
        assert!(
            load_from(&path)
                .unwrap_err()
                .to_string()
                .contains("parsing preferences")
        );
    }
}
