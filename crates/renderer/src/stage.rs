//! A fret is a column, string height is elevation, and time is distance from the neck.
mod camera;
mod focus;
mod gem;
mod glass;
pub use glass::backdrop;

use egui::{
    Align2, Color32 as Color, FontId, Painter, Pos2, Rect, Shape, Stroke, Tooltip, pos2, vec2,
};
use song::{Arrangement, Note, Position, Song, Technique};

use crate::{ACTIVE, COLORS, SOFT, TEXT, View, highway};

const PERSPECTIVE: f32 = 1.45;

struct Stage<'a> {
    view: &'a View,
    neck: Rect,
    window: camera::Window,
    positions: std::borrow::Cow<'a, [song::Anchor]>,
    strings: usize,
    horizon: f32,
}

impl View {
    pub fn lookahead_seconds(&self) -> f32 {
        840. / self.speed
    }
    pub fn paint_3d(&self, p: &Painter, r: Rect, song: &Song, a: &Arrangement) {
        self.paint_3d_with_lyrics(p, r, song, a, &crate::Lyrics::default());
    }

    pub fn paint_3d_with_lyrics(
        &self,
        p: &Painter,
        r: Rect,
        song: &Song,
        a: &Arrangement,
        lyrics: &crate::Lyrics,
    ) {
        let labels = a.tuning.labels(a.instrument);
        if r.width() < 160. || r.height() < 110. || labels.is_empty() {
            return;
        }
        let p = p.with_clip_rect(r);
        glass::backdrop(&p, r);
        let r = self.lyric_area(&p, r, lyrics);
        let p = p.with_clip_rect(r);
        let stage = Stage::new(self, r, a, labels.len());
        stage.road(&p);
        stage.neck(&p, &labels);
        stage.timeline(&p, song);
        stage.cues(&p, a);
        stage.notes(&p, a);
    }
}

fn notes(a: &Arrangement) -> impl Iterator<Item = &Note> {
    a.notes
        .iter()
        .chain(a.chords.iter().flat_map(|chord| &chord.notes))
}

fn open_string(note: &Note) -> bool {
    note.fret == 0
}

fn destination(note: &Note) -> u8 {
    note.techniques
        .iter()
        .find_map(|t| match t {
            Technique::Slide(f) | Technique::UnpitchedSlide(f) => u8::try_from(*f).ok(),
            _ => None,
        })
        .unwrap_or(note.fret)
}

impl<'a> Stage<'a> {
    fn new(view: &'a View, r: Rect, a: &'a Arrangement, strings: usize) -> Self {
        let width = r.width() - 2. * (r.width() * 0.06).clamp(34., 80.);
        let height = (r.height() * 0.34).min(strings as f32 * 38.);
        let bottom = r.bottom() - 32.;
        let neck = Rect::from_center_size(
            pos2(r.center().x, bottom - height / 2.),
            vec2(width, height),
        );
        // At the far plane even the highest string clears the top edge.
        let horizon = r.top() + 32. - (neck.top() - r.top() - 32.) / PERSPECTIVE;
        Self {
            view,
            neck,
            window: camera::window(view, a),
            positions: focus::positions(a),
            strings,
            horizon,
        }
    }

    fn depth(&self, at: Position) -> f32 {
        (at.0 - self.view.now.0) as f32 / self.view.lookahead_seconds()
    }

    fn scale(z: f32) -> f32 {
        1. / (1. + PERSPECTIVE * z)
    }

    fn project(&self, column: f32, elevation: f32, z: f32) -> Pos2 {
        let scale = Self::scale(z);
        pos2(
            self.neck.center().x
                + ((column - self.window.left) / self.window.width() - 0.5)
                    * self.neck.width()
                    * scale,
            self.horizon + (self.neck.bottom() - elevation - self.horizon) * scale,
        )
    }

    fn elevation(&self, string: usize) -> f32 {
        let lane = self.view.lane(string, self.strings);
        self.neck.height() * (1. - (lane as f32 + 0.5) / self.strings as f32)
    }

    fn columns(&self) -> std::ops::Range<usize> {
        self.window.left.floor() as usize..self.window.right.ceil() as usize
    }

    fn focus(&self, time: Position) -> camera::Window {
        focus::at(&self.positions, time, self.window)
    }

