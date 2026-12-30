//! Compact, faceted note blocks for the perspective highway.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};
use song::{Note, Technique};

use crate::BG;

/// Paint a gem centered on its string and return the body used for hit testing.
pub(super) fn paint(
    p: &Painter,
    center: Pos2,
    height: f32,
    color: Color32,
    note: &Note,
    active: bool,
) -> Rect {
    let height = height.clamp(8.0, 28.0);
    let body = Rect::from_center_size(center, vec2(height * 1.55, height));
    let ghost = note.techniques.contains(&Technique::Ghost);
    let muted = note
        .techniques
        .iter()
        .any(|t| matches!(t, Technique::Mute | Technique::HandMute));
    let open = note.fret == 0 && !muted;
    let accent = note.techniques.contains(&Technique::Accent);
    let bevel = height * 0.17;
    let depth = height * 0.16;

    if active {
        let halo = body.expand(height * 0.09);
        p.rect_filled(halo, height * 0.26, color.gamma_multiply(0.22));
        p.rect_stroke(
            halo,
            height * 0.26,
            Stroke::new((height * 0.07).max(0.7), color.gamma_multiply(0.65)),
            StrokeKind::Outside,
        );
    }

    let shade = if muted {
        mix(BG, color, 0.31)
    } else if ghost {
        mix(BG, color, 0.54)
    } else {
        color
    };
    let face = if open {
        mix(Color32::WHITE, color, 0.39)
    } else {
        shade
    };
    let top = mix(face, Color32::WHITE, if open { 0.16 } else { 0.28 });
    let edge = mix(shade, BG, 0.44);
    let dark = Color32::from_rgb(19, 26, 31);
    let left = body.left();
    let right = body.right();
    let y0 = body.top();
    let y1 = body.bottom();

    // Drop shadow, side face, and upper bevel make a shallow prism without
    // adding anything outside the string's allotted height.
    p.rect_filled(
        body.translate(vec2(0.0, height * 0.055)),
        height * 0.2,
        Color32::from_black_alpha(95),
    );
    polygon(
        p,
        [
            pos2(left + bevel, y0 + depth),
            pos2(right - bevel, y0 + depth),
            pos2(right, y0 + bevel + depth),
            pos2(right - bevel, y1),
            pos2(left + bevel, y1),
            pos2(left, y0 + bevel + depth),
        ],
        edge,
    );
    polygon(
        p,
        [
            pos2(left + bevel, y0),
            pos2(right - bevel, y0),
            pos2(right, y0 + bevel),
            pos2(right - bevel, y0 + bevel + depth),
            pos2(left + bevel, y0 + bevel + depth),
            pos2(left, y0 + bevel),
        ],
        top,
    );
    polygon(
        p,
        [
            pos2(left + bevel * 0.45, y0 + bevel + depth * 0.55),
            pos2(right - bevel * 0.45, y0 + bevel + depth * 0.55),
            pos2(right - bevel * 0.78, y1 - bevel * 0.34),
            pos2(left + bevel * 0.78, y1 - bevel * 0.34),
        ],
        face,
    );
    p.line_segment(
        [
            pos2(left + bevel * 0.8, y1 - bevel * 0.32),
            pos2(right - bevel * 0.8, y1 - bevel * 0.32),
        ],
        Stroke::new((height * 0.05).max(0.5), mix(shade, BG, 0.3)),
    );

    if open {
        let inset = body.shrink2(vec2(height * 0.14, height * 0.24));
        p.rect_stroke(
            inset,
            height * 0.11,
            Stroke::new((height * 0.055).max(0.6), mix(color, BG, 0.3)),
            StrokeKind::Inside,
        );
    }
    if ghost {
        p.rect_stroke(
            body.shrink(height * 0.06),
            height * 0.15,
            Stroke::new((height * 0.07).max(0.65), mix(color, Color32::WHITE, 0.34)),
            StrokeKind::Inside,
        );
    }
    if accent {
        p.line_segment(
            [
                pos2(left + bevel, y0 + height * 0.09),
                pos2(right - bevel, y0 + height * 0.09),
            ],
            Stroke::new((height * 0.1).max(0.8), Color32::WHITE),
        );
    }

    let label = if muted {
        "×".to_owned()
    } else {
        note.fret.to_string()
    };
    p.text(
        center + vec2(0.0, height * 0.09),
        Align2::CENTER_CENTER,
        label,
        FontId::monospace((height * 0.70).clamp(7.0, 20.0)),
        if muted {
            mix(color, Color32::WHITE, 0.53)
        } else {
            dark
        },
    );

    if height >= 14.0
        && let Some(cue) = note.techniques.iter().find_map(technique_cue)
    {
        let badge = pos2(right - height * 0.18, y0 + height * 0.25);
        p.circle_filled(badge, height * 0.21, dark);
        p.text(
            badge,
            Align2::CENTER_CENTER,
            cue,
            FontId::monospace(height * 0.33),
            Color32::WHITE,
        );
    }
    body
}

fn polygon<const N: usize>(p: &Painter, points: [Pos2; N], fill: Color32) {
    p.add(Shape::convex_polygon(points.to_vec(), fill, Stroke::NONE));
}

fn mix(a: Color32, b: Color32, toward_b: f32) -> Color32 {
    let blend = |x: u8, y: u8| (x as f32 * (1.0 - toward_b) + y as f32 * toward_b).round() as u8;
    Color32::from_rgb(
        blend(a.r(), b.r()),
        blend(a.g(), b.g()),
        blend(a.b(), b.b()),
    )
}

fn technique_cue(technique: &Technique) -> Option<&'static str> {
    use Technique::*;
    match technique {
        Slide(_) | UnpitchedSlide(_) => Some("/"),
        Bend { .. } => Some("↑"),
        Hammer => Some("H"),
        Pull => Some("P"),
        Harmonic => Some("◇"),
        Pinch => Some("✦"),
        PalmMute => Some("m"),
        Vibrato => Some("~"),
        Tremolo => Some("≋"),
        Tap => Some("T"),
        Link => Some("→"),
        Pop => Some("p"),
        Slap => Some("S"),
        Accent | Ghost | Mute | HandMute => None,
    }
}
