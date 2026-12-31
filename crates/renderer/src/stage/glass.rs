//! Polar Glass scenery and lighting. All scenery is fixed in viewport space.
use egui::{Color32 as Color, Mesh, Painter, Pos2, Rect, Stroke, pos2};

const ICE: Color = Color::from_rgb(116, 255, 235);

/// Connect pairs of vertices into a continuous strip, interpolating their colours.
fn strip(p: &Painter, pairs: impl Iterator<Item = [(Pos2, Color); 2]>) {
    let mut mesh = Mesh::default();
    for pair in pairs {
        let i = mesh.vertices.len() as u32;
        for (point, color) in pair {
            mesh.colored_vertex(point, color);
        }
        if i >= 2 {
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i, i - 1, i + 1);
        }
    }
    p.add(mesh);
}

pub(super) fn gradient(p: &Painter, top: [Pos2; 2], bottom: [Pos2; 2], a: Color, b: Color) {
    strip(p, (0..2).map(|i| [(top[i], a), (bottom[i], b)]));
}

pub(super) fn backdrop(p: &Painter, r: Rect) {
    let point = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    gradient(
        p,
        [r.left_top(), r.right_top()],
        [r.left_bottom(), r.right_bottom()],
        Color::from_rgb(5, 14, 32),
        Color::from_rgb(24, 78, 100),
    );

    // Repeatable stars and uneven ridge edges without frame-dependent randomness.
    let mut seed = 381_u64;
    let mut noise = || {
        seed = seed * 16807 % 2147483647;
        seed as f32 / 2147483647.
    };
    for _ in 0..110 {
        let center = point(noise(), noise() * 0.32);
        p.circle_filled(center, 0.3 + noise() * 0.8, Color::from_white_alpha(95));
    }
    for layer in 0..2 {
        strip(
            p,
            (0..=160).map(|i| {
                let x = i as f32 / 160.;
                let y = 0.18 + 0.065 * (x * 7.).sin() + 0.04 * (x * 19.).cos();
                let strength = 0.55 + 0.45 * (x * 13.).cos();
                let color = Color::from_rgba_unmultiplied(51, 235, 208, (strength * 86.) as u8);
                let edge = if layer == 0 { y - 0.31 } else { y + 0.07 };
                [(point(x, edge), Color::TRANSPARENT), (point(x, y), color)]
            }),
        );
    }
    for (layer, color) in [
        Color::from_rgb(31, 63, 86),
        Color::from_rgb(19, 46, 70),
        Color::from_rgb(14, 35, 55),
        Color::from_rgb(8, 20, 39),
    ]
    .into_iter()
    .enumerate()
    {
        let j = layer as f32;
        strip(
            p,
            (0..=240).map(|i| {
                let x = i as f32 / 240.;
                let y = 0.25 + 0.08 * j - 0.24 * (x - 0.5).abs()
                    + 0.04 * (x * 13. + j).cos()
                    + 0.025 * (x * 28. + j).sin()
                    + 0.009 * (x * 107.).sin()
                    + 0.014 * noise();
                [(point(x, y), color), (point(x, 1.), color)]
            }),
        );
    }
}

pub(super) fn light(p: &Painter, line: [Pos2; 2], core: Color) {
    for (width, alpha) in [(13., 0.06), (7., 0.15), (3.5, 0.42)] {
        p.line_segment(line, Stroke::new(width, ICE.gamma_multiply(alpha)));
    }
    p.line_segment(line, Stroke::new(2., core));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scenery_is_static_across_repaints() {
        let ctx = egui::Context::default();
        let r = Rect::from_min_max(pos2(30., 45.), pos2(1050., 640.));
        let paint = || {
            let mut output = ctx.run_ui(Default::default(), |ui| backdrop(ui.painter(), r));
            output.textures_delta.clear();
            output.shapes
        };
        let first = paint();
        assert!(!first.is_empty());
        assert_eq!(first, paint());
    }
}