    fn highlight(&self, p: &Painter, at: Position, near: f32, far: f32) {
        let hand = self.focus(at);
        let floor = |x, z| self.project(x, 0., z);
        for (l, r, color) in [
            (self.window.left, hand.left, Color::from_black_alpha(112)),
            (hand.left, hand.right, ACTIVE.gamma_multiply(0.09)),
            (hand.right, self.window.right, Color::from_black_alpha(112)),
        ] {
            if l < r {
                p.add(Shape::convex_polygon(
                    vec![floor(l, near), floor(l, far), floor(r, far), floor(r, near)],
                    color,
                    Stroke::NONE,
                ));
            }
        }
        for x in [hand.left, hand.right] {
            p.line_segment(
                [floor(x, near), floor(x, far)],
                Stroke::new(2., ACTIVE.gamma_multiply(0.85)),
            );
        }
    }

    fn road(&self, p: &Painter) {
        let floor = |x, z| self.project(x, 0., z);
        for col in self.columns() {
            let x = (col as f32).max(self.window.left);
            let end = (col as f32 + 1.).min(self.window.right);
            glass::gradient(
                p,
                [floor(x, 1.), floor(end, 1.)],
                [floor(x, 0.), floor(end, 0.)],
                Color::from_rgb(35, 96, 122),
                Color::from_rgb(8, 21, 42),
            );
        }
        // The two elevated rails carry the measure and chord cues at string height.
        for x in [self.window.left, self.window.right] {
            let rail = |z| self.project(x, self.neck.height(), z);
            p.add(Shape::convex_polygon(
                vec![floor(x, 0.), rail(0.), rail(1.), floor(x, 1.)],
                Color::from_rgba_unmultiplied(91, 164, 170, 14),
                Stroke::NONE,
            ));
            p.line_segment(
                [rail(0.), rail(1.)],
                Stroke::new(1.5, Color::from_white_alpha(66)),
            );
        }
        for col in self.columns().skip(1) {
            let x = col as f32;
            p.line_segment(
                [floor(x, 1.), floor(x, 0.)],
                Stroke::new(2., Color::from_black_alpha(128)),
            );
        }
        let mut at = self.view.now;
        let mut near = 0.;
        let start = self.positions.partition_point(|a| a.at <= at);
        for anchor in &self.positions[start..] {
            let far = self.depth(anchor.at);
            if far >= 1. {
                break;
            }
            self.highlight(p, at, near, far);
            near = far;
            at = anchor.at;
        }
        self.highlight(p, at, near, 1.);
        for x in [self.window.left, self.window.right] {
            glass::light(
                p,
                [floor(x, 1.), floor(x, 0.)],
                Color::from_rgb(137, 255, 242),
            );
        }
    }

    fn timeline(&self, p: &Painter, song: &Song) {
        let edge = self.window.right;
        let floor = |x, z| self.project(x, 0., z);
        for beat in &song.beats {
            let z = self.depth(beat.at);
            if !(0. ..=1.).contains(&z) {
                continue;
            }
            let left = floor(self.window.left, z);
            let stroke = if let Some(number) = beat.measure {
                p.text(
                    self.project(self.window.left, self.neck.height(), z) - vec2(9., 8.),
                    Align2::RIGHT_CENTER,
                    number,
                    FontId::monospace(13.),
                    SOFT,
                );
                Stroke::new(1.6, Color::from_white_alpha(74))
            } else {
                Stroke::new(1., Color::from_white_alpha(32))
            };
            p.line_segment([left, floor(edge, z)], stroke);
        }
        for section in &song.sections {
            let z = self.depth(section.at);
            if !(0. ..=1.).contains(&z) {
                continue;
            }
            let left = floor(self.window.left, z);
            p.line_segment([left, floor(edge, z)], Stroke::new(1.5, ACTIVE));
            p.text(
                self.project(self.window.left, self.neck.height(), z) - vec2(9., 16.),
                Align2::RIGHT_BOTTOM,
                &section.name,
                FontId::proportional(14.),
                ACTIVE,
            );
        }
    }

