use crate::{
    browser::{Action, Browser},
    catalog::{self, Entry},
    preferences::Preferences,
};
use eframe::egui::{self, RichText, Ui};
use renderer::{ACTIVE, BG, SOFT};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
};

type Scan = (Vec<Entry>, Vec<String>);

#[derive(Default)]
enum Page {
    #[default]
    Songs,
    Settings,
    Arrangement {
        song: usize,
        part: usize,
    },
}

pub struct Library {
    prefs: Preferences,
    browser: Browser,
    page: Page,
    entries: Vec<Entry>,
    issues: Vec<String>,
    pending: Option<Receiver<Scan>>,
    scanned: bool,
    warning: Option<String>,
}

impl Library {
    pub fn new() -> Self {
        let (prefs, warning) = Preferences::load();
        Self::with_preferences(prefs, warning)
    }

    fn with_preferences(prefs: Preferences, warning: Option<String>) -> Self {
        Self {
            prefs,
            warning,
            browser: Browser::default(),
            page: Page::Songs,
            entries: vec![],
            issues: vec![],
            pending: None,
            scanned: false,
        }
    }

    pub fn back(&mut self) {
        self.page = Page::Songs;
    }

    pub fn remembered(&self, path: &Path) -> Option<String> {
        self.prefs.arrangement(path).map(String::from)
    }

    pub fn remember(&mut self, path: &Path, id: &str) {
        self.prefs.remember(path, id);
        self.save();
    }

    fn save(&mut self) {
        self.browser.invalidate();
        self.warning = self
            .prefs
            .save()
            .err()
            .map(|e| format!("Could not save settings. {e:#}"));
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        self.browser.invalidate();
        self.entries.clear();
        self.issues.clear();
        self.scanned = true;
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let root = self.prefs.root.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = if root == Preferences::default_root()
                && let Err(error) = std::fs::create_dir_all(&root)
            {
                (
                    vec![],
                    vec![format!("Creating {}: {error}", root.display())],
                )
            } else {
                catalog::scan(&root)
            };
            if tx.send(result).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    fn poll(&mut self) {
        let Some(rx) = &self.pending else { return };
        match rx.try_recv() {
            Ok(scan) => (self.entries, self.issues) = scan,
            Err(TryRecvError::Disconnected) => {
                self.issues.push("Library scan stopped unexpectedly".into())
            }
            Err(TryRecvError::Empty) => return,
        }
        self.pending = None;
    }

    fn settings(&mut self, ui: &mut Ui) {
        if ui.button("← Library").clicked() {
            self.back();
        }
        ui.add_space(16.);
        ui.heading("Settings");
        ui.add_space(12.);
        ui.strong("Songs folder");
        ui.label(self.prefs.root.display().to_string());
        ui.colored_label(
            SOFT,
            "Riffskate looks for Feedpak and Sloppak songs in this folder and its subfolders.",
        );
        ui.horizontal(|ui| {
            let mut folder = None;
            if ui.button("Choose folder…").clicked() {
                folder = rfd::FileDialog::new()
                    .set_title("Choose your songs folder")
                    .pick_folder();
            }
            if ui.button("Use default").clicked() {
                folder = Some(Preferences::default_root());
            }
            if let Some(path) = folder {
                self.prefs.root = path;
                self.save();
                self.browser = Browser::default();
                self.refresh(ui.ctx());
                self.back();
            }
        });
    }

    pub fn show(&mut self, ui: &mut Ui) -> Option<(PathBuf, Option<String>)> {
        if !self.scanned {
            self.refresh(ui.ctx());
        }
        self.poll();
        if let Some(message) = &self.warning {
            ui.colored_label(egui::Color32::LIGHT_RED, message);
        }
        match self.page {
            Page::Settings => {
                self.settings(ui);
                return None;
            }
            Page::Arrangement { song, ref mut part } => {
                if ui.button("← Library").clicked() {
                    self.back();
                    return None;
                }
                let entry = &self.entries[song];
                if picker(ui, entry, part) {
                    let result = (entry.path.clone(), Some(entry.parts[*part].id.clone()));
                    self.back();
                    return Some(result);
                }
                return None;
            }
            Page::Songs => {}
        }
        let mut open = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Library").strong().size(30.));
            if self.pending.is_some() {
                ui.spinner();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Settings").clicked() {
                    self.page = Page::Settings;
                }
                if ui
                    .add_enabled(self.pending.is_none(), egui::Button::new("Refresh"))
                    .clicked()
                {
                    self.refresh(ui.ctx());
                }
                if ui.button("Open song…").clicked() {
                    open = rfd::FileDialog::new()
                        .add_filter("Songs", &["feedpak", "sloppak"])
                        .pick_file();
                }
            });
        });
        ui.add(
            egui::Label::new(RichText::new(self.prefs.root.display().to_string()).color(SOFT))
                .truncate(),
        );
        if !self.issues.is_empty() {
            ui.collapsing(format!("Scan issues ({})", self.issues.len()), |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("issues")
                    .max_height(90.)
                    .show(ui, |ui| {
                        for issue in &self.issues {
                            ui.label(issue);
                        }
                    });
            });
        }
        ui.add_space(8.);
        if self.pending.is_some() {
            ui.colored_label(SOFT, "Looking for songs…");
        } else if self.entries.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.22);
                ui.heading("Add songs to your library");
                ui.colored_label(
                    SOFT,
                    "Choose a songs folder in Settings or drop a package here to play it.",
                );
                if primary(ui, "Open settings") {
                    self.page = Page::Settings;
                }
            });
        } else if let Some(action) = self.browser.show(ui, &self.entries, &self.prefs) {
            match action {
                Action::Favourite(i) => {
                    self.prefs.toggle(&self.entries[i].path);
                    self.save();
                }
                Action::Select(song) => {
                    let entry = &self.entries[song];
                    let part = preferred(entry, self.prefs.arrangement(&entry.path));
                    self.page = Page::Arrangement { song, part };
                }
            }
        }
        open.map(|path| (path, None))
    }
}

