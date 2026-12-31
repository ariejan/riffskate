//! Stateless projection from absolute audio time onto tablature or a perspective fretboard.
use egui::{Align2, Color32 as Color, FontId, Painter, Rect, Stroke, pos2, vec2};
use song::{Arrangement, Note, Position, Song};

mod highway;
mod lyrics;
pub use lyrics::Lyrics;
mod stage;
pub use stage::backdrop as highway_backdrop;

pub const BG: Color = Color::from_rgb(19, 22, 26);
pub const TEXT: Color = Color::from_rgb(244, 246, 241);
pub const SOFT: Color = Color::from_rgb(171, 182, 193);
pub const ACTIVE: Color = Color::from_rgb(133, 238, 202);
pub const LINE: Color = Color::from_rgb(54, 61, 69);
pub const PAD: f32 = 32.;
const COLORS: [Color; 8] = [
    Color::from_rgb(255, 131, 117),
    Color::from_rgb(255, 191, 99),
    Color::from_rgb(239, 227, 109),
    Color::from_rgb(114, 222, 171),
    Color::from_rgb(107, 195, 255),
    Color::from_rgb(189, 161, 255),
    Color::from_rgb(250, 148, 210),
    Color::from_rgb(150, 225, 230),
];

pub struct View {
    pub now: Position,
    pub speed: f32,
    pub inverted: bool,
}
impl View {
    fn x(&self, r: Rect, t: f64) -> f32 {
        r.left() + r.width() * 0.2 + ((t - self.now.0) as f32 * self.speed)
    }
    fn lane(&self, i: usize, n: usize) -> usize {
        if self.inverted { i } else { n - 1 - i }
    }
    fn visible(&self, r: Rect, n: &Note) -> bool {
        self.x(r, n.at.0 + n.sustain.as_secs_f64()) >= r.left() - 32.
            && self.x(r, n.at.0) <= r.right() + 32.
    }
    pub fn paint_with_lyrics(
        &self,
        p: &Painter,
        r: Rect,
        song: &Song,
        a: &Arrangement,
        lyrics: &Lyrics,
    ) {
        let staff = self.lyric_area(p, r, lyrics);
        self.paint(p, staff, song, a);
    }

    fn lyric_area(&self, p: &Painter, mut r: Rect, lyrics: &Lyrics) -> Rect {
        if !lyrics.is_empty() && r.height() >= 160. && r.width() >= 160. {
            lyrics.paint(
                p,
                Rect::from_min_size(r.min, vec2(r.width(), 40.)),
                self.now,
            );
            r.min.y += 40.;
        }
        r
    }

    pub fn paint(&self, p: &Painter, r: Rect, song: &Song, a: &Arrangement) {
        let labels = a.tuning.labels(a.instrument);
        let count = labels.len();
        let mut staff = r.shrink2(vec2(0., 38.));
        let chord_top = staff.top() - 6.;
        let has_chords = !a.handshapes.is_empty() || a.chords.iter().any(|c| c.name.is_some());
        if has_chords {
            staff.min.y += 22.;
        }
        let step = staff.height() / count as f32;
        if count == 0 || step <= 0. {
            return;
        }
        let y = |i| staff.top() + step * (self.lane(i, count) as f32 + 0.5);
        let play = self.x(r, self.now.0);
        let start = r.left() + 68.;
        let p = p.with_clip_rect(r);
        let tab = p.with_clip_rect(r.intersect(Rect::from_min_max(pos2(start, r.top()), r.max)));
        for b in &song.beats {
            let x = self.x(r, b.at.0);
            if !(start..=r.right()).contains(&x) {
                continue;
            }
            let color = if let Some(m) = b.measure {
                tab.text(
                    pos2(x + 6., staff.bottom()),
                    Align2::LEFT_TOP,
                    m,
                    FontId::monospace(14.),
                    SOFT,
                );
                LINE
            } else {
                Color::from_gray(38)
            };
            tab.vline(x, staff.y_range(), Stroke::new(1., color));
        }
        for s in &song.sections {
            let x = self.x(r, s.at.0);
            if !(start..=r.right()).contains(&x) {
                continue;
            }
            tab.text(
                pos2(x + 7., r.top() + 7.),
                Align2::LEFT_TOP,
                &s.name,
                FontId::proportional(17.),
                ACTIVE,
            );
            tab.vline(x, r.top() + 10.0..=chord_top, Stroke::new(2., ACTIVE));
        }
        if has_chords {
            self.paint_chords(&tab, r, a, chord_top, staff.top() - 6.);
        }
        for (i, label) in labels.iter().enumerate() {
            let color = COLORS[i];
            p.text(
                pos2(r.left() + PAD, y(i)),
                Align2::CENTER_CENTER,
                label,
                FontId::monospace(20.),
                color,
            );
            tab.hline(
                start..=r.right(),
                y(i),
                Stroke::new(1.5, color.gamma_multiply(0.35)),
            );
        }
        tab.rect_filled(
            Rect::from_min_max(pos2(start, staff.top()), pos2(play, staff.bottom())),
            0,
            Color::from_black_alpha(70),
        );
        tab.vline(play, staff.y_range(), Stroke::new(2., TEXT));
        tab.rect_filled(
            Rect::from_center_size(pos2(play, staff.top()), vec2(12., 4.)),
            1,
            TEXT,
        );
        let mut lanes: [_; 8] = std::array::from_fn(|_| Vec::new());
        for note in a
            .notes
            .iter()
            .chain(a.chords.iter().flat_map(|chord| &chord.notes))
            .filter(|note| self.visible(r, note))
        {
            let string = note.string.0 as usize;
            if string < count {
                lanes[string].push(highway::Hit {
                    note,
                    x: self.x(r, note.at.0),
                    end: self.x(r, note.at.0 + note.sustain.as_secs_f64()),
                });
            }
        }
        let bounds = tab.clip_rect();
        for (i, hits) in lanes[..count].iter().enumerate() {
            let lane = Rect::from_min_max(
                pos2(bounds.left(), y(i) - step * 0.5),
                pos2(bounds.right(), y(i) + step * 0.5),
            );
            highway::paint(&tab, lane, play, COLORS[i], hits);
        }
    }

