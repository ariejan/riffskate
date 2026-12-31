//! Illuminated note blocks for the perspective highway.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};
use song::{Note, Technique};

use crate::BG;

pub(super) fn muted(note: &Note) -> bool {
    note.techniques
        .iter()
        .any(|t| matches!(t, Technique::Mute | Technique::HandMute))
}

/// Paint a block or an open-string bar and return its hover bounds.
pub(super) fn paint(
    p: &Painter,
    center: Pos2,
    height: f32,
    color: Color32,
    note: &Note,
    active: bool,
    open_width: Option<f32>,
) -> Rect {
    let height = height.clamp(8.0, 28.0);
    let ghost = note.techniques.contains(&Technique::Ghost);
    let muted = muted(note);
    if let Some(width) = open_width {
        let body = open_bar(p, center, width, height, color, active, ghost || muted);
        if muted {
            p.circle_filled(center, height * 0.4, BG);
            mute_mark(p, center, height, Color32::WHITE);
        }
        markings(p, body, height, note);
        return body;
    }
    let body = Rect::from_center_size(center, vec2(height * 1.85, height));
    if !ghost && !muted {
        let intensity = if active { 1. } else { 0.42 };
        for (spread, alpha) in [(0.36, 0.07), (0.22, 0.14), (0.1, 0.28)] {
            p.rect_filled(
                body.expand(height * spread),
                height * 0.4,
                color.gamma_multiply(alpha * intensity),
            );
        }
    }

    let shade = if muted {
        mix(BG, color, 0.31)
    } else if ghost {
        mix(BG, color, 0.54)
    } else {
        color
    };
    let radius = height * 0.26;
    p.rect_filled(
        body.translate(vec2(0., height * 0.1)),
        radius,
        mix(shade, BG, 0.62),
    );
    p.rect_filled(body, radius, shade);
    let rim = body.shrink(height * 0.07);
    super::glass::gradient(
        p,
        [rim.left_top(), rim.right_top()],
        [rim.left_center(), rim.right_center()],
        Color32::from_white_alpha(94),
        Color32::TRANSPARENT,
    );
    let rim_stroke = if ghost {
        Stroke::new((height * 0.07).max(0.65), mix(color, Color32::WHITE, 0.34))
    } else if active {
        Stroke::new(1.8, mix(shade, Color32::WHITE, 0.92))
    } else {
        Stroke::new(0.8, mix(shade, Color32::WHITE, 0.35))
    };
    p.rect_stroke(body, radius, rim_stroke, StrokeKind::Inside);

    if muted {
        mute_mark(p, center, height, mix(color, Color32::WHITE, 0.53));
    } else if height >= 11. && note.fret > 0 && !(active && super::destination(note) != note.fret) {
        // A travelling slide no longer sits on its original fret.
        p.text(
            center,
            Align2::CENTER_CENTER,
            note.fret,
            FontId::monospace(height * 0.66),
            if ghost { Color32::WHITE } else { BG },
        );
    }
    markings(p, body, height, note);
    body
}

fn open_bar(
    p: &Painter,
    center: Pos2,
    width: f32,
    height: f32,
    color: Color32,
    active: bool,
    dimmed: bool,
) -> Rect {
    let thickness = height * if active { 0.52 } else { 0.36 };
    let body = Rect::from_center_size(center, vec2(width, thickness));
    let tip = thickness * 1.5;
    let [l, r] = [body.left(), body.right()];
    let [t, b] = [body.top(), body.bottom()];
    if active {
        p.rect_filled(
            body.expand(height * 0.13),
            thickness,
            color.gamma_multiply(0.28),
        );
    }
    let fill = if dimmed { mix(BG, color, 0.54) } else { color };
    p.add(Shape::convex_polygon(
        vec![
            pos2(l, center.y),
            pos2(l + tip, t),
            pos2(r - tip, t),
            pos2(r, center.y),
            pos2(r - tip, b),
            pos2(l + tip, b),
        ],
        fill,
        Stroke::new(1., BG),
    ));
    p.hline(
        l + tip..=r - tip,
        center.y,
        Stroke::new(
            thickness * 0.28,
            mix(fill, Color32::WHITE, if active { 0.9 } else { 0.45 }),
        ),
    );
    body
}

fn mute_mark(p: &Painter, center: Pos2, height: f32, color: Color32) {
    p.text(
        center + vec2(0., height * 0.09),
        Align2::CENTER_CENTER,
        "×",
        FontId::monospace((height * 0.70).clamp(7., 20.)),
        color,
    );
}

fn markings(p: &Painter, body: Rect, height: f32, note: &Note) {
    let right = body.right();
    let y0 = body.top();
    let dark = Color32::from_rgb(19, 26, 31);
    if note.techniques.contains(&Technique::Accent) {
        let inset = height * 0.17;
        p.hline(
            body.left() + inset..=right - inset,
            y0 + height * 0.09,
            Stroke::new((height * 0.1).max(0.8), Color32::WHITE),
        );
    }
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
