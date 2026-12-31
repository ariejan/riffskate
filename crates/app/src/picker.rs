//! Arrangement selection, with artwork scoped to the currently open song.
use crate::{
    browser,
    catalog::{Entry, Part},
    covers,
};
use eframe::egui::{self, Color32, Rect, RichText, Stroke, TextureHandle, Ui, vec2};
use renderer::{ACTIVE, BG, SOFT, TEXT};
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub struct Picker {
    pub part: usize,
    reveal_selection: bool,
    cover: Option<TextureHandle>,
    pending: Option<Receiver<TextureHandle>>,
}

impl Picker {
    pub fn new(ctx: &egui::Context, entry: &Entry, part: usize) -> Self {
        let mut picker = Self {
            part,
            reveal_selection: true,
            cover: None,
            pending: None,
        };
        if let Some(thumb) = &entry.cover {
            picker.cover =
                Some(ctx.load_texture("song thumbnail", thumb.clone(), Default::default()));
            // Keep the larger image out of the library cache. Leaving this page
            // drops the receiver, so a late result cannot replace another cover.
            let (tx, rx) = mpsc::channel();
            picker.pending = Some(rx);
            let ctx = ctx.clone();
            let path = entry.path.clone();
            std::thread::spawn(move || {
                if let Some(image) = covers::artwork(&path) {
                    let texture = ctx.load_texture("song cover", image, Default::default());
                    if tx.send(texture).is_ok() {
                        ctx.request_repaint();
                    }
                }
            });
        }
        picker
    }

    /// Handle shortcuts before Enter can activate a previously focused widget.
    pub fn shortcuts(&mut self, ui: &Ui, count: usize) -> bool {
        use egui::Key;
        let mut start = false;
        let mut moved = false;
        ui.input_mut(|input| {
            input.events.retain(|event| {
                let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                if modifiers.any() {
                    return true;
                }
                match key {
                    Key::ArrowUp => self.part = self.part.saturating_sub(1),
                    Key::ArrowDown => self.part = (self.part + 1).min(count - 1),
                    Key::Enter => {
                        // Holding Enter in the library should only open this screen.
                        start |= !repeat;
                        return false;
                    }
                    _ => return true,
                }
                moved = true;
                false
            });
        });
        if moved {
            ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
            self.reveal_selection = true;
        }
        start
    }

    pub fn show(&mut self, ui: &mut Ui, entry: &Entry, scoring: &mut bool) -> bool {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(cover) => {
                    self.cover = Some(cover);
                    self.pending = None;
                }
                Err(TryRecvError::Disconnected) => self.pending = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        let area = ui.available_rect_before_wrap();
        let width = area.width().min(1000.);
        let gap = width * 0.055;
        let side = (width * 0.36).min(area.height() * 0.86);
        let height = (240. + entry.parts.len() as f32 * 60.)
            .max(side)
            .min(area.height());
        let bounds = Rect::from_center_size(area.center(), vec2(width, height));
        let art =
            Rect::from_center_size(bounds.left_center() + vec2(side / 2., 0.), vec2(side, side));
        paint_cover(ui, art, self.cover.as_ref());
        let mut details = bounds;
        details.min.x = art.right() + gap;
        ui.scope_builder(egui::UiBuilder::new().max_rect(details), |ui| {
            ui.spacing_mut().item_spacing.y = 6.;
            let title_size = (width * 0.043).min(42.);
            let mut title = egui::text::LayoutJob::simple(
                entry.title.clone(),
                egui::FontId::proportional(title_size),
                TEXT,
                ui.available_width(),
            );
            title.wrap.max_rows = 2;
            ui.add(egui::Label::new(title).wrap());
            line(ui, &entry.artist, 22., ACTIVE);
            line(ui, &browser::metadata(entry), 16., SOFT);
            ui.add_space(16.);
            ui.label(RichText::new("Choose an arrangement").size(17.).color(TEXT));
            egui::ScrollArea::vertical()
                .id_salt(&entry.path)
                .max_height((ui.available_height() - 68.).max(56.))
                .show(ui, |ui| {
                    for (i, part) in entry.parts.iter().enumerate() {
                        let response = arrangement(ui, part, self.part == i);
                        if self.reveal_selection && self.part == i {
                            response.scroll_to_me(Some(egui::Align::Center));
                        }
                        if response.clicked() {
                            self.part = i;
                        }
                    }
                });
            self.reveal_selection = false;
            ui.add_space(12.);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 20.;
                let start = ui.add(
                    egui::Button::new(RichText::new("Start practice").size(17.).color(BG).strong())
                        .min_size(vec2(166., 44.))
                        .fill(ACTIVE),
                );
                ui.checkbox(scoring, RichText::new("Score during practice").size(15.))
                    .on_hover_text(
                        "Use audio input for note and chord scoring. Choose a device in Tuner.",
                    );
                start.clicked()
            })
            .inner
        })
        .inner
    }
}

