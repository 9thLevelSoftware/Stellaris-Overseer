//! Running without a console window.

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

/// The console (or terminal) this process writes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Console {
    None,
    /// A window that was opened for this process alone, as a double-click does.
    Own,
    /// Someone typed the command, and gets the prompt back when it ends.
    Shared,
}

#[cfg(windows)]
pub fn console() -> Console {
    use windows_sys::Win32::System::Console::GetConsoleProcessList;
    let mut ids = [0u32; 2];
    // SAFETY: the buffer is as long as the call is told.
    match unsafe { GetConsoleProcessList(ids.as_mut_ptr(), ids.len() as u32) } {
        0 => Console::None,
        1 => Console::Own,
        _ => Console::Shared,
    }
}

#[cfg(not(windows))]
pub fn console() -> Console {
    use std::io::IsTerminal as _;
    if io::stdin().is_terminal() || io::stderr().is_terminal() {
        Console::Shared
    } else {
        Console::None
    }
}

/// Lets go of the console: a window of its own closes. Whatever is printed from here on
/// goes nowhere.
#[cfg(windows)]
pub fn leave_console() {
    use std::os::windows::io::IntoRawHandle as _;
    use windows_sys::Win32::System::Console::{
        FreeConsole, SetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    // Printing must not keep the old handle values: once the console is gone Windows gives
    // them to the next files that are opened, and text would end up in those.
    for std in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        let nul = std::fs::File::options().read(true).write(true).open("NUL");
        let handle = nul.map_or(std::ptr::null_mut(), |f| f.into_raw_handle());
        // SAFETY: the handle is open and never closed, or null ("no such stream").
        unsafe { SetStdHandle(std, handle.cast()) };
    }
    // SAFETY: takes no arguments; without a console it only fails.
    unsafe { FreeConsole() };
}

#[cfg(not(windows))]
pub fn leave_console() {}

/// Starts `exe` on its own: no window, nothing of this process's terminal, and it stays
/// when this one ends.
pub fn spawn_quiet(exe: &Path, args: &[OsString], env: &[(&str, String)]) -> io::Result<()> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // not the folder it was started from, which could then not be renamed or removed
    if let Some(dir) = crate::data_dir().filter(|d| d.is_dir()) {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        stop_handing_down_handles();
        cmd.creation_flags(DETACHED_PROCESS);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        // SAFETY: setsid is async-signal-safe and touches no memory of this process.
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    cmd.spawn().map(drop)
}

/// The new process gets no console at all.
#[cfg(windows)]
pub const DETACHED_PROCESS: u32 = 0x0000_0008;
/// The new process gets a console without a window.
#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Windows gives a new process every inheritable handle of the one that starts it,
/// and the web server's connections to the browser are inheritable. Without this the
/// new process would hold the page's open connections without ever answering or
/// closing them, and the page would wait on them instead of reloading into it.
/// The new process still gets the console: `Command` passes it fresh copies of the
/// standard handles.
#[cfg(windows)]
pub fn stop_handing_down_handles() {
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT};
    // Handle values are multiples of 4: this covers the first 65,536 open at once,
    // far more than the program ever has.
    for v in (4..0x4_0000usize).step_by(4) {
        // SAFETY: only clears the inherit flag; a value that isn't an open handle
        // just makes the call fail.
        unsafe {
            SetHandleInformation(v as HANDLE, HANDLE_FLAG_INHERIT, 0);
        }
    }
}
