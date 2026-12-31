//! Input is only opened for the tuner or a scored practice session.
use crate::{
    detection,
    library::{hint, settings_heading, settings_row},
    scoring::Score,
};
use audio::Input;
use eframe::egui::{self, Align2, FontId, Stroke, Ui, pos2, vec2};
use renderer::{ACTIVE, LINE, SOFT, TEXT};
use serde::{Deserialize, Serialize};
use song::{Arrangement, Position};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InputSettings {
    pub enabled: bool,
    device: Option<String>,
    channel: usize,
    latency_ms: u32,
}

impl Default for InputSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            device: None,
            channel: 0,
            latency_ms: 0,
        }
    }
}

struct Listener {
    input: Input,
    samples: Vec<f32>,
    pitch: Option<f32>,
    last: Option<Instant>,
}

impl Listener {
    fn open(settings: &InputSettings) -> anyhow::Result<Self> {
        Ok(Self {
            input: Input::open(settings.device.as_deref(), settings.channel)?,
            samples: vec![],
            pitch: None,
            last: None,
        })
    }

    fn sample(&mut self) -> bool {
        if self
            .last
            .is_some_and(|t| t.elapsed() < Duration::from_millis(16))
            || !self.input.read(&mut self.samples)
        {
            return false;
        }
        self.last = Some(Instant::now());
        self.pitch = detection::pitch(&self.samples, self.input.rate());
        true
    }
}

fn nearest(hz: f32) -> (String, f32) {
    let midi = 69. + 12. * (hz / 440.).log2();
    let key = midi.round() as i32;
    let name = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ][key.rem_euclid(12) as usize];
    (
        format!("{name}{}", key.div_euclid(12) - 1),
        (midi - key as f32) * 100.,
    )
}

#[derive(Default)]
pub struct Tuner {
    devices: Vec<String>,
    listener: Option<Listener>,
    error: Option<String>,
}

impl Tuner {
    pub fn refresh(&mut self) {
        self.listener = None;
        self.error = None;
        match audio::input_devices() {
            Ok(devices) => self.devices = devices,
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, settings: &mut InputSettings) {
        settings_heading(ui, "Tuner and audio input");
        let before = settings.clone();
        settings_row(ui, "Input device", 32., |ui| {
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("input-device")
                    .width(275.)
                    .truncate()
                    .selected_text(settings.device.as_deref().unwrap_or("System default input"))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut settings.device, None, "System default input");
                        for name in &self.devices {
                            ui.selectable_value(&mut settings.device, Some(name.clone()), name);
                        }
                    });
                if ui.button("Refresh inputs").clicked() {
                    self.refresh();
                }
            });
        });
        settings_row(ui, "Input channel", 32., |ui| {
            let mut channel = settings.channel.saturating_add(1);
            if ui
                .add(egui::DragValue::new(&mut channel).range(1..=256))
                .changed()
            {
                settings.channel = channel - 1;
            }
        });
        if before.device != settings.device || before.channel != settings.channel {
            self.listener = None;
            self.error = None;
        }
        settings_row(ui, "Tuner", 32., |ui| self.tuning_controls(ui, settings));
        settings_row(ui, "Practice scoring", 20., |ui| {
            ui.checkbox(&mut settings.enabled, "Score during practice");
            hint(
                ui,
                "Use headphones or a direct input to keep the song out of the microphone.",
            );
        });
        settings_row(ui, "Input delay", 32., |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::DragValue::new(&mut settings.latency_ms)
                        .range(0..=500)
                        .suffix(" ms"),
                );
                hint(ui, "Adjust scoring for your input device’s latency.");
            });
        });
    }

    fn tuning_controls(&mut self, ui: &mut Ui, settings: &InputSettings) {
        if self.listener.as_ref().is_some_and(|l| l.input.failed()) {
            self.listener = None;
            self.error = Some(
                "Audio input stopped. Reconnect your device and start listening again.".into(),
            );
        }
        ui.horizontal(|ui| {
            if self.listener.is_some() {
                if ui.button("Stop listening").clicked() {
                    self.listener = None;
                }
            } else if ui.button("Start listening").clicked() {
                self.error = None;
                match Listener::open(settings) {
                    Ok(listener) => self.listener = Some(listener),
                    Err(e) => self.error = Some(format!("{e:#}")),
                }
            }
            hint(ui, "A4 = 440 Hz");
        });
        hint(
            ui,
            "Play one string at a time to check pitch and input level.",
        );
        if let Some(message) = &self.error {
            ui.colored_label(egui::Color32::LIGHT_RED, message);
        }
        if let Some(listener) = &mut self.listener {
            listener.sample();
            ui.ctx().request_repaint_after(Duration::from_millis(32));
            gauge(ui, listener.pitch);
            let peak = listener.samples.iter().fold(0.0_f32, |p, s| p.max(s.abs()));
            ui.add(
                egui::ProgressBar::new(peak.sqrt())
                    .fill(if peak >= 0.99 {
                        egui::Color32::LIGHT_RED
                    } else {
                        ACTIVE
                    })
                    .text(if peak >= 0.99 {
                        "Clipping"
                    } else {
                        "Input level"
                    }),
            );
        }
    }
}

