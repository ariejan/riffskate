use crate::{
    Args,
    awake::Awake,
    library::Library,
    preferences::{Role, ViewMode, select_part},
    tuner::{InputSettings, Tracking},
};
use anyhow::{Context, Result, bail, ensure};
use audio::Player;
use eframe::egui::{
    self, Align2, Color32, FontId, Key, Rect, RichText, Sense, Stroke, Ui, ViewportCommand, pos2,
    vec2,
};
use feedpak::Package;
use renderer::{ACTIVE, BG, LINE, Lyrics, PAD, SOFT, TEXT, View};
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
                library: Library::new(),
                error: String::new(),
                fullscreen: args.fullscreen,
                speed: 210.,
                offset: args.offset_ms as f64 / 1000.,
            };
            if let Some(path) = args.song {
                app.load(
                    path,
                    part.map_or(Choice::Automatic, Choice::Role),
                    args.stem,
                    &cc.egui_ctx,
                )
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("starting Riffskate: {e}"))
}
enum Choice {
    Role(&'static str),
    Arrangement(String),
    Preferred(Option<String>, Option<Role>),
    Automatic,
}

struct Session {
    path: PathBuf,
    song: Song,
    lyrics: Lyrics,
    show_lyrics: bool,
    player: Player,
    awake: Awake,
    selected: usize,
    tracking: Option<Tracking>,
}
impl Session {
    fn seek(&mut self, to: Position) {
        self.player.seek(to);
        if let Some(tracking) = &mut self.tracking {
            tracking.reset(self.player.position());
        }
    }

    fn toggle(&mut self) {
        if self.player.position().0 >= self.player.duration() {
            self.seek(Position(0.));
        }
        self.player.toggle();
    }

