//! Stateless projection from absolute audio time onto a tablature staff.
use egui::{Align2, Color32 as Color, FontId, Painter, Rect, Stroke, pos2, vec2};
use song::{Arrangement, Note, Position, Song, Technique};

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
        self.x(r, n.at.0 + n.sustain.as_secs_f64()) >= r.left() - 28.
            && self.x(r, n.at.0) <= r.right() + 28.
    }
    pub fn paint(&self, p: &Painter, r: Rect, song: &Song, a: &Arrangement) {
        let labels = a.tuning.labels(a.instrument);
        let count = labels.len();
        let staff = r.shrink2(vec2(0., 38.));
        let step = staff.height() / count as f32;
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
            tab.vline(x, r.top() + 10.0..=staff.top(), Stroke::new(2., ACTIVE));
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
        let size = (step * 0.56).clamp(18., 44.);
        let notes = a
            .notes
            .iter()
            .chain(a.chords.iter().flat_map(|c| &c.notes))
            .filter(|n| self.visible(r, n));
        for n in notes.clone() {
            let i = n.string.0 as usize;
            let x = self.x(r, n.at.0);
            let end = self.x(r, n.at.0 + n.sustain.as_secs_f64());
            if end > x {
                tab.hline(
                    x.max(start)..=end.min(r.right()),
                    y(i),
                    Stroke::new(6., COLORS[i].gamma_multiply(0.8)),
                );
            }
        }
        for n in notes {
            let i = n.string.0 as usize;
            let x = self.x(r, n.at.0);
            if x < start - 28. {
                continue;
            }
            let at = pos2(x, y(i));
            let color = if x < play - size * 0.5 {
                COLORS[i].gamma_multiply(0.55)
            } else {
                COLORS[i]
            };
            let width = if n.fret >= 10 { size * 1.22 } else { size };
            let rect = Rect::from_center_size(at, vec2(width, size));
            tab.rect_filled(rect.expand(2.), 7, BG);
            tab.rect_filled(rect, 5, color);
            tab.text(
                at,
                Align2::CENTER_CENTER,
                n.fret,
                FontId::monospace(size * 0.72),
                BG,
            );
            if !n.techniques.is_empty() {
                let tags = n.techniques.iter().map(mark).collect::<Vec<_>>().join(" ");
                tab.text(
                    pos2(x, rect.top() - 1.),
                    Align2::CENTER_BOTTOM,
                    tags,
                    FontId::monospace(13.),
                    color,
                );
            }
        }
    }
}
fn mark(t: &Technique) -> String {
    use Technique::*;
    match t {
        Slide(f) => return format!("/{f}"),
        UnpitchedSlide(f) => return format!("~/{f}"),
        Bend(b) => return format!("b{b}"),
        Hammer => "H",
        Pull => "P",
        Harmonic => "NH",
        Pinch => "PH",
        PalmMute => "PM",
        Mute => "x",
        Vibrato => "~",
        Tremolo => "tr",
        Accent => ">",
        Tap => "T",
        Link => "_",
        HandMute => "X",
        Pop => "pop",
        Slap => "S",
    }
    .into()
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
