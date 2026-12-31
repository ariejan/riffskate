use crate::{
    browser::{Action, Browser},
    catalog::{self, Entry},
    picker::Picker,
    preferences::{Preferences, Role, ViewMode},
    preview::Preview,
};
use eframe::egui::{self, RichText, Ui};
use renderer::{ACTIVE, BG, SOFT};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
};

type Scan = (Vec<Entry>, Vec<String>);

#[derive(Clone, Copy)]
enum TunerOrigin {
    Library,
    Settings,
}

#[derive(Default)]
enum Page {
    #[default]
    Songs,
    Settings,
    Tuner(Box<crate::tuner::Tuner>, TunerOrigin),
    Arrangement {
        song: usize,
        picker: Picker,
    },
}

pub struct Library {
    prefs: Preferences,
    browser: Browser,
    preview: Preview,
    preview_error: Option<String>,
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
            preview: Preview::default(),
            preview_error: None,
            page: Page::Songs,
            entries: vec![],
            issues: vec![],
            pending: None,
            scanned: false,
        }
    }

    fn stop_preview(&mut self) {
        self.preview.stop();
        self.preview_error = None;
    }

    pub fn input_settings(&self) -> crate::tuner::InputSettings {
        self.prefs.input.clone()
    }

    pub fn inverse_strings(&self) -> bool {
        self.prefs.inverse_strings
    }

    pub fn toggle_strings(&mut self) {
        self.prefs.inverse_strings = !self.prefs.inverse_strings;
        self.save();
    }

    pub fn view_mode(&self) -> ViewMode {
        self.prefs.view_mode
    }

    pub fn set_view_mode(&mut self, mode: ViewMode) {
        if self.prefs.view_mode != mode {
            self.prefs.view_mode = mode;
            self.save();
        }
    }

    fn open_tuner(&mut self, origin: TunerOrigin) {
        self.stop_preview();
        let mut tuner = crate::tuner::Tuner::default();
        tuner.refresh();
        self.page = Page::Tuner(Box::new(tuner), origin);
    }

    pub fn preferred_role(&self) -> Option<Role> {
        self.prefs.role
    }

    pub fn back(&mut self) {
        if matches!(self.page, Page::Tuner(_, TunerOrigin::Settings)) {
            self.page = Page::Settings;
        } else {
            self.show_songs();
        }
    }

    pub fn show_songs(&mut self) {
        self.stop_preview();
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
        self.stop_preview();
        self.browser.clear_covers();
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
        if back_button(ui).clicked() {
            self.back();
        }
        settings_heading(ui, "Settings");
        settings_row(ui, "Preferred arrangement", 32., |ui| {
            let before = self.prefs.role;
            ui.horizontal_wrapped(|ui| {
                for (value, label) in [
                    (None, "First available"),
                    (Some(Role::Lead), "Lead"),
                    (Some(Role::Rhythm), "Rhythm"),
                    (Some(Role::Bass), "Bass"),
                ] {
                    ui.selectable_value(&mut self.prefs.role, value, label);
                }
            });
            if before != self.prefs.role {
                self.save();
            }
            hint(
                ui,
                "Saved choices take priority. If this part is missing, use the first available part.",
            );
        });
        settings_row(ui, "Practice display", 20., |ui| {
            if ui
                .checkbox(&mut self.prefs.inverse_strings, "Inverse strings")
                .changed()
            {
                self.save();
            }
            hint(
                ui,
                "Place the lowest string at the top in Highway and Tab. Press I to toggle.",
            );
        });
        settings_row(ui, "Audio input", 32., |ui| {
            if ui.button("Tuner and audio input").clicked() {
                self.open_tuner(TunerOrigin::Settings);
            }
        });
        settings_row(ui, "Songs folder", 20., |ui| {
            ui.label(self.prefs.root.display().to_string());
            hint(
                ui,
                "Includes Feedpak and Sloppak songs in this folder and its subfolders.",
            );
            self.folder_controls(ui);
        });
    }

    fn folder_controls(&mut self, ui: &mut Ui) {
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

    pub fn choosing_arrangement(&self) -> bool {
        matches!(self.page, Page::Arrangement { .. })
    }

    pub fn show(&mut self, ui: &mut Ui) -> Option<(PathBuf, Option<String>)> {
        if !self.scanned {
            self.refresh(ui.ctx());
        }
        self.poll();
        if let Err(error) = self.preview.poll(ui.ctx()) {
            self.preview_error = Some(format!("Could not preview song. {error:#}"));
        }
        if let Some(message) = &self.preview_error {
            ui.colored_label(egui::Color32::LIGHT_RED, message);
        }
        if let Some(message) = &self.warning {
            ui.colored_label(egui::Color32::LIGHT_RED, message);
        }
        match self.page {
            Page::Tuner(ref mut tuner, origin) => {
                let destination = match origin {
                    TunerOrigin::Library => "Library",
                    TunerOrigin::Settings => "Settings",
                };
                if back_to(ui, destination).clicked() {
                    self.back();
                    return None;
                }
                let previous = self.prefs.input.clone();
                egui::ScrollArea::vertical().show(ui, |ui| tuner.show(ui, &mut self.prefs.input));
                if previous != self.prefs.input {
                    self.save();
                }
                return None;
            }
            Page::Settings => {
                egui::ScrollArea::vertical().show(ui, |ui| self.settings(ui));
                return None;
            }
            Page::Arrangement {
                song,
                ref mut picker,
            } => {
                let entry = &self.entries[song];
                let enter = picker.shortcuts(ui, entry.parts.len());
                if back_button(ui).clicked() {
                    self.back();
                    return None;
                }
                let before = self.prefs.input.enabled;
                let start = picker.show(ui, entry, &mut self.prefs.input.enabled) || enter;
                if start {
                    let result = (
                        entry.path.clone(),
                        Some(entry.parts[picker.part].id.clone()),
                    );
                    self.back();
                    return Some(result);
                }
                if before != self.prefs.input.enabled {
                    self.save();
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
            if self.preview.active().is_some() && ui.button("Stop preview").clicked() {
                self.stop_preview();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Settings").clicked() {
                    self.stop_preview();
                    self.page = Page::Settings;
                }
                if ui.button("Tuner").clicked() {
                    self.open_tuner(TunerOrigin::Library);
                }
                if ui
                    .add_enabled(self.pending.is_none(), egui::Button::new("Refresh"))
                    .clicked()
                {
                    self.refresh(ui.ctx());
                }
                if ui.button("Open song…").clicked() {
                    self.stop_preview();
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
        } else if let Some(action) =
            self.browser
                .show(ui, &self.entries, &self.prefs, self.preview.active())
        {
            match action {
                Action::Preview(i) => {
                    self.preview_error = None;
                    self.preview.toggle(&self.entries[i].path, ui.ctx());
                }
                Action::Favourite(i) => {
                    self.prefs.toggle(&self.entries[i].path);
                    self.save();
                }
                Action::Select(song) => {
                    self.stop_preview();
                    let part = self.prefs.preferred(&self.entries[song]);
                    let picker = Picker::new(ui.ctx(), &self.entries[song], part);
                    self.page = Page::Arrangement { song, picker };
                }
            }
        }
        open.map(|path| (path, None))
    }
}

pub(crate) fn settings_heading(ui: &mut Ui, title: &str) {
    ui.set_max_width(ui.available_width().min(840.));
    ui.add_space(8.);
    ui.heading(RichText::new(title).size(26.));
    ui.spacing_mut().item_spacing.y = 12.;
    ui.style_mut().override_font_id = Some(egui::FontId::proportional(15.));
}

pub(crate) fn settings_row(
    ui: &mut Ui,
    title: &str,
    control_height: f32,
    controls: impl FnOnce(&mut Ui),
) {
    ui.separator();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(192., control_height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(192.);
                ui.label(RichText::new(title).size(16.).color(ACTIVE));
            },
        );
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.;
            controls(ui);
        });
    });
}

