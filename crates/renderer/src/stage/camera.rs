use super::{View, destination, notes};
use song::Arrangement;

// Sample the chart on an absolute grid. A cubic B-spline blends four adjacent
// samples without restarting an ease-in on every beat or needing frame history.
const STEP: f64 = 0.6;
const MIN_COLUMNS: f32 = 8.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Window {
    pub left: f32,
    pub right: f32,
}

impl Window {
    pub fn width(self) -> f32 {
        self.right - self.left
    }

    fn padded(self, limit: f32) -> Self {
        let width = (self.width() + 2.).clamp(MIN_COLUMNS, limit);
        let left = ((self.left + self.right - width) * 0.5)
            .floor()
            .clamp(0., limit - width);
        Self {
            left,
            right: left + width,
        }
    }
}

struct Sample {
    time: f64,
    gap: f64,
    range: Window,
}

impl Sample {
    fn include(&mut self, start: f64, end: f64, ahead: f64, range: Window) {
        // Each contributing sample must contain the entire live preview, even
        // when its timestamp is two steps away. Keep recent attacks briefly.
        let gap = (start - self.time - ahead - 2. * STEP)
            .max(self.time - 2. * STEP - 0.35 - end)
            .max(0.);
        // During rests use the closest event, including all members of a chord.
        if gap < self.gap {
            self.gap = gap;
            self.range = range;
        } else if gap == self.gap {
            self.range.left = self.range.left.min(range.left);
            self.range.right = self.range.right.max(range.right);
        }
    }
}

pub(super) fn window(view: &View, a: &Arrangement) -> Window {
    let tick = view.now.0 / STEP;
    let mut samples: [Sample; 4] = std::array::from_fn(|i| Sample {
        time: (tick.floor() + i as f64 - 1.) * STEP,
        gap: f64::INFINITY,
        range: Window {
            left: 0.,
            right: 1.,
        },
    });
    let ahead = f64::from(view.lookahead_seconds());
    // Include fret 24 as the usual upper bound unless the chart goes higher.
    let mut limit = 25_f32;
    for (i, anchor) in a.anchors.iter().enumerate() {
        let left = f32::from(anchor.fret);
        let right = left + f32::from(anchor.width);
        limit = limit.max(right);
        let end = a.anchors.get(i + 1).map_or(f64::INFINITY, |next| next.at.0);
        let start = if i == 0 {
            f64::NEG_INFINITY
        } else {
            anchor.at.0
        };
        for sample in &mut samples {
            sample.include(start, end, ahead, Window { left, right });
        }
    }
    for note in notes(a) {
        let start = note.at.0;
        let end = start + note.sustain.as_secs_f64();
        let target = destination(note);
        if super::open_string(note) && target == 0 {
            continue;
        }
        let range = Window {
            left: note.fret.min(target).into(),
            right: f32::from(note.fret.max(target)) + 1.,
        };
        limit = limit.max(range.right);
        for sample in &mut samples {
            sample.include(start, end, ahead, range);
        }
    }

    let t = (tick - tick.floor()) as f32;
    let u = 1. - t;
    let weights = [
        u * u * u,
        4. - 6. * t * t + 3. * t * t * t,
        4. - 6. * u * u + 3. * u * u * u,
        t * t * t,
    ];
    let ranges = samples.map(|s| s.range.padded(limit));
    // Blend offsets so a stationary camera stays pixel-stable.
    let mut result = ranges[1];
    for (range, weight) in ranges.into_iter().zip(weights) {
        result.left += (range.left - ranges[1].left) * weight / 6.;
        result.right += (range.right - ranges[1].right) * weight / 6.;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use song::{Instrument, Note, Position, StringIndex, Technique, Tuning};
    use std::time::Duration;

    fn passage() -> Arrangement {
        let note = |time, fret, duration, techniques| Note {
            at: Position(time),
            string: StringIndex(1),
            fret,
            sustain: Duration::from_secs(duration),
            techniques,
        };
        Arrangement {
            id: String::new(),
            name: String::new(),
            instrument: Instrument::Guitar,
            tuning: Tuning {
                offsets: vec![0; 6],
                capo: 0,
                cents: 0.,
            },
            notes: vec![
                note(0., 2, 7, vec![]),
                note(10., 17, 4, vec![Technique::Slide(23)]),
                note(28., 12, 1, vec![Technique::UnpitchedSlide(3)]),
            ],
            chords: vec![],
            anchors: vec![],
            handshapes: vec![],
        }
    }

    #[test]
    fn inferred_positions_follow_fretted_attacks_and_rewind() {
        use super::super::focus;
        let mut a = passage();
        a.notes[2].fret = 0;
        a.notes[2].techniques.clear();
        let positions = focus::positions(&a);
        let at = |t| {
            focus::at(
                &positions,
                Position(t),
                Window {
                    left: 0.,
                    right: 25.,
                },
            )
        };
        assert_eq!(
            at(0.),
            Window {
                left: 1.,
                right: 5.
            }
        );
        assert_eq!(
            at(10.),
            Window {
                left: 16.,
                right: 20.
            }
        );
        assert_eq!(at(28.), at(10.));
        assert_eq!(at(9.99), at(0.));
    }

    #[test]
    fn open_strings_do_not_pull_the_camera_away_from_high_frets() {
        let view = View {
            now: Position(0.),
            speed: 210.,
            inverted: false,
        };
        let mut a = passage();
        a.notes.truncate(1);
        a.notes[0].fret = 19;
        let high = window(&view, &a);
        assert!(high.left > 0.);
        let mut open = passage().notes.remove(0);
        open.string = StringIndex(2);
        open.fret = 0;
        a.notes.push(open);
        assert_eq!(window(&view, &a), high);
        a.notes[1].techniques.push(Technique::Slide(12));
        assert_eq!(window(&view, &a).left, 0.);
    }

    #[test]
    fn smooth_motion_keeps_sustains_and_slide_endpoints_in_frame() {
        let a = passage();
        for speed in [60., 210., 720.] {
            let at = |t| {
                window(
                    &View {
                        now: Position(t),
                        speed,
                        inverted: false,
                    },
                    &a,
                )
            };
            let mut last = at(-1.);
            for tick in -100..3000 {
                let t = tick as f64 / 100.;
                let w = at(t);
                assert!((last.left - w.left).abs() < 0.4 && (last.right - w.right).abs() < 0.4);
                assert!(w.width() >= MIN_COLUMNS - 0.001);
                for n in &a.notes {
                    if n.at.0 <= t + 840. / f64::from(speed)
                        && n.at.0 + n.sustain.as_secs_f64() >= t
                    {
                        for f in [n.fret, destination(n)] {
                            assert!(w.left <= f32::from(f) && w.right >= f32::from(f) + 1.);
                        }
                    }
                }
                last = w;
            }
        }
    }
}
