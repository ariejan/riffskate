//! Searchable, virtualized song library.

use crate::preferences::Role;
use crate::{catalog::Entry, preferences::Preferences};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke, TextEdit, Ui, pos2, vec2};
#[cfg(test)]
use song::Instrument;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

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
    // Catalog index, independent of the current sort order.
    selected: Option<usize>,
    covers: HashMap<PathBuf, egui::TextureHandle>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Favourite(usize),
    Select(usize),
    Preview(usize),
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Sort {
    #[default]
    Artist,
    Title,
    Tuning,
}

impl Browser {
    pub fn clear_covers(&mut self) {
        self.covers.clear();
        self.selected = None;
    }

    pub fn invalidate(&mut self) {
        self.visible = None;
    }

    fn navigate(&mut self, ui: &Ui, search: egui::Id) -> (Option<usize>, Option<Action>) {
        use egui::{Key, Modifiers};
        if egui::Popup::is_any_open(ui.ctx()) {
            return (None, None);
        }
        let visible = self.visible.as_deref().unwrap_or_default();
        let mut reveal = None;
        let mut action = None;
        ui.input_mut(|input| {
            let up = input.count_and_consume_key(Modifiers::NONE, Key::ArrowUp);
            let down = input.count_and_consume_key(Modifiers::NONE, Key::ArrowDown);
            if up + down > 0 && !visible.is_empty() {
                let current = self
                    .selected
                    .and_then(|index| visible.iter().position(|&i| i == index));
                let row = if up > 0 {
                    current.unwrap_or(visible.len()).saturating_sub(up)
                } else {
                    (current.map_or(0, |row| row + 1) + down - 1).min(visible.len() - 1)
                };
                self.selected = Some(visible[row]);
                reveal = Some(row);
            }
            if let Some(index) = self.selected
                && input.consume_key(Modifiers::NONE, Key::Enter)
            {
                action = Some(Action::Select(index));
            }
        });
        if reveal.is_some() {
            ui.memory_mut(|m| {
                m.surrender_focus(search);
                m.move_focus(egui::FocusDirection::None);
            });
        }
        (reveal, action)
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        entries: &[Entry],
        prefs: &Preferences,
        active: Option<&Path>,
    ) -> Option<Action> {
        let search = ui.make_persistent_id("library_search");
        if !egui::Popup::is_any_open(ui.ctx())
            && !ui.memory(|m| m.has_focus(search))
            && ui.input_mut(|input| {
                if input.consume_key(egui::Modifiers::NONE, egui::Key::Slash) {
                    input
                        .events
                        .retain(|e| !matches!(e, egui::Event::Text(s) if s == "/"));
                    true
                } else {
                    false
                }
            })
        {
            ui.memory_mut(|m| m.request_focus(search));
        }

        let old_filters = (self.sort, self.favourites_only);
        let mut edited = false;
        ui.horizontal(|ui| {
            edited = ui
                .add(
                    TextEdit::singleline(&mut self.query)
                        .id(search)
                        .hint_text("Search title, artist, album or tuning  (/)")
                        .desired_width((ui.available_width() - 345.0).max(190.0)),
                )
                .changed();
            let (filter_rect, filter) = ui.allocate_exact_size(vec2(112.0, 25.0), Sense::click());
            let tint = if self.favourites_only { MINT } else { MUTED };
            ui.painter()
                .rect_filled(filter_rect, 5.0, Color32::from_rgb(39, 51, 51));
            paint_star(
                ui.painter(),
                pos2(filter_rect.left() + 14.0, filter_rect.center().y),
                8.0,
                self.favourites_only,
                tint,
            );
            ui.painter().text(
                pos2(filter_rect.left() + 29.0, filter_rect.center().y),
                Align2::LEFT_CENTER,
                "Favourites",
                FontId::proportional(12.0),
                if self.favourites_only { IVORY } else { MUTED },
            );
            if filter.clicked() {
                self.favourites_only = !self.favourites_only;
            }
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
            let visible = self.visible_entries(entries, prefs);
            if edited || self.selected.is_some_and(|i| !visible.contains(&i)) {
                self.selected = None;
            }
            self.visible = Some(visible);
        }
        let (reveal, mut action) = self.navigate(ui, search);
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

        let covers = &mut self.covers;
        egui::ScrollArea::vertical()
            .id_salt("library_rows")
            .auto_shrink([false, false])
            .max_height(ui.available_height())
            .show_rows(ui, ROW_HEIGHT, visible.len(), |ui, range| {
                // A virtualized row may not have a widget yet.
                if let Some(row) = reveal {
                    let step = ROW_HEIGHT + ui.spacing().item_spacing.y;
                    let top = ui.max_rect().top() + (row as f32 - range.start as f32) * step;
                    let target =
                        Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=top + ROW_HEIGHT);
                    ui.scroll_to_rect(target, None);
                }
                for row in range {
                    let index = visible[row];
                    if let Some(next) = song_row(
                        ui,
                        index,
                        &entries[index],
                        prefs,
                        active,
                        covers,
                        self.selected == Some(index),
                    ) {
                        action = Some(next);
                    }
                }
            });
        if let Some(Action::Select(index)) = action {
            self.selected = Some(index);
        }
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
                Sort::Tuning => &entry.parts[prefs.preferred(entry)].tuning,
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

fn song_row(
    ui: &mut Ui,
    index: usize,
    entry: &Entry,
    prefs: &Preferences,
    active: Option<&Path>,
    covers: &mut HashMap<PathBuf, egui::TextureHandle>,
    selected: bool,
) -> Option<Action> {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::hover());
    let star_rect = Rect::from_min_max(rect.min, pos2(rect.left() + 42.0, rect.bottom()));
    let preview_rect =
        Rect::from_center_size(pos2(rect.right() - 31.0, rect.center().y), vec2(38.0, 38.0));
    let body_rect = Rect::from_min_max(
        pos2(star_rect.right(), rect.top()),
        pos2(preview_rect.left() - 7.0, rect.bottom()),
    );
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
    let body = ui.interact(
        body_rect,
        ui.scope_id().with((&entry.path, "body")),
        Sense::click(),
    );
    if body
        .hover_pos()
        .is_some_and(|p| p.x < rect.right() - 205. || p.y < rect.top() + 52.)
    {
        body.clone().on_hover_text(format!(
            "{} — {}\n{}",
            entry.title,
            entry.artist,
            entry.path.display()
        ));
    }
    let playing = active == Some(entry.path.as_path());
    let preview = ui
        .interact(
            preview_rect,
            ui.scope_id().with((&entry.path, "preview")),
            Sense::click(),
        )
        .on_hover_text(if playing {
            "Stop preview"
        } else {
            "Play preview"
        });
    let hovered = star.hovered() || body.hovered() || preview.hovered();

    let bg = if selected {
        Color32::from_rgb(22, 65, 68)
    } else if hovered {
        Color32::from_rgb(39, 57, 55)
    } else if index.is_multiple_of(2) {
        Color32::from_rgb(31, 39, 40)
    } else {
        Color32::from_rgb(35, 43, 44)
    };
    ui.painter()
        .rect_filled(rect.shrink2(vec2(0.0, 2.0)), 8.0, bg);
    if selected {
        ui.painter().rect_stroke(
            rect.shrink2(vec2(0., 2.)),
            8.,
            Stroke::new(1.5, MINT),
            egui::StrokeKind::Inside,
        );
    } else if hovered {
        ui.painter().line_segment(
            [
                pos2(rect.left() + 2.0, rect.top() + 12.0),
                pos2(rect.left() + 2.0, rect.bottom() - 12.0),
            ],
            Stroke::new(2.0, MINT),
        );
    }

    let favourite = prefs.favourite(&entry.path);
    paint_star(
        ui.painter(),
        pos2(rect.left() + 21.0, rect.center().y),
        10.0,
        favourite,
        if favourite { MINT } else { MUTED },
    );

    let cover_rect =
        Rect::from_min_size(pos2(rect.left() + 47.0, rect.top() + 8.0), vec2(68.0, 68.0));
    paint_cover(ui, entry, cover_rect, covers);
    let text_left = cover_rect.right() + 13.0;
    let right_panel_left = (rect.right() - 288.0).max(text_left + 48.0);
    let text_right = right_panel_left - 10.0;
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

    let right = preview_rect.left() - 11.0;
    let chosen = prefs.preferred(entry);
    let preferred = &entry.parts[chosen];
    let right_painter = ui.painter().with_clip_rect(Rect::from_min_max(
        pos2(right_panel_left, rect.top()),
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
    paint_part_badges(ui, entry, chosen, right, rect.top() + 65.0);
    ui.painter().rect_filled(
        preview_rect,
        8.0,
        if playing {
            MINT
        } else {
            Color32::from_rgb(54, 75, 70)
        },
    );
    let icon_color = if playing {
        Color32::from_rgb(22, 42, 38)
    } else {
        IVORY
    };
    if playing {
        ui.painter().rect_filled(
            Rect::from_center_size(preview_rect.center(), vec2(11.0, 11.0)),
            1.0,
            icon_color,
        );
    } else {
        let c = preview_rect.center();
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                pos2(c.x - 4.0, c.y - 7.0),
                pos2(c.x + 7.0, c.y),
                pos2(c.x - 4.0, c.y + 7.0),
            ],
            icon_color,
            Stroke::NONE,
        ));
    }

