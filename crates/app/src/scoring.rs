//! Practice judgments against the absolute chart position.
use song::{Arrangement, Note, Position, Technique};

const TIMING_WINDOW: f64 = 0.15;
const SILENCE_RMS: f32 = 0.01;

struct Event {
    at: f64,
    targets: Vec<f32>,
}

/// A session's note and chord accuracy. Each chord counts as one event.
pub struct Score {
    events: Vec<Event>,
    first: usize,
    total: usize,
    judged: usize,
    hits: usize,
    streak: usize,
    last_hit: Option<usize>,
    last_hit_time: f64,
    last_rms: f32,
    release_frames: u8,
    released: bool,
}

fn pitched(note: &Note) -> bool {
    !note
        .techniques
        .iter()
        .any(|technique| matches!(technique, Technique::Mute | Technique::HandMute))
}

impl Score {
    pub fn new(arrangement: &Arrangement) -> Self {
        let tuning = &arrangement.tuning;
        let instrument = arrangement.instrument;
        let mut events = Vec::with_capacity(arrangement.notes.len() + arrangement.chords.len());
        for note in &arrangement.notes {
            if !pitched(note) {
                continue;
            }
            if let Some(hz) = tuning.frequency(instrument, note.string, note.fret) {
                events.push(Event {
                    at: note.at.0,
                    targets: vec![hz],
                });
            }
        }
        for chord in &arrangement.chords {
            let targets: Option<Vec<_>> = chord
                .notes
                .iter()
                .filter(|note| pitched(note))
                .map(|note| tuning.frequency(instrument, note.string, note.fret))
                .collect();
            let mut targets = targets.unwrap_or_default();
            targets.sort_by(f32::total_cmp);
            targets.dedup();
            if targets.is_empty() {
                continue;
            }
            events.push(Event {
                at: chord.at.0,
                targets,
            });
        }
        events.sort_by(|a, b| a.at.total_cmp(&b.at));
        let total = events.len();
        Self {
            events,
            first: 0,
            total,
            judged: 0,
            hits: 0,
            streak: 0,
            last_hit: None,
            last_hit_time: f64::NEG_INFINITY,
            last_rms: 0.0,
            release_frames: 0,
            released: false,
        }
    }

    /// Judge the latest input window at an already adjusted absolute chart position.
    pub fn update(&mut self, now: Position, samples: &[f32], rate: u32, pitch: Option<f32>) {
        if !now.0.is_finite() {
            return;
        }
        self.observe_release(now, samples, rate, pitch);

        let expired = self.events[self.first..].partition_point(|e| e.at + TIMING_WINDOW < now.0);
        self.miss_until(self.first + expired);

        let mut candidate = self.first;
        while candidate < self.events.len() && self.events[candidate].at <= now.0 + TIMING_WINDOW {
            let event = &self.events[candidate];
            let held_repeat = self.last_hit.is_some_and(|previous| {
                !self.released && self.events[previous].targets == event.targets
            });
            if !held_repeat && crate::detection::matches(samples, rate, &event.targets, pitch) {
                self.miss_until(candidate);
                self.first = candidate + 1;
                self.judged += 1;
                self.hits += 1;
                self.streak += 1;
                self.last_hit = Some(candidate);
                self.last_hit_time = now.0;
                self.release_frames = 0;
                self.released = false;
                break;
            }
            candidate += 1;
        }
    }

    /// Mark every still eligible event as missed at playback end.
    pub fn finish(&mut self) {
        self.miss_until(self.events.len());
    }

    /// Start a fresh session at a seek position; earlier events are excluded.
    pub fn reset(&mut self, now: Position) {
        self.first = if now.0.is_finite() {
            self.events
                .partition_point(|event| event.at < now.0 - TIMING_WINDOW)
        } else {
            0
        };
        self.total = self.events.len() - self.first;
        self.judged = 0;
        self.hits = 0;
        self.streak = 0;
        self.last_hit = None;
        self.last_hit_time = f64::NEG_INFINITY;
        self.last_rms = 0.0;
        self.release_frames = 0;
        self.released = false;
    }

    pub fn streak(&self) -> usize {
        self.streak
    }

    pub fn hits(&self) -> usize {
        self.hits
    }

    pub fn judged(&self) -> usize {
        self.judged
    }

    pub fn total(&self) -> usize {
        self.total
    }

    /// Accuracy among events judged so far, as a percentage from 0 to 100.
    pub fn percent(&self) -> f64 {
        if self.judged == 0 {
            0.0
        } else {
            100.0 * self.hits as f64 / self.judged as f64
        }
    }

    fn miss_until(&mut self, end: usize) {
        if end > self.first {
            self.judged += end - self.first;
            self.first = end;
            self.streak = 0;
        }
    }

