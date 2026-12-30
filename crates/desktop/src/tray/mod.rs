//! The icon next to the clock: a click opens the dashboard, its menu can also quit.

use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(windows)]
#[path = "windows.rs"]
mod system;

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod system;

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "linux.rs"]
mod system;

/// What the icon's menu does. Both return at once.
pub struct Actions {
    pub open: Box<dyn Fn() + Send + Sync>,
    pub quit: Box<dyn Fn() + Send + Sync>,
}

const OPEN: &str = "Open Overseer";
const QUIT: &str = "Quit Overseer";

static VISIBLE: AtomicBool = AtomicBool::new(false);

/// Whether the icon is there. Some Linux desktops have no place for one.
pub fn visible() -> bool {
    VISIBLE.load(Ordering::SeqCst)
}

fn set_visible(v: bool) {
    VISIBLE.store(v, Ordering::SeqCst);
}

/// Shows the icon while `work` runs on a thread of its own, and returns what it
/// returned. Call it from the main thread: macOS draws from no other, and there the
/// process ends with `work`'s answer as its exit code instead of returning.
///
/// Without a place for an icon `work` runs all the same.
pub fn run(actions: Actions, work: impl FnOnce() -> i32 + Send + 'static) -> i32 {
    system::run(actions, work)
}
