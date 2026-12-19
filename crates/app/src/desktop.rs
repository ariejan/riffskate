use crate::Args;
use anyhow::{Context, Result, bail, ensure};
use audio::Player;
use eframe::egui::{
    self, Align2, Color32, FontId, Key, Rect, RichText, Sense, Stroke, Ui, ViewportCommand, pos2,
    vec2,
};
use feedpak::Package;
use renderer::{ACTIVE, BG, LINE, PAD, SOFT, TEXT, View};
use song::{Instrument, Position, Song};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
};

pub fn run(args: Args) -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200., 720.])
            .with_min_inner_size([800., 500.])
            .with_fullscreen(args.fullscreen)
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "Riffskate",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            cc.egui_ctx.global_style_mut(|s| {
                s.spacing.item_spacing = vec2(12., 10.);
                s.spacing.button_padding = vec2(14., 8.);
                s.visuals.override_text_color = Some(TEXT);
                s.visuals.widgets.inactive.weak_bg_fill = LINE;
                s.visuals.selection.bg_fill = Color32::from_rgb(35, 91, 78);
            });
            let part = if args.bass {
                Some("bass")
            } else if args.lead {
                Some("lead")
            } else if args.rhythm {
                Some("rhythm")
            } else {
                None
            };
            let mut app = Desktop {
                session: None,
                loading: None,
                folder: std::env::current_dir()?,
                browse: false,
                error: String::new(),
                fullscreen: args.fullscreen,
                speed: 210.,
                inverted: false,
                offset: args.offset_ms as f64 / 1000.,
            };
            if let Some(path) = args.song {
                app.load(path, part, args.stem, &cc.egui_ctx)
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("starting Riffskate: {e}"))
}
struct Session {
    song: Song,
    player: Player,
    selected: usize,
}
impl Session {
    fn open(path: PathBuf, part: Option<&str>, stems: &[String]) -> Result<Self> {
        let mut pkg = Package::open(&path)?;
        ensure!(
            !pkg.song.arrangements.is_empty(),
            "No guitar or bass tablature in this package"
        );
        let selected = match part {
            None => 0,
            Some(part) => pkg
                .song
                .arrangements
                .iter()
                .position(|a| match part {
                    "bass" => a.instrument == Instrument::Bass,
                    _ => {
                        a.instrument == Instrument::Guitar
                            && [&a.id, &a.name]
                                .iter()
                                .any(|s| s.to_lowercase().contains(part))
                    }
                })
                .with_context(|| format!("No {part} arrangement in this package"))?,
        };
        pkg.select_stems(stems)?;
        let selected_stems: Vec<_> = pkg
            .song
            .stems
            .iter()
            .enumerate()
            .filter(|(_, s)| s.enabled)
            .map(|(i, _)| i)
            .collect();
        let player = Player::open(selected_stems.into_iter().map(|i| pkg.audio(i)))?;
        Ok(Self {
            song: pkg.song,
            player,
            selected,
        })
    }
}
struct Desktop {
    session: Option<Session>,
    loading: Option<Receiver<Result<Session>>>,
    folder: PathBuf,
    browse: bool,
    error: String,
    fullscreen: bool,
    speed: f32,
    inverted: bool,
    offset: f64,
}
impl Desktop {
    fn load(
        &mut self,
        path: PathBuf,
        part: Option<&'static str>,
        stems: Vec<String>,
        ctx: &egui::Context,
    ) {
        self.error.clear();
        self.session = None;
        self.browse = false;
        let (tx, rx) = mpsc::channel();
        self.loading = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = Session::open(path, part, &stems);
            if tx.send(result).is_ok() {
                ctx.request_repaint()
            }
        });
    }
    fn poll(&mut self) -> Result<()> {
        if let Some(rx) = &self.loading {
            let res = match rx.try_recv() {
                Err(TryRecvError::Empty) => return Ok(()),
                Err(TryRecvError::Disconnected) => {
                    self.loading = None;
                    bail!("Song loader stopped unexpectedly")
                }
                Ok(res) => res,
            };
            self.loading = None;
            self.session = Some(res?);
        }
        if self.session.as_ref().is_some_and(|s| s.player.failed()) {
            self.session = None;
            bail!("Audio output failed. Check the default device and reopen the song.")
        }
        Ok(())
    }
    fn controls(&mut self, ctx: &egui::Context) {
        let key = |k| ctx.input(|i| i.key_pressed(k));
        if key(Key::F) || (key(Key::Escape) && self.fullscreen) {
            self.fullscreen = !self.fullscreen;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen));
        } else if key(Key::Escape) {
            self.session = None;
            self.loading = None;
            self.browse = false;
            self.error.clear();
        }
        let Some(s) = &mut self.session else { return };
        let p = &mut s.player;
        if key(Key::Space) {
            p.toggle()
        }
        if key(Key::Home) {
            p.seek(Position(0.))
        }
        let delta = ctx.input(|i| seek_delta(&i.events));
        if delta != 0. {
            p.seek(Position(p.position().0 + delta))
        }
        if key(Key::ArrowUp) {
            p.set_volume(p.volume() + 5)
        }
        if key(Key::ArrowDown) {
            p.set_volume(p.volume().saturating_sub(5))
        }
        if key(Key::Plus) || key(Key::Equals) {
            self.speed = (self.speed + 30.).min(720.)
        }
        if key(Key::Minus) {
            self.speed = (self.speed - 30.).max(60.)
        }
        if key(Key::I) {
            self.inverted = !self.inverted
        }
    }
    fn welcome(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * if self.browse { 0.06 } else { 0.29 });
            ui.label(RichText::new("Riffskate").size(46.).color(TEXT).strong());
            ui.label(
                RichText::new("Drop a Feedpak, Sloppak or unpacked folder here")
                    .size(17.)
                    .color(SOFT),
            );
            ui.add_space(12.);
            if self.loading.is_some() {
                ui.spinner();
                ui.label("Preparing audio…");
                return;
            }
            if !self.error.is_empty() {
                ui.colored_label(Color32::LIGHT_RED, &self.error);
            }
            if !self.browse {
                if ui
                    .add(
                        egui::Button::new(RichText::new("Open song").color(BG).size(18.))
                            .fill(ACTIVE)
                            .min_size(vec2(165., 44.)),
                    )
                    .clicked()
                {
                    self.browse = true;
                }
                return;
            }
            ui.set_max_width(580.);
            ui.label(self.folder.display().to_string());
            if ui.button("Parent folder").clicked() {
                self.folder.pop();
            }
            let mut entries = vec![];
            match self.folder.read_dir() {
                Ok(iter) => {
                    for entry in iter {
                        match entry {
                            Ok(e) => {
                                let p = e.path();
                                if p.is_dir()
                                    || p.extension().is_some_and(|x| {
                                        x.eq_ignore_ascii_case("feedpak")
                                            || x.eq_ignore_ascii_case("sloppak")
                                    })
                                {
                                    entries.push(p)
                                }
                            }
                            Err(e) => self.error = e.to_string(),
                        }
                    }
                }
                Err(e) => self.error = e.to_string(),
            }
            entries.sort();
            egui::ScrollArea::vertical().show(ui, |ui| {
                for p in entries {
                    let dir = p.is_dir() && !p.join("manifest.yaml").is_file();
                    let name = p.file_name().unwrap_or_default().to_string_lossy();
                    let label = if dir {
                        format!("{name}/")
                    } else {
                        name.to_string()
                    };
                    if ui
                        .selectable_label(
                            false,
                            RichText::new(label)
                                .size(17.)
                                .color(if dir { SOFT } else { ACTIVE }),
                        )
                        .clicked()
                    {
                        if dir {
                            self.folder = p
                        } else {
                            self.load(p, None, vec![], ui.ctx())
                        }
                        break;
                    }
                }
            });
        });
    }
}
impl eframe::App for Desktop {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Err(e) = self.poll() {
            self.error = format!("{e:#}");
            eprintln!("{}", self.error)
        }
        self.controls(&ctx);
        if self.loading.is_none()
            && let Some(p) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned()))
        {
            self.load(p, None, vec![], &ctx)
        }
        ui.painter().rect_filled(ui.max_rect(), 0, BG);
        if let Some(s) = &mut self.session {
            let view = View {
                now: Position(s.player.position().0 + self.offset),
                speed: self.speed,
                inverted: self.inverted,
            };
            practice(ui, s, view);
            if s.player.playing() {
                ctx.request_repaint()
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(250))
            }
        } else {
            self.welcome(ui)
        }
    }
}
fn clock(t: f64) -> String {
    let t = t as u64;
    format!("{}:{:02}", t / 60, t % 60)
}
fn practice(ui: &mut Ui, s: &mut Session, v: View) {
    let r = ui.max_rect();
    let left = r.left() + PAD;
    let right = r.right() - PAD;
    let p = ui.painter().clone();
    let title = p.with_clip_rect(Rect::from_min_max(r.min, pos2(right - 330., r.top() + 92.)));
    title.text(
        pos2(left, 23.),
        Align2::LEFT_TOP,
        &s.song.metadata.title,
        FontId::proportional(27.),
        TEXT,
    );
    title.text(
        pos2(left, 58.),
        Align2::LEFT_TOP,
        &s.song.metadata.artist,
        FontId::proportional(17.),
        SOFT,
    );
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(Rect::from_min_size(
            pos2(right - 290., 18.),
            vec2(290., 42.),
        )),
        |ui| {
            egui::ComboBox::from_id_salt("part")
                .width(290.)
                .selected_text(RichText::new(&s.song.arrangements[s.selected].name).size(17.))
                .show_ui(ui, |ui| {
                    for (i, a) in s.song.arrangements.iter().enumerate() {
                        ui.selectable_value(&mut s.selected, i, &a.name);
                    }
                });
        },
    );
    let a = &s.song.arrangements[s.selected];
    let t = &a.tuning;
    let mut tuning = format!(
        "{:?}   ·   {}",
        a.instrument,
        t.labels(a.instrument).join(" ")
    );
    if t.capo != 0 {
        tuning += &format!("   capo {}", t.capo)
    }
    if t.cents != 0. {
        tuning += &format!("   {}¢", t.cents)
    }
    p.text(
        pos2(right, 62.),
        Align2::RIGHT_TOP,
        tuning,
        FontId::monospace(14.),
        SOFT,
    );
    p.hline(left..=right, 96., Stroke::new(1., LINE));
    let bar = r.bottom() - 88.;
    v.paint(
        &p,
        Rect::from_min_max(pos2(r.left(), 108.), pos2(r.right(), bar - 10.)),
        &s.song,
        a,
    );
    let player = &mut s.player;
    let progress = player.position().0 / player.duration();
    let x = left + (right - left) * progress as f32;
    p.hline(left..=right, bar, Stroke::new(4., LINE));
    p.hline(left..=x, bar, Stroke::new(4., ACTIVE));
    p.circle_filled(pos2(x, bar), 6., ACTIVE);
    let seek = ui.interact(
        Rect::from_center_size(pos2(r.center().x, bar), vec2(right - left, 24.)),
        ui.scope_id().with("seek"),
        Sense::click_and_drag(),
    );
    if let Some(at) = seek.interact_pointer_pos() {
        player.seek(Position(
            ((at.x - left) / (right - left)) as f64 * player.duration(),
        ))
    }
    let y = bar + 43.;
    let playing = player.playing();
    let button = Rect::from_center_size(pos2(left + 51., y), vec2(102., 38.));
    if ui
        .put(
            button,
            egui::Button::new(
                RichText::new(if playing { "    Pause" } else { "    Play" })
                    .color(BG)
                    .size(16.),
            )
            .fill(ACTIVE),
        )
        .clicked()
    {
        player.toggle()
    }
    let icon = pos2(left + 23., y);
    if playing {
        for x in [-3., 3.] {
            p.rect_filled(
                Rect::from_center_size(icon + vec2(x, 0.), vec2(3., 13.)),
                0,
                BG,
            );
        }
    } else {
        p.add(egui::Shape::convex_polygon(
            vec![
                icon + vec2(-4., -7.),
                icon + vec2(7., 0.),
                icon + vec2(-4., 7.),
            ],
            BG,
            Stroke::NONE,
        ));
    }
    p.text(
        pos2(left + 126., y),
        Align2::LEFT_CENTER,
        format!(
            "{} / {}",
            clock(player.position().0),
            clock(player.duration())
        ),
        FontId::monospace(16.),
        TEXT,
    );
    p.text(
        pos2(right, y),
        Align2::RIGHT_CENTER,
        format!(
            "Scroll  −/+  {:.0} px/s     Volume  {}%     F  Fullscreen",
            v.speed,
            player.volume()
        ),
        FontId::proportional(15.),
        SOFT,
    );
}