fn line(ui: &mut Ui, text: &str, size: f32, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).size(size).color(color)).truncate());
}

fn arrangement(ui: &mut Ui, part: &Part, selected: bool) -> egui::Response {
    let details = format!("{:?}  ·  {}", part.instrument, part.tuning);
    let marker = egui::IdSalt::new("choice");
    let icon = egui::Atom::custom(marker, vec2(24., 16.));
    let button = egui::Button::new((icon, RichText::new(&part.name).size(17.).color(TEXT)))
        .right_text(
            RichText::new(&details)
                .size(14.)
                .color(if selected { ACTIVE } else { SOFT }),
        )
        .min_size(vec2(ui.available_width(), 52.))
        .truncate()
        .selected(selected)
        .fill(if selected {
            Color32::from_rgb(22, 65, 68)
        } else {
            Color32::from_rgb(21, 40, 59)
        })
        .stroke(Stroke::new(
            1.,
            if selected {
                ACTIVE
            } else {
                Color32::from_rgb(48, 72, 92)
            },
        ))
        .atom_ui(ui);
    if let Some(rect) = button.rect(marker) {
        let color = if selected || button.response.hovered() {
            ACTIVE
        } else {
            SOFT
        };
        ui.painter()
            .circle_stroke(rect.center(), 7., Stroke::new(1.5, color));
        if selected {
            ui.painter().circle_filled(rect.center(), 4., ACTIVE);
        }
    }
    if button.response.hovered() || button.response.has_focus() {
        ui.painter().rect_stroke(
            button.response.rect,
            5.,
            Stroke::new(1.5, TEXT),
            egui::StrokeKind::Inside,
        );
    }
    button
        .response
        .on_hover_text(format!("{}  ·  {}\n{details}", part.name, part.id))
}

fn paint_cover(ui: &Ui, rect: Rect, cover: Option<&TextureHandle>) {
    let p = ui.painter();
    p.rect_filled(
        rect.translate(vec2(0., 8.)),
        6.,
        Color32::from_black_alpha(65),
    );
    p.rect_filled(rect, 5., Color32::from_rgb(24, 62, 75));
    if let Some(texture) = cover {
        egui::Image::new(texture)
            .corner_radius(5)
            .paint_at(ui, rect);
    } else {
        let center = rect.center();
        let radius = rect.width() * 0.43;
        p.circle_filled(center, radius, Color32::from_rgb(7, 18, 31));
        for n in 0..15 {
            p.circle_stroke(
                center,
                radius * (0.39 + n as f32 * 0.04),
                Stroke::new(1., Color32::from_white_alpha(26)),
            );
        }
        p.circle_filled(center, radius * 0.32, ACTIVE);
        p.circle_filled(center, radius * 0.06, BG);
    }
    p.rect_stroke(
        rect,
        5.,
        Stroke::new(1., Color32::from_white_alpha(40)),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn long_song_without_art_keeps_actions_in_view() {
        let (mut entries, _) =
            crate::catalog::scan(Path::new("../../docs/reference/examples/extended.feedpak"));
        let entry = &mut entries[0];
        entry.cover = None;
        entry.title = "An unusually long song title ".repeat(10);
        entry.parts = entry.parts.iter().cycle().take(12).cloned().collect();
        let ctx = egui::Context::default();
        let mut picker = Picker::new(&ctx, entry, 0);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(736., 395.))),
                ..Default::default()
            },
            |ui| {
                picker.show(ui, entry, &mut false);
            },
        );
        output.textures_delta.clear();
        let mut actions = 0;
        for shape in &output.shapes {
            if let egui::Shape::Text(t) = &shape.shape
                && matches!(t.galley.text(), "Start practice" | "Score during practice")
            {
                assert!(shape.clip_rect.contains_rect(t.visual_bounding_rect()));
                actions += 1;
            }
        }
        assert_eq!(actions, 2);
        assert!(
            output
                .shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Circle(c) if c.radius > 80.))
        );
    }
}
