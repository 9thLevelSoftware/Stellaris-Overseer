//! Starting with the computer, for this user only and without administrator rights: an
//! entry in Windows' start-up list, a launch agent on macOS, an autostart file on Linux.
//! The entry itself is the setting: there is no second place that could disagree.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    On,
    /// The entry is there, but it is switched off in the system's own list of start-up
    /// programs. That choice isn't overruled here.
    Blocked,
}

/// Whether the program starts with the computer.
pub fn state() -> State {
    system::state()
}

/// The program the entry starts.
pub fn program() -> Option<PathBuf> {
    system::program()
}

/// Starts `exe` in the background from the next login on, with the settings file
/// `config` if it isn't one the program finds by itself.
pub fn enable(exe: &Path, config: Option<&Path>) -> Result<()> {
    let mut args = vec![crate::COMMAND.to_string()];
    if let Some(c) = config {
        args.push("--config".into());
        args.push(
            c.to_str()
                .context("the settings file's path isn't valid text")?
                .into(),
        );
    }
    let exe = exe
        .to_str()
        .context("the program's path isn't valid text")?;
    system::enable(exe, &args)
}

pub fn disable() -> Result<()> {
    system::disable()
}

// ------------------------------------------------------------------ what the entries say

/// A Windows command line. Paths can't contain quotes, so quoting is all it takes.
#[cfg(any(windows, test))]
fn command_line(exe: &str, args: &[String]) -> String {
    let mut s = format!("\"{exe}\"");
    for a in args {
        if a.contains(' ') {
            // a closing backslash would escape the quote after it
            let doubled = if a.ends_with('\\') { "\\" } else { "" };
            s.push_str(&format!(" \"{a}{doubled}\""));
        } else {
            s.push_str(&format!(" {a}"));
        }
    }
    s
}

/// The program at the start of a Windows command line.
#[cfg(any(windows, test))]
fn first_of_command_line(s: &str) -> Option<PathBuf> {
    let s = s.trim();
    let exe = match s.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => s.split(' ').next()?,
    };
    (!exe.is_empty()).then(|| PathBuf::from(exe))
}

/// A launch agent: starts the program once at login, in the graphical session only.
#[cfg(any(target_os = "macos", test))]
fn plist(label: &str, exe: &str, args: &[String]) -> String {
    let xml = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let all: String = std::iter::once(exe)
        .chain(args.iter().map(String::as_str))
        .map(|a| format!("\t\t<string>{}</string>\n", xml(a)))
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{label}</string>
	<key>ProgramArguments</key>
	<array>
{all}	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>LimitLoadToSessionType</key>
	<string>Aqua</string>
	<key>ProcessType</key>
	<string>Interactive</string>
</dict>
</plist>
"#
    )
}

/// The program in a launch agent written by [`plist`].
#[cfg(any(target_os = "macos", test))]
fn first_of_plist(s: &str) -> Option<PathBuf> {
    let args = s.split_once("<key>ProgramArguments</key>")?.1;
    let exe = args.split_once("<string>")?.1.split_once("</string>")?.0;
    Some(PathBuf::from(
        exe.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&"),
    ))
}

/// An autostart file as the freedesktop.org specification has it.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn desktop_entry(title: &str, exe: &str, args: &[String]) -> String {
    let quoted: Vec<String> = std::iter::once(exe)
        .chain(args.iter().map(String::as_str))
        .map(|a| {
            let mut q = String::from("\"");
            for c in a.chars() {
                match c {
                    // once for the quoted argument, and the backslash itself once more
                    // because every value in the file is unescaped first
                    '"' | '`' | '$' => q.extend(['\\', '\\', c]),
                    '\\' => q.push_str("\\\\\\\\"),
                    '%' => q.push_str("%%"),
                    _ => q.push(c),
                }
            }
            q.push('"');
            q
        })
        .collect();
    format!(
        "[Desktop Entry]\nType=Application\nName={title}\n\
         Comment=Reads each new save so your Stellaris history has no gaps\n\
         Exec={}\nTerminal=false\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
        quoted.join(" ")
    )
}

