//! Keep a practice session awake only while its transport is running.
const REASON: &str = "Riffskate song playback";

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux::{Guard, acquire};

#[cfg(any(target_os = "macos", windows))]
type Guard = keepawake::KeepAwake;

#[cfg(any(target_os = "macos", windows))]
fn acquire() -> anyhow::Result<Guard> {
    Ok(keepawake::Builder::default()
        .display(true)
        .idle(true)
        .reason(REASON)
        .create()?)
}

#[derive(Default)]
pub(crate) enum Awake<G = Guard> {
    #[default]
    Idle,
    // Remember failure until pause so we don't retry on every frame.
    Playing {
        _guard: Option<G>,
    },
}

impl Awake {
    pub fn update(&mut self, playing: bool) {
        self.sync(playing, acquire);
    }
}

impl<G> Awake<G> {
    fn sync(&mut self, playing: bool, request: impl FnOnce() -> anyhow::Result<G>) {
        if !playing {
            *self = Self::Idle;
        } else if matches!(self, Self::Idle) {
            let guard = request().inspect_err(|e| eprintln!("Keeping Riffskate awake: {e:#}"));
            *self = Self::Playing { _guard: guard.ok() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn one_guard_per_playback_until_stop_or_session_drop() {
        let token = Rc::new(());
        let mut awake = Awake::default();
        for playing in [false, true, true, false, false, true] {
            awake.sync(playing, || {
                assert_eq!(Rc::strong_count(&token), 1);
                Ok(token.clone())
            });
            assert_eq!(Rc::strong_count(&token), 1 + usize::from(playing));
        }
        drop(awake);
        assert_eq!(Rc::strong_count(&token), 1);
    }

    #[test]
    fn unavailable_service_is_retried_only_on_resume() {
        let mut awake = Awake::default();
        awake.sync(true, || anyhow::bail!("unavailable"));
        awake.sync(true, || panic!("retried while playing"));
        awake.sync(false, || panic!("requested while stopped"));
        awake.sync(true, || Ok(()));
        assert!(matches!(awake, Awake::Playing { _guard: Some(()) }));
    }
}
