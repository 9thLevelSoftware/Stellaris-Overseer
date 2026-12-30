//! Running in the background: the switch on the page, and handing over between a copy
//! with a console window and one that is only an icon next to the clock.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context as _, Result};
use serde_json::{json, Value};
use stellaris_core::ResolvedConfig;
use stellaris_desktop::{autostart, autostart::State, process, tray};

use super::{App, End};

/// Set on the copy that takes over from this one, which then keeps its port and page.
pub const HANDOVER_ENV: &str = "STELLARIS_OVERSEER_HANDOVER";

/// The running dashboard, as the icon's menu sees it.
#[derive(Clone)]
pub struct Control {
    pub(crate) url: String,
    pub(crate) app: Arc<App>,
}

impl Control {
    pub fn url(&self) -> &str {
        &self.url
    }
    /// Closes the dashboard: `serve` returns.
    pub fn quit(&self) {
        self.app.end(End::Quit);
    }
}

/// What a second copy asks before it steps aside.
pub(crate) fn identity(app: &App) -> Value {
    json!({
        "app": stellaris_desktop::instance::APP,
        "version": stellaris_update::VERSION,
        "pid": std::process::id(),
        "quiet": app.quiet,
        "icon": tray::visible(),
    })
}

/// What the page's switch shows.
pub(crate) fn status(app: &App) -> Value {
    let state = autostart::state();
    json!({
        "on": state != State::Off,
        "blocked": state == State::Blocked,
        "here": app.quiet,
        "icon": tray::visible(),
        "system": std::env::consts::OS,
        "records": app.cfg.raw.history.record,
    })
}

/// Turns starting with the computer on or off. Turned on in a copy with a window, the
/// dashboard moves to the background right away; the page only notices a short pause.
/// Turned off, a copy in the background stays until it is quit.
pub(crate) fn switch(app: &Arc<App>, on: bool) -> Result<Value> {
    if on {
        autostart::enable(&program()?, extra_config(&app.cfg).as_deref())?;
    } else {
        autostart::disable()?;
    }
    let mut v = status(app);
    if on && !app.quiet && app.is_the_one() {
        v["moving"] = json!(true);
        app.end_soon(End::Background);
    }
    Ok(v)
}

/// This program's own file.
pub fn program() -> Result<PathBuf> {
    Ok(stellaris_update::Paths::current()?.exe)
}

/// The settings file in use, if a copy started from another folder wouldn't find it.
pub fn extra_config(cfg: &ResolvedConfig) -> Option<PathBuf> {
    let used = std::path::absolute(cfg.source.as_ref()?).ok()?;
    (!stellaris_core::Config::finds(&used)).then_some(used)
}

/// Starts this program again in the background.
pub fn start(config: Option<&Path>, env: &[(&str, String)]) -> Result<()> {
    let mut args = vec![OsString::from(stellaris_desktop::COMMAND)];
    if let Some(c) = config {
        args.push("--config".into());
        args.push(c.into());
    }
    process::spawn_quiet(&program()?, &args, env).context("starting in the background")
}

/// The last step of a dashboard that moves to the background: its port is free.
pub(crate) fn hand_over(app: &App, resume: String) -> Result<()> {
    start(
        extra_config(&app.cfg).as_deref(),
        &[(super::RESUME_ENV, resume), (HANDOVER_ENV, "1".to_string())],
    )
}