/// A character in the program's path that keeps it from starting at login. GNOME and KDE
/// turn the entry into a systemd service, and systemd (tried with 259) takes no program with
/// one of these in its path, however it is quoted. Spaces, brackets and accents are fine.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn unstartable(exe: &str) -> Option<char> {
    exe.chars()
        .find(|c| matches!(c, '\'' | '"' | '`' | '$' | '\\' | '%'))
}

/// The program in an autostart file written by [`desktop_entry`].
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn first_of_desktop_entry(s: &str) -> Option<PathBuf> {
    let exec = s.lines().find_map(|l| l.strip_prefix("Exec="))?;
    let mut exe = String::new();
    // undo the file's own escapes, then the quoted argument's
    let value = exec.replace("\\\\", "\\");
    let mut chars = value.strip_prefix('"')?.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(PathBuf::from(exe.replace("%%", "%"))),
            '\\' => exe.push(chars.next()?),
            _ => exe.push(c),
        }
    }
    None
}

/// Whether the desktop's settings switched an autostart file off.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn switched_off(s: &str) -> bool {
    s.lines().map(|l| l.replace(' ', "")).any(|l| {
        l.eq_ignore_ascii_case("Hidden=true")
            || l.eq_ignore_ascii_case("X-GNOME-Autostart-enabled=false")
    })
}

// ------------------------------------------------------------------ Windows

#[cfg(windows)]
mod system {
    use super::*;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
        RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
    };

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// Where the Task Manager and the Settings app note what the user switched off.
    const APPROVED: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    /// Longer command lines are documented not to work.
    const LONGEST: usize = 260;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn read(key: &str, kind: u32) -> Option<Vec<u8>> {
        let (key, name) = (wide(key), wide(crate::TITLE));
        let mut buf = vec![0u8; 4096];
        let mut len = buf.len() as u32;
        // SAFETY: the names are NUL-terminated and the buffer is as long as the call is told.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                kind,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut len,
            )
        };
        (r == ERROR_SUCCESS).then(|| {
            buf.truncate(len as usize);
            buf
        })
    }

    fn command() -> Option<String> {
        let raw = read(RUN, RRF_RT_REG_SZ)?;
        let text: Vec<u16> = raw
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .take_while(|c| *c != 0)
            .collect();
        Some(String::from_utf16_lossy(&text))
    }

    pub fn state() -> State {
        if command().is_none() {
            return State::Off;
        }
        // an odd first byte means "switched off by the user"
        match read(APPROVED, RRF_RT_REG_BINARY) {
            Some(b) if b.first().is_some_and(|f| f & 1 == 1) => State::Blocked,
            _ => State::On,
        }
    }

    pub fn program() -> Option<PathBuf> {
        first_of_command_line(&command()?)
    }

    pub fn enable(exe: &str, args: &[String]) -> Result<()> {
        let line = command_line(exe, args);
        let value = wide(&line);
        if value.len() > LONGEST {
            anyhow::bail!(
                "Windows can't start a program from a path this long. Move it to a shorter one, such as C:\\Games."
            );
        }
        let (key, name) = (wide(RUN), wide(crate::TITLE));
        // SAFETY: NUL-terminated strings, and the value's length in bytes.
        let r = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        };
        check(r)
    }

    pub fn disable() -> Result<()> {
        let (key, name) = (wide(RUN), wide(crate::TITLE));
        // SAFETY: NUL-terminated strings.
        let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
        if r == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        check(r)
    }

    fn check(r: u32) -> Result<()> {
        if r == ERROR_SUCCESS {
            return Ok(());
        }
        Err(std::io::Error::from_raw_os_error(r as i32))
            .context("changing Windows' list of start-up programs")
    }
}

// ------------------------------------------------------------------ macOS and Linux

#[cfg(unix)]
mod system {
    use super::*;
    use std::fs;

    #[cfg(target_os = "macos")]
    fn file() -> Option<PathBuf> {
        dirs::home_dir().map(|h| {
            h.join("Library/LaunchAgents")
                .join(format!("{}.plist", label()))
        })
    }

    #[cfg(target_os = "macos")]
    fn label() -> String {
        format!("io.github.u-lf.{}", crate::ID)
    }

