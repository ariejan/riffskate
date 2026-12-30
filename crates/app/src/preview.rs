//! Library preview loading stays off the UI thread. Only the current request
//! may start playback when its result reaches the UI thread.
use anyhow::{Context, Result, bail};
use audio::Player;
use eframe::egui;
use feedpak::Package;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
};

#[derive(Default)]
pub struct Preview {
    current: Option<Current>,
}

struct Current {
    path: PathBuf,
    state: State,
}

enum State {
    Loading {
        receiver: Receiver<Result<Player>>,
        cancelled: Arc<AtomicBool>,
    },
    Playing(Player),
}

impl Preview {
    pub fn active(&self) -> Option<&Path> {
        self.current.as_ref().map(|current| current.path.as_path())
    }

    pub fn stop(&mut self) {
        if let Some(Current {
            state: State::Loading { cancelled, .. },
            ..
        }) = &self.current
        {
            cancelled.store(true, Ordering::Release);
        }
        self.current = None;
    }

    pub fn toggle(&mut self, path: &Path, ctx: &egui::Context) {
        if self.active() == Some(path) {
            self.stop();
            return;
        }
        self.stop();
        let path = path.to_path_buf();
        let cancelled = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::channel();
        self.current = Some(Current {
            path: path.clone(),
            state: State::Loading {
                receiver,
                cancelled: cancelled.clone(),
            },
        });
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = load(&path, &cancelled);
            if !cancelled.load(Ordering::Acquire) && sender.send(result).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    pub fn poll(&mut self, ctx: &egui::Context) -> Result<()> {
        let Some(current) = &mut self.current else {
            return Ok(());
        };
        match &current.state {
            State::Playing(player) => {
                if player.failed() {
                    self.stop();
                    bail!("Preview audio output failed");
                }
                if !player.playing() {
                    self.stop();
                    return Ok(());
                }
            }
            State::Loading { receiver, .. } => match receiver.try_recv() {
                Ok(Ok(mut player)) => {
                    player.toggle();
                    current.state = State::Playing(player);
                }
                Ok(Err(error)) => {
                    self.stop();
                    return Err(error);
                }
                Err(TryRecvError::Empty) => return Ok(()),
                Err(TryRecvError::Disconnected) => {
                    self.stop();
                    bail!("Preview loader stopped unexpectedly");
                }
            },
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        Ok(())
    }
}

fn load(path: &Path, cancelled: &AtomicBool) -> Result<Player> {
    let mut package =
        Package::open(path).with_context(|| format!("loading preview for {}", path.display()))?;
    if cancelled.load(Ordering::Acquire) {
        bail!("Preview cancelled");
    }
    if let Some(bytes) = package.preview()? {
        if cancelled.load(Ordering::Acquire) {
            bail!("Preview cancelled");
        }
        return Player::open([Ok(bytes)].into_iter());
    }
    let selected: Vec<_> = package
        .song
        .stems
        .iter()
        .enumerate()
        .filter_map(|(index, stem)| stem.enabled.then_some(index))
        .collect();
    if cancelled.load(Ordering::Acquire) {
        bail!("Preview cancelled");
    }
    // Audio bytes are loaded one stem at a time by Player::open.
    Player::open_excerpt(selected.into_iter().map(|index| {
        if cancelled.load(Ordering::Acquire) {
            bail!("Preview cancelled");
        }
        package.audio(index)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopping_a_pending_preview_disables_late_results() {
        let ctx = egui::Context::default();
        let mut preview = Preview::default();
        let path = Path::new("missing-preview.feedpak");
        preview.toggle(path, &ctx);
        assert_eq!(preview.active(), Some(path));
        preview.stop();
        assert_eq!(preview.active(), None);
        preview.poll(&ctx).unwrap();
        assert_eq!(preview.active(), None);
    }

    #[test]
    fn toggling_the_current_loading_preview_stops_it() {
        let ctx = egui::Context::default();
        let mut preview = Preview::default();
        let path = Path::new("missing-preview.feedpak");
        preview.toggle(path, &ctx);
        preview.toggle(path, &ctx);
        assert_eq!(preview.active(), None);
    }
}