fn preferred(entry: &Entry, id: Option<&str>) -> usize {
    entry
        .parts
        .iter()
        .position(|p| Some(p.id.as_str()) == id)
        .unwrap_or_default()
}

fn primary(ui: &mut Ui, label: &str) -> bool {
    ui.add(egui::Button::new(RichText::new(label).color(BG).strong()).fill(ACTIVE))
        .clicked()
}

fn picker(ui: &mut Ui, entry: &Entry, part: &mut usize) -> bool {
    ui.add_space(14.);
    ui.add(egui::Label::new(RichText::new(&entry.title).size(27.).strong()).truncate());
    ui.add(egui::Label::new(RichText::new(&entry.artist).size(18.).color(SOFT)).truncate());
    ui.add_space(12.);
    ui.strong("Choose an arrangement");
    egui::ScrollArea::vertical()
        .max_height((ui.available_height() - 75.).max(60.))
        .show(ui, |ui| {
            for (i, a) in entry.parts.iter().enumerate() {
                ui.radio_value(
                    part,
                    i,
                    format!("{}   ·   {}   ·   {}", a.name, a.id, a.tuning),
                );
            }
        });
    ui.add_space(6.);
    primary(ui, "Start practice")
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Pos2, RawInput, Rect, vec2};

    #[test]
    fn library_click_restores_part_by_id_and_returns_selection() {
        let path = Path::new("../../docs/reference/examples/extended.feedpak");
        let (mut entries, errors) = catalog::scan(path);
        assert!(errors.is_empty());
        entries[0].parts.reverse();
        assert_eq!(preferred(&entries[0], Some("lead")), 1);
        assert_eq!(preferred(&entries[0], Some("removed")), 0);
        let mut prefs = Preferences::default();
        prefs.remember(path, "lead");
        let mut library = Library::with_preferences(prefs, None);
        library.scanned = true;
        library.entries = entries;
        let ctx = egui::Context::default();
        let mut frame = |click: Option<Pos2>| {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 500.))),
                ..Default::default()
            };
            if let Some(pos) = click {
                input.events.push(Event::PointerMoved(pos));
                for pressed in [true, false] {
                    input.events.push(Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
            }
            let mut selected = None;
            let mut output = ctx.run_ui(input, |ui| {
                selected = library.show(ui);
            });
            output.textures_delta.clear();
            let labels = output
                .shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.text().to_owned(),
                        t.visual_bounding_rect().center(),
                    )),
                    _ => None,
                })
                .collect::<std::collections::HashMap<_, _>>();
            (labels, selected)
        };
        let (list, _) = frame(None);
        frame(Some(list["Extended Demo"]));
        let (picker, _) = frame(None);
        let (_, selected) = frame(Some(picker["Start practice"]));
        assert_eq!(selected, Some((path.into(), Some("lead".into()))));
    }
}