    fn open(
        path: PathBuf,
        part: Choice,
        stems: &[String],
        settings: &InputSettings,
    ) -> Result<Self> {
        let mut pkg = Package::open(&path)?;
        ensure!(
            !pkg.song.arrangements.is_empty(),
            "No guitar or bass tablature in this package"
        );
        let selected = match part {
            Choice::Automatic => 0,
            Choice::Preferred(saved, role) => select_part(
                pkg.song
                    .arrangements
                    .iter()
                    .map(|a| (a.id.as_str(), a.name.as_str(), a.instrument)),
                saved.as_deref(),
                role,
            ),
            Choice::Arrangement(id) => pkg
                .song
                .arrangements
                .iter()
                .position(|a| a.id == id)
                .with_context(|| {
                    format!("Arrangement {id} is no longer available. Refresh the library.")
                })?,
            Choice::Role(part) => pkg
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
        let lyrics = Lyrics::new(pkg.lyrics().unwrap_or_else(|err| {
            eprintln!("Skipping lyrics: {err:#}");
            Vec::new()
        }));
        let player = Player::open(selected_stems.into_iter().map(|i| pkg.audio(i)))?;
        let tracking = Tracking::open(settings, &pkg.song.arrangements[selected]);
        Ok(Self {
            tracking,
            path,
            song: pkg.song,
            lyrics,
            show_lyrics: true,
            player,
            awake: Awake::default(),
            selected,
        })
    }
}
// Start only on the UI thread so a cancelled or superseded load stays silent.
fn poll_and_start<T>(
    loading: &mut Option<Receiver<Result<T>>>,
    start: impl FnOnce(&mut T),
) -> Result<Option<T>> {
    let Some(rx) = loading else { return Ok(None) };
    let result = match rx.try_recv() {
        Err(TryRecvError::Empty) => return Ok(None),
        Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("Song loader stopped unexpectedly")),
        Ok(result) => result,
    };
    *loading = None;
    let mut session = result?;
    start(&mut session);
    Ok(Some(session))
}

struct Desktop {
    session: Option<Session>,
    loading: Option<Receiver<Result<Session>>>,
    library: Library,
    error: String,
    fullscreen: bool,
    speed: f32,
    offset: f64,
}
impl Desktop {
    fn load(&mut self, path: PathBuf, part: Choice, stems: Vec<String>, ctx: &egui::Context) {
        let path = std::path::absolute(&path).unwrap_or(path);
        let part = match part {
            Choice::Automatic => Choice::Preferred(
                self.library.remembered(&path),
                self.library.preferred_role(),
            ),
            other => other,
        };
        self.error.clear();
        self.session = None;
        self.library.show_songs();
        let (tx, rx) = mpsc::channel();
        self.loading = Some(rx);
        let ctx = ctx.clone();
        let settings = self.library.input_settings();
        std::thread::spawn(move || {
            let result = Session::open(path, part, &stems, &settings);
            if tx.send(result).is_ok() {
                ctx.request_repaint()
            }
        });
    }
    fn poll(&mut self) -> Result<()> {
        if let Some(session) = poll_and_start(&mut self.loading, Session::toggle)? {
            self.session = Some(session);
        }
        if self.session.as_ref().is_some_and(|s| s.player.failed()) {
            self.session = None;
            bail!("Audio output failed. Check the default device and reopen the song.")
        }
        Ok(())
    }
    fn controls(&mut self, ctx: &egui::Context) {
        let key = |k| ctx.input(|i| i.key_pressed(k));
        if (key(Key::F) && !ctx.egui_wants_keyboard_input())
            || (key(Key::Escape) && self.fullscreen)
        {
            self.fullscreen = !self.fullscreen;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen));
        } else if key(Key::Escape) {
            self.session = None;
            self.loading = None;
            self.library.back();
            self.error.clear();
        }
        let Some(s) = &mut self.session else { return };
        if key(Key::L) && !ctx.egui_wants_keyboard_input() && !s.lyrics.is_empty() {
            s.show_lyrics = !s.show_lyrics;
        }
        if key(Key::V) && !ctx.egui_wants_keyboard_input() {
            self.library
                .set_view_mode(self.library.view_mode().toggled());
        }
        if key(Key::Space) {
            s.toggle()
        }
        if key(Key::Home) {
            s.seek(Position(0.))
        }
        let delta = ctx.input(|i| seek_delta(&i.events));
        if delta != 0. {
            s.seek(Position(s.player.position().0 + delta))
        }
        let p = &mut s.player;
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
        if key(Key::I) && !ctx.egui_wants_keyboard_input() {
            self.library.toggle_strings()
        }
    }
    fn welcome(&mut self, ui: &mut Ui) {
        if self.library.choosing_arrangement() {
            renderer::highway_backdrop(ui.painter(), ui.max_rect());
        }
        egui::Frame::new().inner_margin(PAD).show(ui, |ui| {
            if self.loading.is_some() {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.4);
                    ui.spinner();
                    ui.label("Preparing audio… Playback will start automatically.");
                });
                return;
            }
            if !self.error.is_empty() {
                ui.colored_label(Color32::LIGHT_RED, &self.error);
            }
            if let Some((path, id)) = self.library.show(ui) {
                if let Some(id) = &id {
                    self.library.remember(&path, id);
                }
                self.load(
                    path,
                    id.map_or(Choice::Automatic, Choice::Arrangement),
                    vec![],
                    ui.ctx(),
                );
            }
        });
    }
}
impl eframe::App for Desktop {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Err(e) = self.poll() {
            self.error = format!("{e:#}");
            eprintln!("{}", self.error)
        }
        // eframe continues calling logic on scheduled repaints while hidden.
        if let Some(s) = &mut self.session {
            let playing = s.player.playing();
            s.awake.update(playing);
            if playing {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.controls(&ctx);
        if self.loading.is_none()
            && let Some(p) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned()))
        {
            self.load(p, Choice::Automatic, vec![], &ctx)
        }
        ui.painter().rect_filled(ui.max_rect(), 0, BG);
        if let Some(s) = &mut self.session {
            let position = s.player.position();
            if let Some(tracking) = &mut s.tracking {
                tracking.update(
                    position,
                    s.player.playing(),
                    position.0 >= s.player.duration(),
                );
            }
            let view = View {
                now: Position(position.0 + self.offset),
                speed: self.speed,
                inverted: self.library.inverse_strings(),
            };
            let mut mode = self.library.view_mode();
            let previous = s.selected;
            if practice(ui, s, view, &mut mode).clicked() {
                self.session = None;
                return;
            }
            self.library.set_view_mode(mode);
            if previous != s.selected {
                if let Some(tracking) = &mut s.tracking {
                    tracking.change(&s.song.arrangements[s.selected], s.player.position());
                }
                self.library
                    .remember(&s.path, &s.song.arrangements[s.selected].id);
            }
            let playing = s.player.playing();
            s.awake.update(playing);
            if playing {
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
fn practice(ui: &mut Ui, s: &mut Session, v: View, mode: &mut ViewMode) -> egui::Response {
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
    view_controls(
        ui,
        Rect::from_min_max(pos2(left, 103.), pos2(right, 141.)),
        mode,
        (!s.lyrics.is_empty()).then_some(&mut s.show_lyrics),
    );
    let top = if let Some(tracking) = &s.tracking {
        let ended = s.player.position().0 >= s.player.duration();
        let label = tracking.label(ended, s.player.playing());
        let area = Rect::from_min_max(pos2(left, 143.), pos2(right, 181.));
        p.with_clip_rect(area).text(
            area.center(),
            Align2::CENTER_CENTER,
            &label,
            FontId::proportional(18.),
            ACTIVE,
        );
        ui.interact(area, ui.scope_id().with("performance"), Sense::hover())
            .on_hover_text(label);
        185.
    } else {
        148.
    };
    let fret_rect = Rect::from_min_max(pos2(r.left(), top), pos2(r.right(), bar - 10.));
    let hidden = Lyrics::default();
    let lyrics = if s.show_lyrics { &s.lyrics } else { &hidden };
    match mode {
        ViewMode::Tab2d => v.paint_with_lyrics(&p, fret_rect, &s.song, a, lyrics),
        ViewMode::Highway3d => v.paint_3d_with_lyrics(&p, fret_rect, &s.song, a, lyrics),
    }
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
        let to = ((at.x - left) / (right - left)) as f64 * player.duration();
        s.seek(Position(to))
    }
    let y = bar + 43.;
    let playing = s.player.playing();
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
        s.toggle()
    }
    let player = &s.player;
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
    let speed_label = match mode {
        ViewMode::Tab2d => format!("Scroll  −/+  {:.0} px/s", v.speed),
        ViewMode::Highway3d => format!("Lookahead  −/+  {:.1} s", v.lookahead_seconds()),
    };
    p.text(
        pos2(right - 118., y),
        Align2::RIGHT_CENTER,
        format!("{speed_label}     Volume  {}%", player.volume()),
        FontId::proportional(15.),
        SOFT,
    );
    ui.put(
        Rect::from_center_size(pos2(right - 48., y), vec2(96., 38.)),
        crate::library::back_button,
    )
}

fn view_controls(ui: &mut Ui, rect: Rect, mode: &mut ViewMode, lyrics: Option<&mut bool>) {
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("VIEW").small().color(SOFT));
            ui.selectable_value(mode, ViewMode::Highway3d, "3D Highway")
                .on_hover_text("Perspective fret highway (V)");
            ui.selectable_value(mode, ViewMode::Tab2d, "2D Tab")
                .on_hover_text("Flat tablature view (V)");
            let has_lyrics = lyrics.is_some();
            if let Some(show) = lyrics {
                ui.separator();
                ui.toggle_value(show, "Lyrics")
                    .on_hover_text("Show or hide lyrics (L)");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button("Keyboard help", |ui| keyboard_help(ui, has_lyrics));
            });
        });
    });
}