    fn neck(&self, p: &Painter, labels: &[&str]) {
        let r = self.neck;
        let hand = self.focus(self.view.now);
        glass::gradient(
            p,
            [r.left_top(), r.right_top()],
            [r.left_bottom(), r.right_bottom()],
            Color::from_rgba_unmultiplied(6, 21, 35, 222),
            Color::from_rgba_unmultiplied(4, 16, 30, 192),
        );
        p.hline(
            r.x_range(),
            r.top(),
            Stroke::new(1., Color::from_white_alpha(78)),
        );
        p.rect_filled(
            Rect::from_min_size(r.left_bottom(), vec2(r.width(), 32.)),
            0,
            Color::from_rgb(6, 10, 19),
        );
        let spacing = r.width() / self.window.width();
        let frets = p.with_clip_rect(Rect::from_min_max(r.min, pos2(r.right(), r.bottom() + 32.)));
        for col in self.columns() {
            let x = r.left() + spacing * (col as f32 - self.window.left);
            let nut = col == 1;
            frets.vline(
                x,
                r.y_range(),
                Stroke::new(
                    if nut { 3. } else { 1. },
                    Color::from_white_alpha(if nut { 150 } else { 56 }),
                ),
            );
            let center = pos2(x + spacing / 2., r.bottom() + 16.);
            if matches!(col % 12, 3 | 5 | 7 | 9) {
                frets.circle_filled(
                    pos2(center.x, r.center().y),
                    3.,
                    Color::from_white_alpha(96),
                );
            } else if col > 0 && col % 12 == 0 {
                for offset in [-5., 5.] {
                    frets.circle_filled(
                        pos2(center.x + offset, r.center().y),
                        3.,
                        Color::from_white_alpha(96),
                    );
                }
            }
            let margin = (center.x - r.left()).min(r.right() - center.x);
            if col > 0 && margin >= 11. && (spacing >= 18. || col % 3 == 0) {
                frets.text(
                    center,
                    Align2::CENTER_CENTER,
                    col,
                    FontId::monospace(16.),
                    if (hand.left..hand.right).contains(&(col as f32 + 0.5)) {
                        ACTIVE
                    } else {
                        TEXT
                    },
                );
            }
        }

        for (i, label) in labels.iter().enumerate() {
            let y = self.project(self.window.left, self.elevation(i), 0.).y;
            let color = COLORS[i];
            p.hline(
                r.x_range(),
                y,
                Stroke::new(4., Color::from_black_alpha(145)),
            );
            p.hline(
                r.x_range(),
                y,
                Stroke::new(1.8 - i as f32 * 0.12, color.gamma_multiply(0.8)),
            );
            let lane = r.height() / self.strings as f32;
            for x in [r.left() - 19., r.right() + 19.] {
                let badge = Rect::from_center_size(pos2(x, y), vec2(29., (lane * 0.88).min(30.)));
                p.rect_filled(badge, 5., Color::from_rgb(5, 11, 23));
                p.text(
                    badge.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::monospace((lane * 0.72).clamp(9., 18.)),
                    color,
                );
            }
        }
        let left = self.project(hand.left, 0., 0.).x;
        let right = self.project(hand.right, 0., 0.).x;
        for (l, r_edge) in [(r.left(), left), (right, r.right())] {
            frets.rect_filled(
                Rect::from_min_max(pos2(l, r.top()), pos2(r_edge, r.bottom() + 32.)),
                0,
                Color::from_black_alpha(136),
            );
        }
        glass::light(p, [r.left_bottom(), r.right_bottom()], TEXT);
        for x in [left, right] {
            frets.vline(x, r.y_range(), Stroke::new(2.5, ACTIVE));
        }
    }

    fn cues(&self, p: &Painter, a: &Arrangement) {
        let right = |z| self.project(self.window.right, self.neck.height(), z);
        let name = |z, text: &str| {
            p.text(
                right(z) + vec2(7., 0.),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(17.),
                TEXT,
            );
        };
        for shape in &a.handshapes {
            let start = self.depth(shape.start).max(0.);
            let end = self.depth(shape.end).min(1.);
            if start < end {
                p.line_segment([right(start), right(end)], Stroke::new(3., ACTIVE));
                name(start, &shape.name);
            }
        }
        for chord in &a.chords {
            let z = self.depth(chord.at);
            if !(0. ..=1.).contains(&z) {
                continue;
            }
            if let Some(label) = &chord.name
                && !a
                    .handshapes
                    .iter()
                    .any(|s| s.start <= chord.at && chord.at < s.end && s.name == *label)
            {
                name(z, label);
            }
            let hand = self.focus(chord.at);
            let bounds = chord
                .notes
                .iter()
                .map(|note| {
                    if open_string(note) {
                        (hand.left, hand.right)
                    } else {
                        let x = f32::from(note.fret);
                        (x, x + 1.)
                    }
                })
                .reduce(|(l, r), (x, y)| (l.min(x), r.max(y)));
            if let Some((l, r)) = bounds {
                let corner = |x, h| self.project(x, h, z);
                let h = self.neck.height();
                p.line_segment(
                    [corner(r, h), right(z)],
                    Stroke::new(1., Color::from_white_alpha(60)),
                );
                p.add(Shape::closed_line(
                    vec![corner(l, 0.), corner(l, h), corner(r, h), corner(r, 0.)],
                    Stroke::new(1.5, Color::from_white_alpha(135)),
                ));
            }
        }
    }

