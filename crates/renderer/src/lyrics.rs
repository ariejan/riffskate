use crate::{ACTIVE, SOFT, TEXT};
use egui::{FontId, Painter, Rect, Stroke, TextFormat, text::LayoutJob};
use song::{Position, Syllable};

#[derive(Default)]
pub struct Lyrics {
    lines: Vec<Vec<Syllable>>,
}

fn end(s: &Syllable) -> f64 {
    s.at.0 + s.duration.as_secs_f64()
}

impl Lyrics {
    /// Group once so the words stay in place as the highlight moves.
    pub fn new(track: Vec<Syllable>) -> Self {
        let mut lines = Vec::new();
        let mut line = Vec::new();
        let mut length = 0;
        for s in track {
            let chars = s.text.chars().count();
            if line.last().is_some_and(|prev: &Syllable| {
                prev.ends_line
                    || s.at.0 - end(prev) >= 1.2
                    || (!prev.joins_next && length + chars > 48)
            }) {
                lines.push(std::mem::take(&mut line));
                length = 0;
            }
            length += chars + usize::from(!s.joins_next);
            line.push(s);
        }
        if !line.is_empty() {
            lines.push(line);
        }
        Self { lines }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    fn visible(&self, now: Position) -> Option<&[Syllable]> {
        let index = self.lines.partition_point(|line| line[0].at <= now);
        let previous = index.checked_sub(1).map(|i| self.lines[i].as_slice());
        let finish = previous.and_then(|line| line.last()).map(end);
        if finish.is_some_and(|t| now.0 < t) {
            return previous;
        }
        if let Some(next) = self.lines.get(index)
            && next[0].at.0 - now.0 <= 0.8
        {
            return Some(next);
        }
        previous.filter(|_| finish.is_some_and(|t| now.0 < t + 0.35))
    }

    pub(crate) fn paint(&self, p: &Painter, area: Rect, now: Position) {
        let Some(line) = self.visible(now) else {
            return;
        };
        let mut job = layout(line, now);
        let mut galley = p.layout_job(job.clone());
        let width = area.width() - 32.;
        if galley.size().x > width {
            for section in &mut job.sections {
                section.format.font_id.size *= width / galley.size().x;
            }
            galley = p.layout_job(job);
        }
        p.with_clip_rect(area)
            .galley(area.center() - galley.size() / 2., galley, TEXT);
    }
}

fn layout(line: &[Syllable], now: Position) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut space = false;
    for s in line {
        let mut format = TextFormat {
            font_id: FontId::proportional(23.),
            color: TEXT,
            ..Default::default()
        };
        if space {
            job.append(" ", 0., format.clone());
        }
        if now.0 >= end(s) {
            format.color = SOFT;
        } else if now >= s.at {
            format.color = ACTIVE;
            format.underline = Stroke::new(1.5, ACTIVE);
        }
        job.append(&s.text, 0., format);
        space = !s.joins_next;
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn cue(at: f64, text: &str) -> Syllable {
        Syllable {
            at: Position(at),
            text: text.into(),
            duration: Duration::from_millis(500),
            joins_next: false,
            ends_line: false,
        }
    }

    #[test]
    fn follows_absolute_time_in_both_directions() {
        let lyrics = Lyrics::new(vec![
            Syllable {
                joins_next: true,
                ..cue(2., "Po")
            },
            cue(2.5, "lar"),
            Syllable {
                ends_line: true,
                ..cue(3., "glass")
            },
            cue(3.6, "Sky"),
            cue(8., "Ice"),
        ]);
        let at = |t| {
            lyrics
                .visible(Position(t))
                .map(|line| layout(line, Position(t)))
        };
        assert!(at(1.).is_none());
        assert_eq!(at(1.5).unwrap().text, "Polar glass");
        assert_eq!(at(3.49).unwrap().text, "Polar glass");
        assert_eq!(at(3.5).unwrap().text, "Sky");
        assert!(at(5.).is_none());
        assert_eq!(at(8.).unwrap().text, "Ice");
        assert!(at(9.).is_none());
        let job = at(2.5).unwrap();
        assert_eq!(job.text, "Polar glass");
        assert_eq!(job.sections[0].format.color, SOFT);
        assert_eq!(job.sections[1].format.color, ACTIVE);
        assert_eq!(job.sections.last().unwrap().format.color, TEXT);
    }
}
