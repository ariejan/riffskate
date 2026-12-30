//! Searchable, virtualized song library.

use crate::{catalog::Entry, preferences::Preferences};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke, TextEdit, Ui, pos2, vec2};
use std::time::Duration;

const MINT: Color32 = Color32::from_rgb(128, 226, 190);
const IVORY: Color32 = Color32::from_rgb(237, 232, 214);
const MUTED: Color32 = Color32::from_rgb(155, 163, 160);
const ROW_HEIGHT: f32 = 84.0;

#[derive(Default)]
pub struct Browser {
    query: String,
    favourites_only: bool,
    sort: Sort,
    visible: Option<Vec<usize>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Favourite(usize),
    Select(usize),
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Sort {
    #[default]
    Artist,
    Title,
    Tuning,
}

impl Browser {
    pub fn invalidate(&mut self) {
        self.visible = None;
    }

    pub fn show(&mut self, ui: &mut Ui, entries: &[Entry], prefs: &Preferences) -> Option<Action> {
        let mut action = None;

        let old_filters = (self.sort, self.favourites_only);
        let mut edited = false;
        ui.horizontal(|ui| {
            edited = ui
                .add(
                    TextEdit::singleline(&mut self.query)
                        .hint_text("Search title, artist, album or tuning")
                        .desired_width((ui.available_width() - 345.0).max(190.0)),
                )
                .changed();
            ui.toggle_value(&mut self.favourites_only, "★ Favourites");
            ui.label("Sort by");
            egui::ComboBox::from_id_salt("library_sort")
                .selected_text(match self.sort {
                    Sort::Artist => "Artist",
                    Sort::Title => "Title",
                    Sort::Tuning => "Tuning",
                })
                .width(100.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.sort, Sort::Artist, "Artist");
                    ui.selectable_value(&mut self.sort, Sort::Title, "Title");
                    ui.selectable_value(&mut self.sort, Sort::Tuning, "Tuning");
                });
        });
        if edited || old_filters != (self.sort, self.favourites_only) || self.visible.is_none() {
            self.visible = Some(self.visible_entries(entries, prefs));
        }
        let visible = self.visible.as_deref().unwrap_or_default();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let count = visible.len();
            ui.label(
                egui::RichText::new(format!(
                    "{count} {}",
                    if count == 1 { "song" } else { "songs" }
                ))
                .color(MUTED)
                .size(12.0),
            );
            if !self.query.is_empty() || self.favourites_only {
                ui.label(egui::RichText::new("in this view").color(MUTED).size(12.0));
            }
        });
        ui.add_space(4.0);
        ui.separator();

        if visible.is_empty() {
            ui.add_space(26.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new("No songs match this view")
                        .color(IVORY)
                        .size(17.0),
                );
                ui.label(
                    egui::RichText::new("Try another search or turn off Favourites.").color(MUTED),
                );
            });
            return None;
        }

        egui::ScrollArea::vertical()
            .id_salt("library_rows")
            .auto_shrink([false, false])
            .max_height(ui.available_height())
            .show_rows(ui, ROW_HEIGHT, visible.len(), |ui, range| {
                for row in range {
                    let index = visible[row];
                    if let Some(next) = song_row(ui, index, &entries[index], prefs) {
                        action = Some(next);
                    }
                }
            });
        action
    }

    fn visible_entries(&self, entries: &[Entry], prefs: &Preferences) -> Vec<usize> {
        let words: Vec<String> = self
            .query
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let mut indices: Vec<_> = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                (!self.favourites_only || prefs.favourite(&entry.path))
                    && words.iter().all(|word| matches_query(entry, word))
            })
            .map(|(index, _)| index)
            .collect();
        indices.sort_by_cached_key(|&index| {
            let entry = &entries[index];
            let primary = match self.sort {
                Sort::Artist => &entry.artist,
                Sort::Title => &entry.title,
                Sort::Tuning => &preferred_part(entry, prefs).tuning,
            };
            (
                primary.to_lowercase(),
                entry.artist.to_lowercase(),
                entry.title.to_lowercase(),
                &entry.path,
            )
        });
        indices
    }
}

