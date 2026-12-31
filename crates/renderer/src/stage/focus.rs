//! Hand positions on the same absolute timeline as the notes.
use super::{camera::Window, notes};
use song::{Anchor, Arrangement, Position};
use std::borrow::Cow;

pub(super) fn positions(a: &Arrangement) -> Cow<'_, [Anchor]> {
    if !a.anchors.is_empty() {
        return Cow::Borrowed(&a.anchors);
    }

    // Keep a position until a fretted attack requires a shift. Group simultaneous
    // attacks first so a chord's string order cannot affect the chosen position.
    let mut hits: Vec<_> = notes(a).filter(|n| n.fret > 0).collect();
    hits.sort_unstable_by(|a, b| a.at.0.total_cmp(&b.at.0));
    let mut result = Vec::new();
    let mut first = 1;
    for group in hits.chunk_by(|a, b| a.at == b.at) {
        let (lo, hi) = group
            .iter()
            .fold((u8::MAX, 0), |(lo, hi), n| (lo.min(n.fret), hi.max(n.fret)));
        if result.is_empty() || lo < first || hi.saturating_sub(first) >= 4 {
            first = lo
                .saturating_sub(1)
                .max(hi.saturating_sub(3))
                .max(1)
                .min(lo);
            result.push(Anchor {
                at: group[0].at,
                fret: first,
                width: 4,
            });
        }
    }
    Cow::Owned(result)
}

pub(super) fn at(positions: &[Anchor], time: Position, camera: Window) -> Window {
    let index = positions.partition_point(|a| a.at <= time);
    let (first, width) = positions
        .get(index.saturating_sub(1))
        .map_or((1., 4.), |a| (f32::from(a.fret), f32::from(a.width)));
    // Keep complete columns visible even while the camera is panning.
    let min = camera.left.ceil().max(1.);
    let width = width.clamp(1., camera.right.floor() - min);
    let left = first.clamp(min, camera.right.floor() - width);
    Window {
        left,
        right: left + width,
    }
}
