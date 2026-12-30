//! Opening the dashboard: one copy at a time, with a console window or in the background.

use std::ffi::OsString;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use stellaris_core::ResolvedConfig;
use stellaris_desktop::instance::{self, Claim, Instance, Other};
use stellaris_desktop::process::{self, Console};
use stellaris_desktop::{autostart, tray};
use stellaris_webui::background::{self, Control};
use stellaris_webui::{open_in_browser, serve, Options};

use crate::{context, Cli};

/// How long a copy that is starting or closing is waited for.
const PATIENCE: Duration = Duration::from_secs(15);

/// At login the drive with the game may appear late: how often, and how many times, to
/// look again.
const LOOK_AGAIN: Duration = Duration::from_secs(20);
const LOOKS: u32 = 30;

enum Turn {
    /// This is the one copy (None: nobody can tell, so go ahead).
    Mine(Option<Instance>),
    /// Another copy is there already.
    Theirs(Other),
}

/// Finds out whose turn it is. An older version steps aside for a newer one, which is
/// what someone who just downloaded that expects. With `login`, so does a copy without an
/// icon: on Linux one can outlive the session it was started in, and in the next session
/// nobody would see it.
fn turn(dir: &Path, version: &str, login: bool) -> (Turn, bool) {
    let start = Instant::now();
    let mut replacing = false;
    loop {
        match instance::claim(dir) {
            Claim::Mine(i) => return (Turn::Mine(Some(i)), replacing),
            Claim::Unknown => return (Turn::Mine(None), replacing),
            Claim::Taken => {}
        }
        if let Some(o) = instance::other(dir) {
            let stranded = login && o.quiet && !o.icon;
            if !stranded && !stellaris_update::is_newer(version, &o.version) {
                return (Turn::Theirs(o), replacing);
            }
            if !replacing {
                eprintln!("Closing version {} to start {version}.", o.version);
                replacing = o.quit();
            }
        }
        if start.elapsed() > PATIENCE {
            return (Turn::Mine(None), replacing);
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// `ui`, a double-click, and the program without a command.
pub fn ui(cli: &Cli, port: Option<u16>, no_open: bool) -> Result<()> {
    let cfg = context::config(cli)?;
    // the whole path: which campaign it is goes by its folder
    let pinned = (cli.save.as_ref()).map(|p| std::path::absolute(p).unwrap_or_else(|_| p.clone()));
    let open = !no_open && cfg.raw.ui.open_browser;
    let options = |cfg: &ResolvedConfig, instance| Options {
        port: port.unwrap_or(cfg.raw.ui.port),
        open_browser: open,
        pinned,
        instance,
        quiet: false,
        ready: None,
    };
    // asked for something in particular: a copy of its own, beside any other
    let own = port.is_some() || cli.save.is_some() || cli.config.is_some();
    let Some(dir) = stellaris_desktop::data_dir().filter(|_| !own) else {
        let o = options(&cfg, None);
        return serve(cfg, o);
    };
    cfg.require_game_path()?;
    let (turn, replaced) = turn(&dir, stellaris_update::VERSION, false);
    let instance = match turn {
        Turn::Mine(i) => i,
        Turn::Theirs(o) => return show(&o, open),
    };
    follow_the_program(replaced, &cfg);
    // after an update the same kind of copy goes on
    if instance.is_some()
        && autostart::state() != autostart::State::Off
        && !stellaris_webui::took_over()
    {
        drop(instance);
        background::start(background::extra_config(&cfg).as_deref(), &[])?;
        let start = Instant::now();
        while start.elapsed() < PATIENCE * 2 {
            if let Some(o) = instance::other(&dir) {
                return show(&o, open);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        bail!("it didn't start in the background");
    }
    let o = options(&cfg, instance);
    serve(cfg, o)
}

/// Brings up the copy that is already running.
fn show(o: &Other, open: bool) -> Result<()> {
    let url = o.url();
    let place = if o.quiet { " in the background" } else { "" };
    eprintln!("Stellaris Overseer runs{place}: {url}");
    if open {
        if let Err(e) = open_in_browser(&url) {
            eprintln!("could not open the browser ({e}); open {url} yourself");
        }
    }
    Ok(())
}

/// `background`: what starts with the computer.
pub fn quiet(cli: &Cli) -> Result<()> {
    if process::console() == Console::Shared {
        // typed in a terminal, which gets its prompt back
        let args: Vec<OsString> = std::env::args_os().skip(1).collect();
        process::spawn_quiet(&background::program()?, &args, &[])?;
        eprintln!("Stellaris Overseer runs in the background.");
        return Ok(());
    }
    process::leave_console();
    let cfg = when_the_game_is_there(cli)?;
    let mut instance = None;
    if let Some(dir) = stellaris_desktop::data_dir() {
        let (turn, replaced) = turn(&dir, stellaris_update::VERSION, true);
        match turn {
            Turn::Mine(i) => instance = i,
            Turn::Theirs(_) => return Ok(()),
        }
        follow_the_program(replaced, &cfg);
    }

    let control: Arc<OnceLock<Control>> = Arc::default();
    let (c1, c2) = (control.clone(), control.clone());
    let actions = tray::Actions {
        // on a thread: starting a browser takes a moment, and the menu must not hang
        open: Box::new(move || {
            if let Some(c) = c1.get().cloned() {
                std::thread::spawn(move || open_in_browser(c.url()));
            }
        }),
        quit: Box::new(move || match c2.get() {
            Some(c) => c.quit(),
            None => std::process::exit(0),
        }),
    };
    let options = Options {
        port: cfg.raw.ui.port,
        open_browser: false,
        pinned: None,
        instance,
        quiet: true,
        ready: Some(Box::new(move |c| {
            let _ = control.set(c);
        })),
    };
    let code = tray::run(actions, move || match serve(cfg, options) {
        Ok(()) => 0,
        Err(e) => {
            tracing::error!("{e:#}");
            1
        }
    });
    if code != 0 {
        bail!("the dashboard stopped");
    }
    Ok(())
}

fn when_the_game_is_there(cli: &Cli) -> Result<ResolvedConfig> {
    for _ in 1..LOOKS {
        let cfg = context::config(cli)?;
        if cfg.require_game_path().is_ok() {
            return Ok(cfg);
        }
        std::thread::sleep(LOOK_AGAIN);
    }
    let cfg = context::config(cli)?;
    cfg.require_game_path()?;
    Ok(cfg)
}

/// The start-up entry names a file. If that one is gone (the program was moved, or a
/// newer download took over), the entry follows to this one.
fn follow_the_program(replaced_older: bool, cfg: &ResolvedConfig) {
    if autostart::state() == autostart::State::Off {
        return;
    }
    let gone = !autostart::program().is_some_and(|p| p.is_file());
    if !gone && !replaced_older {
        return;
    }
    let config = background::extra_config(cfg);
    let r = background::program().and_then(|p| autostart::enable(&p, config.as_deref()));
    if let Err(e) = r {
        tracing::warn!("the start-up entry still names the old file: {e:#}");
    }
}