fn matches_query(entry: &Entry, word: &str) -> bool {
    entry.title.to_lowercase().contains(word)
        || entry.artist.to_lowercase().contains(word)
        || entry
            .album
            .as_ref()
            .is_some_and(|album| album.to_lowercase().contains(word))
        || entry
            .parts
            .iter()
            .any(|part| part.tuning.to_lowercase().contains(word))
}

fn preferred_part<'a>(entry: &'a Entry, prefs: &Preferences) -> &'a crate::catalog::Part {
    prefs
        .arrangement(&entry.path)
        .and_then(|id| entry.parts.iter().find(|part| part.id == id))
        .unwrap_or(&entry.parts[0])
}

fn song_row(ui: &mut Ui, index: usize, entry: &Entry, prefs: &Preferences) -> Option<Action> {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::hover());
    let star_rect = Rect::from_min_max(rect.min, pos2(rect.left() + 46.0, rect.bottom()));
    let body_rect = Rect::from_min_max(pos2(star_rect.right(), rect.top()), rect.max);
    let star = ui
        .interact(
            star_rect,
            ui.scope_id().with((&entry.path, "star")),
            Sense::click(),
        )
        .on_hover_text(if prefs.favourite(&entry.path) {
            "Remove from favourites"
        } else {
            "Add to favourites"
        });
    let body = ui
        .interact(
            body_rect,
            ui.scope_id().with((&entry.path, "body")),
            Sense::click(),
        )
        .on_hover_text(format!(
            "{} — {}\n{}",
            entry.title,
            entry.artist,
            entry.path.display()
        ));
    let hovered = star.hovered() || body.hovered();

    let bg = if hovered {
        Color32::from_rgb(39, 57, 55)
    } else if index.is_multiple_of(2) {
        Color32::from_rgb(31, 39, 40)
    } else {
        Color32::from_rgb(35, 43, 44)
    };
    ui.painter()
        .rect_filled(rect.shrink2(vec2(0.0, 2.0)), 8.0, bg);
    if hovered {
        ui.painter().line_segment(
            [
                pos2(rect.left() + 2.0, rect.top() + 12.0),
                pos2(rect.left() + 2.0, rect.bottom() - 12.0),
            ],
            Stroke::new(2.0, MINT),
        );
    }

    let favourite = prefs.favourite(&entry.path);
    ui.painter().text(
        pos2(rect.left() + 23.0, rect.center().y),
        Align2::CENTER_CENTER,
        if favourite { "★" } else { "☆" },
        FontId::proportional(25.0),
        if favourite { MINT } else { MUTED },
    );

    let right_width = if width >= 700.0 { 204.0 } else { 142.0 };
    let text_left = rect.left() + 56.0;
    let text_right = (rect.right() - right_width - 12.0).max(text_left + 40.0);
    let text_painter = ui.painter().with_clip_rect(Rect::from_min_max(
        pos2(text_left, rect.top()),
        pos2(text_right, rect.bottom()),
    ));
    text_painter.text(
        pos2(text_left, rect.top() + 11.0),
        Align2::LEFT_TOP,
        &entry.title,
        FontId::proportional(17.0),
        IVORY,
    );
    text_painter.text(
        pos2(text_left, rect.top() + 36.0),
        Align2::LEFT_TOP,
        &entry.artist,
        FontId::proportional(14.0),
        MINT,
    );
    let metadata = metadata(entry);
    text_painter.text(
        pos2(text_left, rect.top() + 59.0),
        Align2::LEFT_TOP,
        metadata,
        FontId::proportional(11.0),
        MUTED,
    );

    let right = rect.right() - 14.0;
    let preferred = preferred_part(entry, prefs);
    let right_painter = ui.painter().with_clip_rect(Rect::from_min_max(
        pos2(text_right + 10.0, rect.top()),
        pos2(right, rect.bottom()),
    ));
    right_painter.text(
        pos2(right, rect.top() + 13.0),
        Align2::RIGHT_TOP,
        "TUNING",
        FontId::proportional(10.0),
        MUTED,
    );
    right_painter.text(
        pos2(right, rect.top() + 31.0),
        Align2::RIGHT_TOP,
        &preferred.tuning,
        FontId::proportional(14.0),
        IVORY,
    );
    right_painter.text(
        pos2(right, rect.top() + 58.0),
        Align2::RIGHT_TOP,
        format!(
            "{} {}",
            entry.parts.len(),
            if entry.parts.len() == 1 {
                "part"
            } else {
                "parts"
            }
        ),
        FontId::proportional(11.0),
        MUTED,
    );

    if star.clicked() {
        Some(Action::Favourite(index))
    } else if body.clicked() {
        Some(Action::Select(index))
    } else {
        None
    }
}