    fn paint_chords(&self, p: &Painter, r: Rect, a: &Arrangement, top: f32, rail: f32) {
        let clip = p.clip_rect();
        let bounds = clip.left()..=clip.right();
        let spans: Vec<_> = a
            .handshapes
            .iter()
            .filter_map(|shape| {
                let left = self.x(r, shape.start.0);
                let right = self.x(r, shape.end.0);
                (left <= clip.right() && right > clip.left()).then_some((shape, left, right))
            })
            .collect();
        let mut cues: Vec<_> = spans
            .iter()
            .map(|(shape, left, right)| {
                (
                    left.max(clip.left()),
                    Some(right.min(clip.right())),
                    shape.name.as_str(),
                )
            })
            .collect();
        cues.extend(a.chords.iter().filter_map(|chord| {
            let name = chord.name.as_deref()?;
            let x = self.x(r, chord.at.0);
            if !bounds.contains(&x) {
                return None;
            }
            let covered = spans.iter().any(|(shape, _, _)| {
                shape.name == name && shape.start <= chord.at && chord.at < shape.end
            });
            (!covered).then_some((x, None, name))
        }));
        cues.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut label_end = clip.left();
        for (x, end, name) in cues {
            let stroke = Stroke::new(1.5, SOFT);
            if let Some(end) = end {
                p.hline(x..=end, rail, stroke);
            }
            p.vline(x, rail - 4. ..=rail, stroke);
            let label = p.layout_no_wrap(name.into(), FontId::proportional(14.), TEXT);
            let left = x + 4.;
            let right = left + label.size().x;
            if left >= label_end && right <= clip.right() {
                p.galley(pos2(left, top), label, TEXT);
                label_end = right + 5.;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absolute_projection() {
        let r = Rect::from_min_size(pos2(0., 0.), vec2(1000., 600.));
        let mut v = View {
            now: Position(5.),
            speed: 200.,
            inverted: false,
        };
        let n = Note {
            at: Position(3.),
            string: song::StringIndex(0),
            fret: 2,
            sustain: std::time::Duration::from_secs(2),
            techniques: vec![],
        };
        assert!(v.visible(r, &n));
        assert_eq!(v.x(r, 6.), 400.);
        assert_eq!(v.lane(0, 6), 5);
        assert_eq!(v.lane(3, 4), 0);
        v.inverted = true;
        assert_eq!(v.lane(0, 4), 0);
        assert_eq!(v.lane(0, 6), 0);
        assert_eq!(v.lane(5, 6), 5);
        v.now = Position(7.);
        assert!(!v.visible(r, &n));
        let jumped = v.x(r, 8.);
        for i in 0..=420 {
            v.now = Position(i as f64 / 60.);
            assert!(v.x(r, 8.).is_finite())
        }
        assert_eq!(v.x(r, 8.), jumped);
    }
}
