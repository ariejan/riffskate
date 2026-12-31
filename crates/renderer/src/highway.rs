use std::sync::Arc;

use egui::{
    Color32 as Color, FontId, Galley, Id, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Tooltip,
    pos2, vec2,
};
use song::{BendKind, Note, Technique};

use crate::{BG, TEXT};

pub(super) struct Hit<'a> {
    pub note: &'a Note,
    pub x: f32,
    pub end: f32,
}

struct Head<'a> {
    hit: &'a Hit<'a>,
    label: Arc<Galley>,
    rect: Rect,
    ghost: bool,
    muted: bool,
    overflow: bool,
}

const GAP: f32 = 2.;

pub(super) fn paint(p: &Painter, lane: Rect, play: f32, color: Color, hits: &[Hit<'_>]) {
    let p = p.with_clip_rect(lane);
    let center = lane.center().y;
    let height = (lane.height() * 0.34).clamp(9., 18.);
    let font = FontId::monospace((height * 0.82).clamp(8., 14.));
    let mut heads: Vec<_> = hits
        .iter()
        .filter_map(|hit| {
            let ghost = hit.note.techniques.contains(&Technique::Ghost);
            let muted = hit.note.techniques.iter().any(is_mute);
            let label = if muted {
                "×".into()
            } else if ghost {
                format!("({})", hit.note.fret)
            } else {
                hit.note.fret.to_string()
            };
            let label = p.layout_no_wrap(label, font.clone(), Color::PLACEHOLDER);
            let rect = Rect::from_center_size(
                pos2(hit.x, center),
                vec2((label.size().x + 4.).max(height), height),
            );
            (rect.right() >= lane.left() - 32. && rect.left() <= lane.right() + 32.).then_some(
                Head {
                    hit,
                    label,
                    rect,
                    ghost,
                    muted,
                    overflow: false,
                },
            )
        })
        .collect();
    heads.sort_by(|a, b| a.rect.left().total_cmp(&b.rect.left()));
    place_heads(&mut heads, lane, height);

    for hit in hits {
        if hit.end > hit.x && hit.end >= lane.left() && hit.x <= lane.right() {
            paint_tail(&p, hit, center, height, color.gamma_multiply(0.75));
        }
    }

    let pointer = p.ctx().pointer_hover_pos().filter(|at| lane.contains(*at));
    let mut hovered: Option<(&Head<'_>, f32)> = None;
    for head in &heads {
        let color = if head.hit.x < play - 6. {
            color.gamma_multiply(0.62)
        } else {
            color
        };
        if head.overflow {
            p.circle_filled(head.rect.center(), 1., color);
        } else {
            paint_head(&p, center, head, color);
        }
        if let Some(at) = pointer.filter(|at| head.rect.contains(*at)) {
            let distance = at.distance_sq(head.rect.center());
            if hovered.is_none_or(|(_, closest)| distance < closest) {
                hovered = Some((head, distance));
            }
        }
    }

    paint_tags(&p, lane, &heads, center, height, play, color);
    if let Some((head, _)) = hovered {
        let labels = head
            .hit
            .note
            .techniques
            .iter()
            .map(description)
            .collect::<Vec<_>>();
        let mut details = format!("Fret {}", head.hit.note.fret);
        if !labels.is_empty() {
            details.push_str(" · ");
            details.push_str(&labels.join(" · "));
        }
        Tooltip::always_open(
            p.ctx().clone(),
            p.layer_id(),
            Id::unique("highway-note"),
            head.rect,
        )
        .show(|ui| ui.label(details));
    }
}

fn place_heads(heads: &mut [Head<'_>], lane: Rect, height: f32) {
    let mut remaining = heads;
    while let Some((first, rest)) = remaining.split_first() {
        let mut right = first.rect.right();
        let neighbors = rest
            .iter()
            .take_while(|head| {
                if head.rect.left() >= right + GAP {
                    return false;
                }
                right = right.max(head.rect.right());
                true
            })
            .count();
        let (group, next) = remaining.split_at_mut(neighbors + 1);
        if neighbors > 0 {
            let shift = (height + GAP) * 0.5;
            let mut ends = [f32::NEG_INFINITY; 2];
            for head in group {
                if let Some(row) = ends.iter().position(|end| head.rect.left() >= *end + GAP) {
                    ends[row] = head.rect.right();
                    let offset = if row == 0 { -shift } else { shift };
                    head.rect = head.rect.translate(vec2(0., offset));
                } else {
                    head.overflow = true;
                    head.rect =
                        Rect::from_center_size(pos2(head.hit.x, lane.center().y), vec2(3., GAP));
                }
            }
        }
        remaining = next;
    }
}

fn paint_head(p: &Painter, center: f32, head: &Head<'_>, color: Color) {
    let rect = head.rect;
    if rect.center().y != center {
        p.line_segment(
            [pos2(head.hit.x, center), rect.center()],
            Stroke::new(1.5, color),
        );
    }
    let outline = head.ghost || head.muted;
    p.rect_filled(rect, 3, if outline { BG } else { color });
    if head.hit.note.techniques.contains(&Technique::Accent) {
        p.rect_stroke(rect, 3, Stroke::new(1.5, TEXT), StrokeKind::Inside);
    } else if outline {
        p.rect_stroke(rect, 3, Stroke::new(1., color), StrokeKind::Inside);
    }
    let text_color = if outline { color } else { BG };
    p.galley(
        rect.center() - head.label.size() * 0.5,
        head.label.clone(),
        text_color,
    );
}

fn paint_tail(p: &Painter, hit: &Hit<'_>, y: f32, height: f32, color: Color) {
    use Technique::*;
    let stroke = Stroke::new(2.5, color);
    let mut shaped = false;
    for tech in &hit.note.techniques {
        let points = match *tech {
            Slide(fret) | UnpitchedSlide(fret) => {
                let direction = (i16::from(hit.note.fret) - fret).signum() as f32;
                let start = pos2(hit.x, y);
                let end = pos2(hit.end, y + direction * height * 0.55);
                if matches!(tech, UnpitchedSlide(_)) {
                    shaped = true;
                    // Clip before generating dashes, including for long sustains.
                    let clip = p.clip_rect().expand(6.);
                    let length = end.x - start.x;
                    let left = clip.left().max(start.x);
                    let right = clip.right().min(end.x);
                    let mut x = left - (left - start.x.rem_euclid(8.)).rem_euclid(8.);
                    let point = |x: f32| pos2(x, egui::lerp(y..=end.y, (x - start.x) / length));
                    while x < right {
                        p.line_segment([point(x), point((x + 4.).min(end.x))], stroke);
                        x += 8.;
                    }
                    continue;
                }
                vec![start, end]
            }
            Bend { peak, kind } => bend_path(hit, y, height, peak, kind),
            _ => continue,
        };
        shaped = true;
        p.add(Shape::line(points, stroke));
    }
    if !shaped {
        p.hline(hit.x..=hit.end, y, stroke);
    }
}

fn bend_path(hit: &Hit<'_>, y: f32, height: f32, peak: f32, kind: BendKind) -> Vec<Pos2> {
    use BendKind::*;
    let raised = y - height * (0.32 + 0.12 * peak.abs().min(3.));
    let point = |fraction, y| pos2(egui::lerp(hit.x..=hit.end, fraction), y);
    match kind {
        Up => vec![point(0., y), point(0.55, raised), point(1., raised)],
        Release | PreBendRelease => vec![point(0., raised), point(0.45, raised), point(1., y)],
        PreBend => vec![point(0., y), point(0., raised), point(1., raised)],
        RoundTrip => vec![
            point(0., y),
            point(0.45, raised),
            point(0.55, raised),
            point(1., y),
        ],
    }
}

fn paint_tags(
    p: &Painter,
    lane: Rect,
    heads: &[Head<'_>],
    center: f32,
    height: f32,
    play: f32,
    color: Color,
) {
    let mut right = lane.left();
    let top = heads
        .iter()
        .filter(|head| !head.overflow)
        .map(|head| head.rect.top())
        .fold(center - height * 0.5, f32::min);
    for head in heads.iter().filter(|head| !head.overflow) {
        let tags = head
            .hit
            .note
            .techniques
            .iter()
            .filter_map(mark)
            .collect::<Vec<_>>();
        if tags.is_empty() {
            continue;
        }
        let label = p.layout_no_wrap(tags.join(" "), FontId::monospace(10.), Color::PLACEHOLDER);
        let x = head.hit.x - label.size().x * 0.5;
        let y = top - GAP - label.size().y;
        if x >= right && y >= lane.top() && x + label.size().x <= lane.right() {
            let color = if head.hit.x < play - 6. {
                color.gamma_multiply(0.62)
            } else {
                color
            };
            right = x + label.size().x + GAP;
            p.galley(pos2(x, y), label, color);
        }
    }
}

fn is_mute(tech: &Technique) -> bool {
    matches!(tech, Technique::Mute | Technique::HandMute)
}

fn mark(tech: &Technique) -> Option<String> {
    use Technique::*;
    Some(match *tech {
        Slide(fret) => format!("/{fret}"),
        UnpitchedSlide(fret) => format!("~/{fret}"),
        Bend { peak, kind } => {
            let arrow = match kind {
                BendKind::Up => "↑",
                BendKind::Release => "↓",
                BendKind::PreBend => "pre",
                BendKind::PreBendRelease => "pre↓",
                BendKind::RoundTrip => "↑↓",
            };
            format!("{arrow}{peak}")
        }
        Hammer => "H".into(),
        Pull => "P".into(),
        Harmonic => "NH".into(),
        Pinch => "PH".into(),
        PalmMute => "PM".into(),
        Vibrato => "~".into(),
        Tremolo => "tr".into(),
        Tap => "T".into(),
        Link => "→".into(),
        Pop => "pop".into(),
        Slap => "S".into(),
        Accent | Ghost | Mute | HandMute => return None,
    })
}

pub(super) fn description(tech: &Technique) -> String {
    use Technique::*;
    match *tech {
        Slide(fret) => format!("Slide to fret {fret}"),
        UnpitchedSlide(fret) => format!("Unpitched slide toward fret {fret}"),
        Bend { peak, kind } => {
            let name = match kind {
                BendKind::Up => "Bend",
                BendKind::Release => "Bend release",
                BendKind::PreBend => "Pre-bend",
                BendKind::PreBendRelease => "Pre-bend and release",
                BendKind::RoundTrip => "Bend and release",
            };
            format!("{name} ({peak} semitones)")
        }
        Hammer => "Hammer-on".into(),
        Pull => "Pull-off".into(),
        Harmonic => "Natural harmonic".into(),
        Pinch => "Pinch harmonic".into(),
        PalmMute => "Palm mute".into(),
        Mute => "String mute".into(),
        Vibrato => "Vibrato".into(),
        Tremolo => "Tremolo picking".into(),
        Accent => "Accent".into(),
        Ghost => "Ghost note".into(),
        Tap => "Tap".into(),
        Link => "Link to next".into(),
        HandMute => "Fret-hand mute".into(),
        Pop => "Pop".into(),
        Slap => "Slap".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use song::{Position, StringIndex};
    use std::time::Duration;

    fn note(fret: u8, techniques: Vec<Technique>) -> Note {
        Note {
            at: Position(0.),
            string: StringIndex(0),
            fret,
            sustain: Duration::ZERO,
            techniques,
        }
    }

    #[test]
    fn dense_frets_and_chord_members_keep_their_onsets() {
        use song::{Arrangement, Chord, Instrument, Metadata, Song, Tuning};

        let mut second = note(15, vec![Technique::Pull]);
        second.at = Position(0.07);
        let mut other_string = note(17, vec![]);
        other_string.at = second.at;
        other_string.string = StringIndex(1);
        let a = Arrangement {
            id: "synthetic".into(),
            name: "Synthetic".into(),
            instrument: Instrument::Guitar,
            tuning: Tuning {
                offsets: vec![0; 6],
                capo: 0,
                cents: 0.,
            },
            notes: vec![note(12, vec![Technique::Hammer])],
            chords: vec![Chord {
                at: second.at,
                template: None,
                name: None,
                notes: vec![second, other_string],
            }],
            anchors: vec![],
            handshapes: vec![],
        };
        let song = Song {
            metadata: Metadata {
                title: "Test".into(),
                artist: "Test".into(),
                album: None,
                year: None,
                duration: Duration::from_secs(2),
            },
            arrangements: vec![a],
            stems: vec![],
            beats: vec![],
            sections: vec![],
        };
        let ctx = egui::Context::default();
        for inverted in [false, true] {
            let mut frame = ctx.run_ui(Default::default(), |ui| {
                crate::View {
                    now: Position(0.),
                    speed: 210.,
                    inverted,
                }
                .paint(
                    ui.painter(),
                    Rect::from_min_size(Pos2::ZERO, vec2(1000., 500.)),
                    &song,
                    &song.arrangements[0],
                );
            });
            frame.textures_delta.clear();
            let text = |fret| {
                frame
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        Shape::Text(t) if t.galley.text() == fret => {
                            Some(Rect::from_min_size(t.pos, t.galley.size()))
                        }
                        _ => None,
                    })
                    .unwrap()
            };
            let first = text("12");
            let second = text("15");
            let other_string = text("17");
            assert!(!first.intersects(second));
            assert!((first.center().x - 200.).abs() < 0.5);
            assert!((second.center().x - 214.7).abs() < 0.5);
            assert_eq!(second.center().x, other_string.center().x);
            assert_eq!(other_string.center().y < second.center().y, !inverted);
        }
    }

    #[test]
    fn paints_distinct_fretted_techniques() {
        let notes = [
            note(3, vec![Technique::Accent, Technique::Slide(8)]),
            note(10, vec![Technique::Ghost, Technique::UnpitchedSlide(6)]),
            note(5, vec![Technique::Mute]),
            note(
                8,
                vec![Technique::Bend {
                    peak: 2.,
                    kind: BendKind::RoundTrip,
                }],
            ),
        ];
        let ctx = egui::Context::default();
        let mut frame = ctx.run_ui(Default::default(), |ui| {
            let hits = notes
                .each_ref()
                .into_iter()
                .enumerate()
                .map(|(i, note)| {
                    let x = 70. + i as f32 * 100.;
                    Hit {
                        note,
                        x,
                        end: x + 40.,
                    }
                })
                .collect::<Vec<_>>();
            paint(
                ui.painter(),
                Rect::from_min_size(Pos2::ZERO, vec2(480., 60.)),
                0.,
                TEXT,
                &hits,
            );
        });
        frame.textures_delta.clear();
        let shapes = frame.shapes.iter().map(|s| &s.shape).collect::<Vec<_>>();
        let has_text = |label| {
            shapes
                .iter()
                .any(|s| matches!(s, Shape::Text(t) if t.galley.text() == label))
        };
        assert!(has_text("(10)"));
        assert!(has_text("×"));
        assert!(has_text("↑↓2"));
        assert!(shapes.iter().any(
            |s| matches!(s, Shape::Rect(r) if r.rect.center().x == 70. && r.stroke.width == 1.5)
        ));
        assert!(shapes.iter().any(|s| matches!(s, Shape::Path(p) if p.points.len() == 2 && p.points[0].x == 70. && p.points[1].y < p.points[0].y)));
        assert!(shapes.iter().filter(|s| matches!(s, Shape::LineSegment { points, .. } if points[0].x >= 170. && points[1].x <= 210. && points[1].y > points[0].y)).count() > 1);
        assert!(shapes.iter().any(|s| matches!(s, Shape::Path(p) if p.points.len() == 4 && p.points[0].x == 370. && p.points[1].y < p.points[0].y && p.points[3].y == p.points[0].y)));
    }
}