fn metadata(entry: &Entry) -> String {
    let mut items = Vec::with_capacity(3);
    if let Some(album) = &entry.album {
        items.push(album.clone());
    }
    if let Some(year) = entry.year {
        items.push(year.to_string());
    }
    items.push(duration_label(entry.duration));
    items.join("  ·  ")
}

fn duration_label(duration: Duration) -> String {
    let seconds = duration.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Part;
    use std::path::PathBuf;

    fn entry(path: &str, artist: &str, title: &str, tunings: &[(&str, &str)]) -> Entry {
        Entry {
            path: PathBuf::from(path),
            title: title.into(),
            artist: artist.into(),
            album: Some("Practice Album".into()),
            year: Some(2024),
            duration: Duration::from_secs(125),
            parts: tunings
                .iter()
                .map(|(id, tuning)| Part {
                    id: (*id).into(),
                    name: (*id).into(),
                    tuning: (*tuning).into(),
                })
                .collect(),
        }
    }

    #[test]
    fn formats_durations_without_audio_hardware() {
        assert_eq!(duration_label(Duration::from_secs(9)), "0:09");
        assert_eq!(duration_label(Duration::from_secs(125)), "2:05");
    }

    #[test]
    fn filters_and_sorts_by_displayed_tuning() {
        let entries = [
            entry(
                "a",
                "B Artist",
                "First",
                &[("lead", "Z tuning"), ("bass", "A tuning")],
            ),
            entry("b", "A Artist", "Second", &[("lead", "M tuning")]),
        ];
        let mut prefs = Preferences::default();
        prefs.remember(&entries[0].path, "bass");
        let mut browser = Browser {
            sort: Sort::Tuning,
            ..Default::default()
        };
        assert_eq!(browser.visible_entries(&entries, &prefs), [0, 1]);
        browser.sort = Sort::Artist;
        assert_eq!(browser.visible_entries(&entries, &prefs), [1, 0]);
        browser.sort = Sort::Title;
        assert_eq!(browser.visible_entries(&entries, &prefs), [0, 1]);
        browser.query = "practice bass".into();
        assert!(browser.visible_entries(&entries, &prefs).is_empty());
        browser.query = "practice tuning".into();
        assert_eq!(browser.visible_entries(&entries, &prefs), [0, 1]);
        browser.query.clear();
        browser.favourites_only = true;
        prefs.toggle(&entries[1].path);
        assert_eq!(browser.visible_entries(&entries, &prefs), [1]);
    }

    #[test]
    fn paints_library_without_audio_hardware() {
        let entries = [entry("a", "Artist", "Title", &[("lead", "E A D G")])];
        let ctx = egui::Context::default();
        let mut browser = Browser::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.set_width(800.0);
            ui.set_height(500.0);
            assert_eq!(browser.show(ui, &entries, &Preferences::default()), None);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}