fn seek_delta(events: &[egui::Event]) -> f64 {
    events
        .iter()
        .map(|event| {
            let egui::Event::Key {
                key,
                modifiers,
                pressed: true,
                ..
            } = event
            else {
                return 0.;
            };
            let amount = if modifiers.shift { 30. } else { 5. };
            match key {
                Key::ArrowLeft => -amount,
                Key::ArrowRight => amount,
                _ => 0.,
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shift_is_evaluated_at_key_down() {
        let right = |shift| egui::Event::Key {
            key: Key::ArrowRight,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                shift,
                ..Default::default()
            },
        };
        assert_eq!(seek_delta(&[right(false), right(true)]), 35.);
    }
    #[test]
    #[ignore = "requires an audio output device"]
    fn bass_playback() -> Result<()> {
        let mut session = Session::open(
            "../../docs/reference/examples/extended.feedpak".into(),
            Some("bass"),
            &[],
        )?;
        assert_eq!(
            session.song.arrangements[session.selected].instrument,
            Instrument::Bass
        );
        let p = &mut session.player;
        p.toggle();
        let start = std::time::Instant::now();
        while p.position().0 < 0.05 && start.elapsed().as_secs() < 3 {
            std::thread::sleep(std::time::Duration::from_millis(5))
        }
        assert!(p.position().0 >= 0.05 && !p.failed());
        if p.playing() {
            p.toggle()
        }
        let frozen = p.position();
        std::thread::sleep(std::time::Duration::from_millis(80));
        assert_eq!(p.position(), frozen);
        p.seek(Position(1.));
        assert_eq!(p.position(), Position(1.));
        p.seek(Position(0.));
        assert_eq!(p.position(), Position(0.));
        Ok(())
    }
}