fn keyboard_help(ui: &mut Ui, has_lyrics: bool) {
    egui::Frame::NONE.inner_margin(8).show(ui, |ui| {
        egui::Grid::new("shortcuts")
            .num_columns(2)
            .spacing(vec2(24., 6.))
            .min_row_height(20.)
            .show(ui, |ui| {
                let mut shortcut = |key: &str, action: &str| {
                    ui.label(RichText::new(key).monospace().size(14.).color(ACTIVE));
                    ui.label(RichText::new(action).size(15.).color(TEXT));
                    ui.end_row();
                };
                shortcut("Space", "Play / pause");
                shortcut("Left / Right", "Seek 5 seconds");
                shortcut("Shift + Left / Right", "Seek 30 seconds");
                shortcut("Home", "Return to start");
                shortcut("Up / Down", "Adjust volume");
                shortcut("- / +", "Change scroll speed");
                shortcut("V", "Switch 2D / 3D view");
                if has_lyrics {
                    shortcut("L", "Toggle lyrics");
                }
                shortcut("I", "Invert strings");
                shortcut("F", "Toggle fullscreen");
                shortcut("Esc", "Exit fullscreen or go back");
            });
    });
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
    fn practice_starts_once_when_ready() -> Result<()> {
        let (tx, rx) = mpsc::channel();
        let mut loading = Some(rx);
        let toggle = |playing: &mut bool| *playing = !*playing;
        assert_eq!(poll_and_start(&mut loading, toggle)?, None);
        tx.send(Ok(false)).unwrap();
        assert_eq!(poll_and_start(&mut loading, toggle)?, Some(true));
        assert_eq!(poll_and_start(&mut loading, toggle)?, None);
        Ok(())
    }

    #[test]
    fn failed_load_never_starts_playback() {
        let (tx, rx) = mpsc::channel::<Result<()>>();
        let mut loading = Some(rx);
        tx.send(Err(anyhow::anyhow!("decode failed"))).unwrap();
        let error = poll_and_start(&mut loading, |_| panic!("unexpected playback")).unwrap_err();
        assert_eq!(error.to_string(), "decode failed");
        assert!(loading.is_none());
    }

    #[test]
    fn view_controls_select_tab_without_audio_hardware() {
        use egui::{Event, PointerButton, RawInput};

        let ctx = egui::Context::default();
        let mut mode = ViewMode::Highway3d;
        let mut frame = |click: Option<egui::Pos2>| {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 200.))),
                ..Default::default()
            };
            if let Some(pos) = click {
                input.events.push(Event::PointerMoved(pos));
                for pressed in [true, false] {
                    input.events.push(Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
            }
            let mut output = ctx.run_ui(input, |ui| {
                view_controls(
                    ui,
                    Rect::from_min_size(pos2(20., 20.), vec2(760., 38.)),
                    &mut mode,
                    None,
                );
            });
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.text().to_owned(),
                        t.visual_bounding_rect().center(),
                    )),
                    _ => None,
                })
                .collect::<std::collections::HashMap<_, _>>()
        };
        let labels = frame(None);
        assert!(labels.contains_key("3D Highway"));
        assert!(labels.contains_key("2D Tab"));
        assert!(labels.contains_key("Keyboard help"));
        frame(Some(labels["2D Tab"]));
        assert_eq!(mode, ViewMode::Tab2d);
    }

    #[test]
    fn shortcuts_align_and_fit_below_the_toolbar() {
        let ctx = egui::Context::default();
        for lyrics in [true, false] {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400., 350.))),
                    ..Default::default()
                },
                |ui| keyboard_help(ui, lyrics),
            );
            frame.textures_delta.clear();
            let labels: std::collections::HashMap<_, _> = frame
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some((t.galley.text(), t.pos)),
                    _ => None,
                })
                .collect();
            assert_eq!(labels.contains_key("Toggle lyrics"), lyrics);
            assert_eq!(labels["Left / Right"].x, labels["Up / Down"].x);
            assert_eq!(labels["Seek 5 seconds"].x, labels["Adjust volume"].x);
            assert_eq!(labels["Play / pause"].x, labels["Seek 30 seconds"].x);
            assert!(labels["Esc"].y < 320.);
        }
    }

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
            Choice::Role("bass"),
            &[],
            &InputSettings::default(),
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
