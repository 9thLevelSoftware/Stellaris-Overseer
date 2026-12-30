//! What the dashboard needs from the desktop to run in the background: one copy at a
//! time ([`instance`]), starting with the computer ([`autostart`]), running without a
//! console window ([`process`]) and the icon next to the clock ([`tray`]).

pub mod autostart;
pub mod icon;
pub mod instance;
pub mod process;
pub mod tray;

use std::path::PathBuf;

const RELEASE_BUILD: bool = option_env!("STELLARIS_OVERSEER_RELEASE").is_some();

/// What this program is called in lock files and start-up lists. A copy built from
/// source has its own name, so it never gets in the way of the released one.
pub const ID: &str = if RELEASE_BUILD {
    "stellaris-overseer"
} else {
    "stellaris-overseer-source"
};

/// The name people see.
pub const TITLE: &str = if RELEASE_BUILD {
    "Stellaris Overseer"
} else {
    "Stellaris Overseer (from source)"
};

/// The command that runs the dashboard without a window.
pub const COMMAND: &str = "background";

/// `%LOCALAPPDATA%\stellaris-overseer` (on macOS in ~/Library/Application Support, on
/// Linux in ~/.local/share).
pub fn data_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("stellaris-overseer"))
}
