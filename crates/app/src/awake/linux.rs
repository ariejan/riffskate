use std::{sync::mpsc, thread, time::Duration};
use zbus::{
    blocking::{Proxy, connection::Builder},
    zvariant::OwnedFd,
};

const TIMEOUT: Duration = Duration::from_secs(2);
const SCREENSAVER: &str = "org.freedesktop.ScreenSaver";

fn display() -> zbus::Result<(Proxy<'static>, u32)> {
    let bus = Builder::session()?.method_timeout(TIMEOUT).build()?;
    let proxy = Proxy::new_owned(
        bus,
        SCREENSAVER,
        "/org/freedesktop/ScreenSaver",
        SCREENSAVER,
    )?;
    let cookie = proxy.call("Inhibit", &("Riffskate", super::REASON))?;
    Ok((proxy, cookie))
}

fn idle() -> zbus::Result<OwnedFd> {
    let bus = Builder::system()?.method_timeout(TIMEOUT).build()?;
    let proxy = Proxy::new_owned(
        bus,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )?;
    proxy.call("Inhibit", &("idle", "Riffskate", super::REASON, "block"))
}

pub(super) type Guard = mpsc::Sender<()>;

pub(super) fn acquire() -> anyhow::Result<Guard> {
    // D-Bus calls can stall. Dropping the sole sender wakes the worker for cleanup.
    let (guard, released) = mpsc::channel();
    thread::Builder::new()
        .name("playback-idle".into())
        .spawn(move || {
            let display = display().inspect_err(|e| eprintln!("Inhibiting screensaver: {e}"));
            // Hypridle and logind can be available independently.
            if matches!(released.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                let _idle = idle().inspect_err(|e| eprintln!("Inhibiting idle sleep: {e}"));
                let _ = released.recv();
            }
            if let Ok((proxy, cookie)) = display
                && let Err(e) = proxy.call::<_, _, ()>("UnInhibit", &(cookie,))
            {
                eprintln!("Releasing screensaver inhibitor: {e}");
            }
        })?;
    Ok(guard)
}