pub(crate) fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(14.).color(SOFT));
}

pub fn back_button(ui: &mut Ui) -> egui::Response {
    back_to(ui, "Library")
}

fn back_to(ui: &mut Ui, destination: &str) -> egui::Response {
    let id = egui::IdSalt::new("back");
    let icon = egui::Atom::custom(id, egui::Vec2::splat(12.));
    let button = egui::Button::new((icon, destination)).atom_ui(ui);
    if let Some(rect) = button.rect(id) {
        let c = rect.center();
        let stroke = egui::Stroke::new(1.6, ui.visuals().text_color());
        ui.painter()
            .line_segment([c - egui::vec2(5., 0.), c + egui::vec2(5., 0.)], stroke);
        ui.painter().line(
            vec![
                c - egui::vec2(0., 5.),
                c - egui::vec2(5., 0.),
                c + egui::vec2(0., 5.),
            ],
            stroke,
        );
    }
    button.response
}

fn primary(ui: &mut Ui, label: &str) -> bool {
    ui.add(egui::Button::new(RichText::new(label).color(BG).strong()).fill(ACTIVE))
        .clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Pos2, RawInput, Rect, vec2};

    #[test]
    fn settings_descriptions_share_a_column_at_minimum_width() {
        let mut library = Library::with_preferences(Preferences::default(), None);
        let mut frame = egui::Context::default().run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(736., 500.))),
                ..Default::default()
            },
            |ui| library.settings(ui),
        );
        frame.textures_delta.clear();
        let hints: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t)
                    if t.galley.text().starts_with("Saved choices")
                        || t.galley.text().starts_with("Place the lowest")
                        || t.galley.text().starts_with("Includes Feedpak") =>
                {
                    Some(t.pos.x)
                }
                _ => None,
            })
            .collect();
        assert_eq!(hints.len(), 3);
        assert!(hints.iter().all(|x| *x == hints[0]));
    }

    #[test]
    fn tuner_back_button_returns_to_its_entry_page() {
        for (origin, label) in [
            (TunerOrigin::Settings, "Settings"),
            (TunerOrigin::Library, "Library"),
        ] {
            let ctx = egui::Context::default();
            let mut library = Library::with_preferences(Preferences::default(), None);
            library.scanned = true;
            library.page = Page::Tuner(Box::default(), origin);
            let mut render = |events| {
                let mut frame = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(736., 436.))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        library.show(ui);
                    },
                );
                frame.textures_delta.clear();
                frame.shapes
            };
            let shapes = render(vec![]);
            let position = |label: &str| {
                shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text() == label => {
                            Some(t.visual_bounding_rect())
                        }
                        _ => None,
                    })
                    .unwrap()
            };
            assert!((position("Input device").left() - position("Input delay").left()).abs() < 1.);
            let pos = position(label).center();
            let mut events = vec![Event::PointerMoved(pos)];
            for pressed in [true, false] {
                events.push(Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
            render(events);
            assert!(matches!(
                (origin, library.page),
                (TunerOrigin::Settings, Page::Settings) | (TunerOrigin::Library, Page::Songs)
            ));
        }
    }

    #[test]
    fn back_button_uses_plain_text_and_a_drawn_arrow() {
        let mut frame = egui::Context::default().run_ui(Default::default(), |ui| {
            back_button(ui);
        });
        frame.textures_delta.clear();
        assert!(
            frame
                .shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "Library"))
        );
        assert!(
            frame
                .shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Path(p) if p.points.len() == 3))
        );
    }

    #[test]
    fn arrows_select_a_part_and_enter_starts_it() {
        use egui::Key::{ArrowDown, ArrowUp, Enter};
        let path = Path::new("../../docs/reference/examples/extended.feedpak");
        let ctx = egui::Context::default();
        let mut library = Library::with_preferences(Preferences::default(), None);
        library.scanned = true;
        library.entries = catalog::scan(path).0;
        library.entries[0].cover = None;
        for (keys, expected) in [
            (vec![Enter], "lead"),
            (vec![ArrowUp, ArrowDown, ArrowDown, Enter], "bass"),
            (vec![ArrowDown, ArrowUp, Enter], "lead"),
        ] {
            let mut press = |key, release| {
                let event = |pressed| Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                };
                let mut events = vec![event(true)];
                if release {
                    events.push(event(false));
                }
                let mut selected = None;
                let mut frame = ctx.run_ui(
                    RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        selected = library.show(ui);
                    },
                );
                frame.textures_delta.clear();
                (library.choosing_arrangement(), selected)
            };
            assert_eq!(press(ArrowDown, true), (false, None));
            assert_eq!(press(Enter, false), (true, None));
            assert_eq!(press(Enter, true), (true, None));
            for key in keys {
                if key == Enter {
                    assert_eq!(
                        press(key, true),
                        (false, Some((path.into(), Some(expected.into()))))
                    );
                } else {
                    assert_eq!(press(key, true), (true, None));
                }
            }
            assert!(library.input_settings().enabled);
        }
    }

    #[test]
    fn library_click_restores_part_by_id_and_returns_selection() {
        let path = Path::new("../../docs/reference/examples/extended.feedpak");
        let (mut entries, errors) = catalog::scan(path);
        assert!(errors.is_empty());
        assert!(entries[0].cover.is_some());
        entries[0].parts.reverse();
        let mut prefs = Preferences::default();
        prefs.role = Some(Role::Lead);
        prefs.remember(path, "removed");
        assert_eq!(prefs.preferred(&entries[0]), 1);
        prefs.role = Some(Role::Bass);
        assert_eq!(prefs.preferred(&entries[0]), 0);
        prefs.remember(path, "lead");
        assert_eq!(prefs.preferred(&entries[0]), 1);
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
        assert!(picker.contains_key("Extended Demo"));
        assert!(picker.contains_key("Example Artist"));
        assert!(picker.contains_key("Spec Examples  ·  2026  ·  0:04"));
        frame(Some(picker["Bass"]));
        let (_, selected) = frame(Some(picker["Start practice"]));
        assert_eq!(selected, Some((path.into(), Some("bass".into()))));
        let (list, _) = frame(None);
        frame(Some(list["Extended Demo"]));
        let (picker, _) = frame(None);
        let (_, selected) = frame(Some(picker["Start practice"]));
        assert_eq!(selected, Some((path.into(), Some("lead".into()))));
    }
}