    if star.clicked() {
        Some(Action::Favourite(index))
    } else if preview.clicked() {
        Some(Action::Preview(index))
    } else if body.clicked() {
        Some(Action::Select(index))
    } else {
        None
    }
}

fn paint_star(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    filled: bool,
    color: Color32,
) {
    let points: Vec<_> = (0..10)
        .map(|point| {
            let angle = -std::f32::consts::FRAC_PI_2 + point as f32 * std::f32::consts::PI / 5.0;
            let distance = if point % 2 == 0 {
                radius
            } else {
                radius * 0.43
            };
            pos2(
                center.x + distance * angle.cos(),
                center.y + distance * angle.sin(),
            )
        })
        .collect();
    if filled {
        // A star is concave. Fill a triangle fan around its centre.
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(center, color);
        for &point in &points {
            mesh.colored_vertex(point, color);
        }
        for i in 0..10 {
            mesh.add_triangle(0, i + 1, (i + 1) % 10 + 1);
        }
        painter.add(mesh);
    }
    painter.add(egui::Shape::closed_line(points, Stroke::new(1.7, color)));
}

fn paint_cover(
    ui: &mut Ui,
    entry: &Entry,
    rect: Rect,
    covers: &mut HashMap<PathBuf, egui::TextureHandle>,
) {
    if let Some(image) = &entry.cover {
        let texture = covers.entry(entry.path.clone()).or_insert_with(|| {
            ui.ctx().load_texture(
                format!("cover:{}", entry.path.display()),
                image.clone(),
                egui::TextureOptions::LINEAR,
            )
        });
        ui.painter().image(
            texture.id(),
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, 5.0, Color32::from_rgb(44, 75, 69));
    let inner = rect.shrink(8.0);
    painter.circle_stroke(
        pos2(inner.center().x, inner.center().y - 2.0),
        16.0,
        Stroke::new(1.5, Color32::from_rgb(89, 143, 126)),
    );
    painter.circle_filled(pos2(inner.center().x, inner.center().y - 2.0), 4.0, MINT);
    for (n, height) in [7.0, 14.0, 19.0, 11.0, 6.0].into_iter().enumerate() {
        let x = inner.left() + 8.0 + n as f32 * 9.0;
        painter.line_segment(
            [
                pos2(x, rect.bottom() - 13.0 - height / 2.0),
                pos2(x, rect.bottom() - 13.0 + height / 2.0),
            ],
            Stroke::new(2.0, MINT),
        );
    }
}

fn badge(part: &crate::catalog::Part) -> (&'static str, Color32) {
    match Role::classify(part.instrument, &part.id, &part.name) {
        Role::Bass => ("B", Color32::from_rgb(139, 179, 230)),
        Role::Rhythm => ("R", Color32::from_rgb(230, 194, 128)),
        Role::Lead
            if [&part.id, &part.name]
                .iter()
                .any(|s| s.to_ascii_lowercase().contains("alt")) =>
        {
            ("L+", Color32::from_rgb(236, 161, 146))
        }
        Role::Lead => ("L", MINT),
        Role::Guitar => ("G", MUTED),
    }
}

fn paint_part_badges(ui: &mut Ui, entry: &Entry, chosen: usize, right: f32, y: f32) {
    let count = entry.parts.len().min(5);
    for (i, part) in entry.parts.iter().take(count).enumerate() {
        let c = pos2(right - 12. - (count - 1 - i) as f32 * 27., y);
        let hit = Rect::from_center_size(c, vec2(25., 23.));
        let response = ui.interact(
            hit,
            ui.scope_id().with((&entry.path, "part", i)),
            Sense::hover(),
        );
        if i == 4 && entry.parts.len() > count {
            ui.painter().text(
                c,
                Align2::CENTER_CENTER,
                format!("+{}", entry.parts.len() - i),
                FontId::proportional(11.),
                IVORY,
            );
            response.on_hover_ui(|ui| {
                for p in &entry.parts[i..] {
                    ui.label(format!("{} · {}", p.name, p.tuning));
                }
            });
            break;
        }
        response.on_hover_text(format!("{} · {}", part.name, part.tuning));
        let (label, color) = badge(part);
        // A guitar pick with a rounded shoulder and pointed tip.
        let outline = [
            (-11., -4.),
            (-10., -8.),
            (-6., -10.),
            (6., -10.),
            (10., -8.),
            (11., -4.),
            (9., 2.),
            (4., 9.),
            (0., 11.),
            (-4., 9.),
            (-9., 2.),
        ];
        let points = outline.map(|(x, y)| c + vec2(x, y)).to_vec();
        let fill = if i == chosen {
            color
        } else {
            color.gamma_multiply(0.1)
        };
        ui.painter().add(egui::Shape::convex_polygon(
            points,
            fill,
            Stroke::new(1., color),
        ));
        ui.painter().text(
            c - vec2(0., 1.5),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.),
            if i == chosen { renderer::BG } else { color },
        );
    }
}