    fn observe_release(&mut self, now: Position, samples: &[f32], rate: u32, pitch: Option<f32>) {
        let rms = if samples.is_empty() {
            0.0
        } else {
            (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32)
                .sqrt()
        };
        let reattack = now.0 - self.last_hit_time >= 0.08
            && rms > self.last_rms * 1.45
            && rms - self.last_rms > 0.04;
        self.last_rms = rms;
        let Some(last) = self.last_hit else {
            return;
        };
        if self.released {
            return;
        }
        let silent = pitch.is_none() && rms < SILENCE_RMS;
        let departed = self.events[last].targets.len() == 1
            && !crate::detection::matches(samples, rate, &self.events[last].targets, pitch);
        if silent || reattack {
            self.release_frames = 2;
        } else if departed {
            self.release_frames = self.release_frames.saturating_add(1);
        } else {
            self.release_frames = 0;
        }
        if self.release_frames >= 2 {
            self.released = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use song::{Chord, Instrument, Note, StringIndex, Tuning};
    use std::time::Duration;

    fn note(at: f64, string: u8, fret: u8) -> Note {
        Note {
            at: Position(at),
            string: StringIndex(string),
            fret,
            sustain: Duration::ZERO,
            techniques: vec![],
        }
    }

    fn arrangement() -> Arrangement {
        Arrangement {
            id: String::new(),
            name: String::new(),
            instrument: Instrument::Guitar,
            tuning: Tuning {
                offsets: vec![0; 6],
                capo: 0,
                cents: 0.0,
            },
            notes: vec![note(1.0, 0, 0), note(2.0, 0, 0), note(3.0, 1, 0)],
            chords: vec![Chord {
                at: Position(4.0),
                template: None,
                name: None,
                notes: vec![note(4.0, 0, 0), note(4.0, 1, 0)],
            }],
            anchors: vec![],
            handshapes: vec![],
        }
    }

    fn tone(hz: f32) -> Vec<f32> {
        (0..4800)
            .map(|n| (std::f32::consts::TAU * hz * n as f32 / 48_000.0).sin() * 0.5)
            .collect()
    }

    #[test]
    fn held_note_cannot_hit_repeated_event_and_misses_break_streak() {
        let mut score = Score::new(&arrangement());
        let e = tone(82.4069);
        score.update(Position(1.0), &e, 48_000, Some(82.4069));
        assert_eq!((score.hits(), score.streak()), (1, 1));
        score.update(Position(2.0), &e, 48_000, Some(82.4069));
        assert_eq!(score.hits(), 1);
        score.update(Position(2.2), &e, 48_000, Some(82.4069));
        assert_eq!((score.judged(), score.streak()), (2, 0));
        score.finish();
        assert_eq!(
            (score.judged(), score.total(), score.percent()),
            (4, 4, 25.0)
        );
    }

    #[test]
    fn silence_rearms_and_seek_excludes_past_events() {
        let mut score = Score::new(&arrangement());
        let e = tone(82.4069);
        score.update(Position(1.0), &e, 48_000, Some(82.4069));
        score.update(Position(1.5), &[0.0; 4800], 48_000, None);
        score.update(Position(2.0), &e, 48_000, Some(82.4069));
        assert_eq!(score.hits(), 2);
        score.reset(Position(3.0));
        assert_eq!((score.total(), score.judged(), score.hits()), (2, 0, 0));
    }

    #[test]
    fn new_attack_rearms_without_full_silence() {
        let mut score = Score::new(&arrangement());
        let quiet: Vec<_> = tone(82.4069)
            .into_iter()
            .map(|sample| sample * 0.3)
            .collect();
        let loud = tone(82.4069);
        score.update(Position(1.0), &quiet, 48_000, Some(82.4069));
        score.update(Position(2.0), &loud, 48_000, Some(82.4069));
        assert_eq!((score.hits(), score.streak()), (2, 2));
    }

    #[test]
    fn a_later_hit_settles_earlier_event_before_counting_streak() {
        let mut arrangement = arrangement();
        arrangement.notes = vec![note(1.0, 0, 0), note(1.1, 1, 0)];
        arrangement.chords.clear();
        let mut score = Score::new(&arrangement);
        score.update(Position(1.1), &tone(110.0), 48_000, Some(110.0));
        assert_eq!((score.judged(), score.hits(), score.streak()), (2, 1, 1));
    }

    #[test]
    fn mutes_and_empty_chords_are_not_scoring_goals() {
        let mut arrangement = arrangement();
        arrangement.notes[0].techniques.push(Technique::Mute);
        arrangement.chords[0].notes[0]
            .techniques
            .push(Technique::HandMute);
        let score = Score::new(&arrangement);
        assert_eq!(score.total(), 3);
        assert_eq!(score.events[2].targets.len(), 1);
        arrangement.chords[0].notes[1]
            .techniques
            .push(Technique::Mute);
        assert_eq!(Score::new(&arrangement).total(), 2);
    }
}