fn gauge(ui: &mut Ui, pitch: Option<f32>) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 156.), egui::Sense::hover());
    let p = ui.painter();
    let x = r.center().x;
    let y = r.top();
    let half = (r.width() * 0.43).min(310.);
    let at = |c: f32| pos2(x + c * half / 50., y + 116.);
    p.line_segment([at(-50.), at(50.)], Stroke::new(2., LINE));
    p.line_segment([at(-5.), at(5.)], Stroke::new(4., ACTIVE));
    for c in (-50..=50).step_by(10) {
        let v = at(c as f32);
        p.line_segment([v - vec2(0., 6.), v + vec2(0., 6.)], Stroke::new(1., SOFT));
    }
    for (c, label) in [(-50., "Flat"), (0., "In tune"), (50., "Sharp")] {
        p.text(
            at(c) + vec2(0., 22.),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(13.),
            SOFT,
        );
    }
    if let Some(hz) = pitch {
        let (note, cents) = nearest(hz);
        let color = if cents.abs() <= 5. { ACTIVE } else { TEXT };
        p.text(
            pos2(x, y + 34.),
            Align2::CENTER_CENTER,
            note,
            FontId::proportional(48.),
            color,
        );
        p.text(
            pos2(x, y + 78.),
            Align2::CENTER_CENTER,
            format!("{hz:.1} Hz    {cents:+.1} cents"),
            FontId::monospace(17.),
            TEXT,
        );
        p.circle_filled(at(cents), 7., color);
    } else {
        p.text(
            pos2(x, y + 52.),
            Align2::CENTER_CENTER,
            "Listening…",
            FontId::proportional(24.),
            SOFT,
        );
    }
}

pub struct Tracking {
    listener: anyhow::Result<Listener>,
    score: Score,
    delay: f64,
    feedback: Option<(Position, bool)>,
}

impl Tracking {
    pub fn open(settings: &InputSettings, a: &Arrangement) -> Option<Self> {
        settings.enabled.then(|| Self {
            listener: Listener::open(settings),
            score: Score::new(a),
            delay: settings.latency_ms.min(500) as f64 / 1000.,
            feedback: None,
        })
    }

    pub fn reset(&mut self, now: Position) {
        self.feedback = None;
        self.score.reset(now);
    }
    pub fn change(&mut self, a: &Arrangement, now: Position) {
        self.score = Score::new(a);
        self.reset(now);
    }

    pub fn update(&mut self, now: Position, playing: bool, ended: bool) {
        let Ok(l) = &mut self.listener else { return };
        if l.input.failed() {
            self.listener = Err(anyhow::anyhow!("Input disconnected"));
            return;
        }
        if self.feedback.is_some_and(|(at, _)| now.0 - at.0 > 0.35) {
            self.feedback = None;
        }
        if playing && l.sample() {
            let previous = (self.score.judged(), self.score.hits());
            // Timestamp the middle of the captured 100 ms window.

            self.score.update(
                Position(now.0 - self.delay - 0.05),
                &l.samples,
                l.input.rate(),
                l.pitch,
            );
            if self.score.judged() != previous.0 {
                self.feedback = Some((now, self.score.hits() > previous.1));
            }
        }
        if ended {
            self.score.finish();
        }
    }

    pub fn label(&self, ended: bool, playing: bool) -> String {
        match &self.listener {
            Err(e) => format!("Scoring unavailable · {e:#}"),
            Ok(_) if self.score.total() == 0 => "No playable notes to score".into(),
            Ok(l) => {
                let status = if ended {
                    "Final score".to_owned()
                } else if !playing {
                    "Paused".into()
                } else if let Some((_, hit)) = self.feedback {
                    if hit { "Hit".into() } else { "Miss".into() }
                } else {
                    l.pitch
                        .map(|hz| nearest(hz).0)
                        .unwrap_or_else(|| "Listening".into())
                };
                format!(
                    "{status}     Streak  {}     Hits  {} / {}     {:.1}%",
                    self.score.streak(),
                    self.score.hits(),
                    self.score.judged(),
                    self.score.percent()
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tuner_draws_detected_pitch_without_a_device() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| gauge(ui, Some(440.)));
        output.textures_delta.clear();
        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            })
            .collect();
        assert!(labels.contains(&"A4"));
        assert!(
            labels
                .iter()
                .any(|label| label.contains("440.0 Hz") && label.contains("+0.0 cents"))
        );
    }

    #[test]
    fn chromatic_pitch_and_signed_cents() {
        for (hz, name) in [
            (440., "A4"),
            (30.8677, "B0"),
            (82.4069, "E2"),
            (277.1826, "C#4"),
        ] {
            let (note, cents) = nearest(hz);
            assert_eq!(note, name);
            assert!(cents.abs() < 0.1);
        }
        for cents in [-32., 21.] {
            assert!((nearest(440. * 2f32.powf(cents / 1200.)).1 - cents).abs() < 0.01);
        }
    }
}