    #[cfg(not(target_os = "macos"))]
    fn file() -> Option<PathBuf> {
        dirs::config_dir().map(|c| c.join("autostart").join(format!("{}.desktop", crate::ID)))
    }

    fn text() -> Option<String> {
        fs::read_to_string(file()?).ok()
    }

    pub fn state() -> State {
        match text() {
            None => State::Off,
            #[cfg(not(target_os = "macos"))]
            Some(s) if switched_off(&s) => State::Blocked,
            Some(_) => State::On,
        }
    }

    pub fn program() -> Option<PathBuf> {
        #[cfg(target_os = "macos")]
        return first_of_plist(&text()?);
        #[cfg(not(target_os = "macos"))]
        return first_of_desktop_entry(&text()?);
    }

    pub fn enable(exe: &str, args: &[String]) -> Result<()> {
        let file = file().context("no home folder")?;
        #[cfg(not(target_os = "macos"))]
        if let Some(c) = unstartable(exe) {
            anyhow::bail!(
                "Linux can't start a program at login from a folder with {c} in its name. Move it to another folder"
            );
        }
        #[cfg(target_os = "macos")]
        let text = plist(&label(), exe, args);
        #[cfg(not(target_os = "macos"))]
        let text = desktop_entry(crate::TITLE, exe, args);
        let dir = file.parent().context("no home folder")?;
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        fs::write(&file, text).with_context(|| format!("writing {}", file.display()))
    }

    pub fn disable() -> Result<()> {
        let file = file().context("no home folder")?;
        match fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(e).with_context(|| format!("removing {}", file.display()))
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(config: &str) -> Vec<String> {
        vec!["background".into(), "--config".into(), config.into()]
    }

    #[test]
    fn a_windows_command_line_and_back() {
        let exe = r"C:\Users\A B\Downloads\stellaris-overseer.exe";
        let line = command_line(exe, &["background".into()]);
        assert_eq!(line, format!("\"{exe}\" background"));
        assert_eq!(first_of_command_line(&line), Some(PathBuf::from(exe)));
        assert_eq!(
            command_line(r"C:\o.exe", &args(r"D:\my games\o.toml")),
            r#""C:\o.exe" background --config "D:\my games\o.toml""#
        );
        assert_eq!(
            command_line(r"C:\o.exe", &args(r"D:\a b\")).chars().last(),
            Some('"')
        );
        assert_eq!(
            first_of_command_line(r"C:\o.exe background"),
            Some(PathBuf::from(r"C:\o.exe"))
        );
        assert_eq!(first_of_command_line(""), None);
    }

    #[test]
    fn a_launch_agent_and_back() {
        let exe = "/Users/a/R&D <new>/stellaris-overseer";
        let p = plist("io.github.u-lf.x", exe, &args("/Users/a/o.toml"));
        assert!(p.contains("<string>/Users/a/R&amp;D &lt;new&gt;/stellaris-overseer</string>"));
        assert!(p.contains("<string>background</string>\n\t\t<string>--config</string>"));
        assert_eq!(first_of_plist(&p), Some(PathBuf::from(exe)));
    }

    #[test]
    fn an_autostart_file_and_back() {
        for exe in [
            "/home/a/stellaris-overseer",
            "/home/a/My Games/stellaris-overseer",
            r#"/home/a/100% "$HOME" \ `x`/stellaris-overseer"#,
        ] {
            let d = desktop_entry("Stellaris Overseer", exe, &args("/home/a/o.toml"));
            assert_eq!(first_of_desktop_entry(&d), Some(PathBuf::from(exe)), "{d}");
            assert!(!switched_off(&d));
        }
        let d = desktop_entry("X", "/a b/$c", &["background".into()]);
        assert!(d.contains("Exec=\"/a b/\\\\$c\" \"background\"\n"), "{d}");
        assert!(switched_off("[Desktop Entry]\nHidden=true\n"));
        assert_eq!(unstartable("/home/a/My Games & more/(new) ü/x"), None);
        assert_eq!(unstartable("/home/a/Tom's Games/x"), Some('\''));
        assert_eq!(unstartable("/home/a/100%/x"), Some('%'));
        assert!(switched_off("X-GNOME-Autostart-enabled = false"));
    }
}