pub(crate) fn metadata(entry: &Entry) -> String {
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
            cover: None,
            parts: tunings
                .iter()
                .map(|(id, tuning)| Part {
                    id: (*id).into(),
                    name: (*id).into(),
                    tuning: (*tuning).into(),
                    instrument: if *id == "bass" {
                        Instrument::Bass
                    } else {
                        Instrument::Guitar
                    },
                })
                .collect(),
        }
    }

    #[test]
    fn distinguishes_alternate_lead_and_bass() {
        let song = entry(
            "a",
            "Artist",
            "Title",
            &[
                ("lead", "E"),
                ("lead_alt", "D"),
                ("rhythm", "C"),
                ("bass", "B"),
            ],
        );
        assert_eq!(
            song.parts.iter().map(|p| badge(p).0).collect::<Vec<_>>(),
            ["L", "L+", "R", "B"]
        );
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
    fn library_shortcuts_follow_sorted_and_filtered_rows() {
        use egui::{Event, Key, RawInput};
        let entries: Vec<_> = (0..20)
            .rev()
            .map(|n| {
                let name = format!("Song {n:02}");
                entry(&name, "Artist", &name, &[("lead", "Standard")])
            })
            .collect();
        let ctx = egui::Context::default();
        let mut browser = Browser::default();
        let mut time = 0.;
        let mut frame = |key: Option<Key>, text: &str| {
            time += 0.5;
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 400.))),
                time: Some(time),
                ..Default::default()
            };
            if let Some(key) = key {
                for pressed in [true, false] {
                    input.events.push(Event::Key {
                        key,
                        pressed,
                        physical_key: None,
                        modifiers: Default::default(),
                        repeat: false,
                    });
                }
            }
            if !text.is_empty() {
                input.events.push(Event::Text(text.into()));
            }
            let mut action = None;
            let mut output = ctx.run_ui(input, |ui| {
                action = browser.show(ui, &entries, &Preferences::default(), None);
            });
            output.textures_delta.clear();
            let last_visible = output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text()=="Song 19" && s.clip_rect.contains_rect(t.visual_bounding_rect())));
            (browser.selected, action, last_visible)
        };
        assert_eq!(frame(Some(Key::Enter), "").1, None);
        assert_eq!(frame(Some(Key::ArrowUp), "").0, Some(0));
        frame(None, "");
        assert!(frame(None, "").2);
        assert_eq!(frame(Some(Key::ArrowDown), "").0, Some(0));
        assert_eq!(frame(Some(Key::ArrowUp), "").0, Some(1));
        assert_eq!(frame(Some(Key::Enter), "").1, Some(Action::Select(1)));
        frame(Some(Key::Slash), "/");
        assert_eq!(frame(None, "Song 0").0, None);
        assert_eq!(frame(Some(Key::ArrowDown), "").0, Some(19));
        assert_eq!(frame(Some(Key::ArrowDown), "").0, Some(18));
        assert_eq!(frame(Some(Key::Enter), "").1, Some(Action::Select(18)));
        frame(Some(Key::Slash), "/");
        frame(None, "zzz");
        assert_eq!(frame(Some(Key::ArrowDown), "").0, None);
        assert_eq!(frame(Some(Key::Enter), "").1, None);
        assert_eq!(browser.query, "Song 0zzz");
    }

    #[test]
    fn paints_library_without_audio_hardware() {
        let entries = [entry("a", "Artist", "Title", &[("lead", "E A D G")])];
        let ctx = egui::Context::default();
        let mut browser = Browser::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.set_width(800.0);
            ui.set_height(500.0);
            assert_eq!(
                browser.show(ui, &entries, &Preferences::default(), None),
                None
            );
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}