    fn notes(&self, p: &Painter, a: &Arrangement) {
        let mut visible: Vec<_> = notes(a)
            .filter_map(|n| {
                let start = self.depth(n.at);
                let end = self.depth(Position(n.at.0 + n.sustain.as_secs_f64()));
                let string = usize::from(n.string.0);
                // Give short attacks a brief flash at the neck even between display frames.
                (string < self.strings
                    && start <= 1.
                    && (end > 0. || self.view.now.0 - n.at.0 < 0.09))
                    .then_some((n, start, end, string))
            })
            .collect();
        visible.sort_by(|a, b| b.1.total_cmp(&a.1));
        let height = (self.neck.height() / self.strings as f32 * 0.76)
            .min(self.neck.width() / self.window.width() * 0.51)
            .clamp(9., 28.);
        let pointer = p
            .ctx()
            .pointer_hover_pos()
            .filter(|at| p.clip_rect().contains(*at));
        let mut hover = None;
        for (note, start, end, string) in visible {
            let z = start.max(0.);
            let active = start <= 0.;
            let color = COLORS[string];
            let h = self.elevation(string);
            let target = destination(note);
            let open = open_string(note) && (target == 0 || start >= 0.);
            let hand = self.focus(if active { self.view.now } else { note.at });
            let middle = (hand.left + hand.right) * 0.5;
            // A slide starts at the nut even when the attack spans the neck.
            let x = if open && target == 0 {
                middle
            } else {
                f32::from(note.fret) + 0.5
            };
            let col = |depth: f32| {
                let fraction = if end > start {
                    ((depth - start) / (end - start)).clamp(0., 1.)
                } else {
                    0.
                };
                x + (f32::from(target) - f32::from(note.fret)) * fraction
            };
            let size = |depth| (height * Self::scale(depth)).max(9.);
            let attack = if open { middle } else { col(z) };
            let center = self.project(attack, h, z);
            let base = self.project(attack, 0., z);
            if active && !open {
                let half = self.neck.width() / self.window.width() * 0.48;
                p.rect_filled(
                    Rect::from_min_max(
                        pos2(center.x - half, self.neck.top()),
                        pos2(center.x + half, self.neck.bottom()),
                    ),
                    2.,
                    color.gamma_multiply(0.13),
                );
                let left = self.project(hand.left, 0., 0.).x.min(center.x - half);
                let right = self.project(hand.right, 0., 0.).x.max(center.x + half);
                p.hline(left..=right, center.y, Stroke::new(2.5, color));
            }
            let open_width = open
                .then(|| hand.width() / self.window.width() * self.neck.width() * Self::scale(z));
            // Open strings land at both hand-position boundaries, without indicating a fret.
            if let Some(width) = open_width {
                for side in [-0.5, 0.5] {
                    let offset = vec2(width * side, 0.);
                    p.line_segment(
                        [center + offset, base + offset],
                        Stroke::new(1.5, color.gamma_multiply(0.75)),
                    );
                    p.line_segment(
                        [base + offset, base + offset - vec2(side * size(z) * 2., 0.)],
                        Stroke::new(2.5, color),
                    );
                }
            } else {
                p.line_segment([center, base], Stroke::new(1., color.gamma_multiply(0.52)));
                let foot = vec2(size(z) * 0.63, 0.);
                p.line_segment([base - foot, base + foot], Stroke::new(2.5, color));
            }
            if end > z {
                let far = end.min(1.);
                let edges = |depth| {
                    // Plain open sustains span the bar. Slides still trace the moving fret.
                    if open && target == 0 {
                        return [hand.left, hand.right].map(|x| self.project(x, h, depth));
                    }
                    let point = self.project(col(depth), h, depth);
                    let half = vec2(size(depth) * 0.39, 0.);
                    [point - half, point + half]
                };
                let [left, right] = edges(z);
                let [far_left, far_right] = edges(far);
                p.add(Shape::convex_polygon(
                    vec![left, far_left, far_right, right],
                    color.gamma_multiply(0.42),
                    Stroke::NONE,
                ));
                for edge in [[left, far_left], [right, far_right]] {
                    p.line_segment(edge, Stroke::new(1.3, color));
                }
            }
            let rect = gem::paint(p, center, size(z), color, note, active, open_width);
            if pointer.is_some_and(|at| rect.contains(at)) {
                hover = Some((rect, note));
            }
        }
        if let Some((rect, note)) = hover {
            Tooltip::always_open(
                p.ctx().clone(),
                p.layer_id(),
                egui::Id::unique("stage-note"),
                rect,
            )
            .show(|ui| {
                if open_string(note) {
                    ui.label(if gem::muted(note) {
                        "Muted string"
                    } else {
                        "Open string"
                    });
                } else {
                    ui.label(format!("Fret {}", note.fret));
                }
                for technique in &note.techniques {
                    ui.label(highway::description(technique));
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use song::{Instrument, StringIndex, Tuning};

    #[test]
    fn open_tails_match_bars_in_perspective_and_preserve_technique_marks() {
        let ctx = egui::Context::default();
        let view = View {
            now: Position(0.),
            speed: 210.,
            inverted: true,
        };
        let r = Rect::from_min_size(Pos2::ZERO, vec2(1000., 700.));
        let note = |time, fret, techniques| Note {
            at: Position(time),
            string: StringIndex(1),
            fret,
            sustain: std::time::Duration::from_secs(1),
            techniques,
        };
        let a = Arrangement {
            id: String::new(),
            name: String::new(),
            instrument: Instrument::Guitar,
            tuning: Tuning {
                offsets: vec![0; 6],
                capo: 0,
                cents: 0.,
            },
            notes: vec![
                note(0., 0, vec![Technique::PalmMute]),
                note(3.5, 0, vec![]),
                note(1., 12, vec![]),
                note(2., 0, vec![Technique::Ghost, Technique::Mute]),
                note(3., 0, vec![Technique::Ghost]),
                note(2.5, 0, vec![Technique::HandMute]),
            ],
            chords: vec![],
            anchors: vec![
                song::Anchor {
                    at: Position(0.),
                    fret: 3,
                    width: 4,
                },
                song::Anchor {
                    at: Position(2.),
                    fret: 10,
                    width: 5,
                },
            ],
            handshapes: vec![],
        };
        let stage = Stage::new(&view, r, &a, 6);
        let mut output = ctx.run_ui(Default::default(), |ui| stage.notes(ui.painter(), &a));
        output.textures_delta.clear();
        let mut labels = vec![];
        let mut bars = vec![];
        let mut tails = vec![];
        for clipped in &output.shapes {
            match &clipped.shape {
                Shape::Text(t) => labels.push(t.galley.text()),
                Shape::Path(path) if path.points.len() == 4 => tails.push(&path.points),
                Shape::Path(path) if path.points.len() == 6 => {
                    bars.push(Rect::from_points(&path.points));
                }
                _ => {}
            }
        }
        assert_eq!(labels, ["×", "×", "12", "m"]);
        assert_eq!(bars.len(), 5);
        assert_eq!(tails.len(), 6);
        // Farthest first. Only the fretted note (tail 4) has no bar.
        for (bar, (tail, z, far, first, width)) in bars.iter().zip([
            (tails[0], 0.875, 1., 10., 5.),
            (tails[1], 0.75, 1., 10., 5.),
            (tails[2], 0.625, 0.875, 10., 5.),
            (tails[3], 0.5, 0.75, 10., 5.),
            (tails[5], 0., 0.25, 3., 4.),
        ]) {
            assert!(tail[0].distance(bar.left_center()) < 0.01);
            assert!(tail[3].distance(bar.right_center()) < 0.01);
            assert_eq!(tail[1], stage.project(first, stage.elevation(1), far));
            assert_eq!(
                tail[2],
                stage.project(first + width, stage.elevation(1), far)
            );
            let left = stage.project(first, stage.elevation(1), z);
            assert!((bar.left() - left.x).abs() < 0.01);
            assert!((bar.center().y - left.y).abs() < 0.01);
            assert!(
                (bar.width() - width * stage.neck.width() / stage.window.width() * Stage::scale(z))
                    .abs()
                    < 0.01
            );
        }
    }
}
