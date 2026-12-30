//! An icon in the notification area, on a window that is never shown.

use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE,
    NIM_SETVERSION, NIN_SELECT, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics,
    PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow,
    SetMenuDefaultItem, SetProcessDPIAware, SetTimer, TrackPopupMenu, TranslateMessage, HICON,
    MF_SEPARATOR, MF_STRING, MSG, SM_CXSMICON, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_NULL, WM_TIMER, WNDCLASSW,
};

use super::{set_visible, Actions, OPEN, QUIT};

/// The icon tells about clicks with this message.
const WM_ICON: u32 = WM_APP + 1;
/// A keyboard user pressed Enter on the icon (`NIN_SELECT` with the key flag).
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const ICON_ID: u32 = 1;
const CMD_OPEN: usize = 1;
const CMD_QUIT: usize = 2;
/// At login the taskbar may not be there yet: how often to try again, in ms.
const RETRY: u32 = 2000;

/// There is one icon per process, and Windows calls `on_message` without a context.
struct Tray {
    actions: Actions,
    icon: AtomicIsize,
    /// Explorer broadcasts this message when it (re)starts, and every icon is gone then.
    taskbar_created: AtomicU32,
    shown: AtomicBool,
    opened: Mutex<Option<Instant>>,
}

static TRAY: OnceLock<Tray> = OnceLock::new();

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn run(actions: Actions, work: impl FnOnce() -> i32 + Send + 'static) -> i32 {
    let tray = Tray {
        actions,
        icon: AtomicIsize::new(0),
        taskbar_created: AtomicU32::new(0),
        shown: AtomicBool::new(false),
        opened: Mutex::new(None),
    };
    if TRAY.set(tray).is_err() {
        return work();
    }
    let Some(window) = window() else {
        tracing::warn!("no tray icon: {}", std::io::Error::last_os_error());
        return work();
    };
    let handle = window as isize;
    let worker = std::thread::spawn(move || {
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
        // SAFETY: posting to a window that is gone only fails.
        unsafe { PostMessageW(handle as HWND, WM_CLOSE, 0, 0) };
        done.unwrap_or(1)
    });
    // SAFETY: a plain message loop on the thread that made the window.
    unsafe {
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    worker.join().unwrap_or(1)
}

fn window() -> Option<HWND> {
    let tray = TRAY.get()?;
    let class = wide(crate::ID);
    let title = wide(crate::TITLE);
    // SAFETY: every string is NUL-terminated and outlives its call; the class keeps only
    // the function and the module.
    unsafe {
        // sharp at every scaling, and the menu opens where the icon is
        SetProcessDPIAware();
        let module = GetModuleHandleW(null());
        let mut c: WNDCLASSW = std::mem::zeroed();
        c.lpfnWndProc = Some(on_message);
        c.hInstance = module;
        c.lpszClassName = class.as_ptr();
        if RegisterClassW(&c) == 0 {
            return None;
        }
        let created = wide("TaskbarCreated");
        tray.taskbar_created
            .store(RegisterWindowMessageW(created.as_ptr()), SeqCst);
        tray.icon.store(icon(module.cast()) as isize, SeqCst);
        // a real window, only never shown: message-only windows get no broadcasts
        let w = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if w.is_null() {
            return None;
        }
        show(w);
        Some(w)
    }
}

/// Draws the icon in the size the taskbar uses.
fn icon(module: *mut core::ffi::c_void) -> HICON {
    // SAFETY: takes a number and returns one.
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as usize;
    let mut pixels = crate::icon::rgba(size);
    pixels.chunks_exact_mut(4).for_each(|p| p.swap(0, 2)); // RGBA to BGRA
                                                           // one bit per pixel in rows of whole words; ignored where the pixels have alpha
    let mask = vec![0u8; size.div_ceil(16) * 2 * size];
    // SAFETY: both buffers hold `size` rows in the layout the bit counts say.
    unsafe {
        CreateIcon(
            module.cast(),
            size as i32,
            size as i32,
            1,
            32,
            mask.as_ptr(),
            pixels.as_ptr(),
        )
    }
}

fn data(w: HWND) -> NOTIFYICONDATAW {
    // SAFETY: all-zero is a valid value of this plain struct.
    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = w;
    d.uID = ICON_ID;
    d
}

/// Puts the icon there, or tries again in a moment.
fn show(w: HWND) {
    let Some(tray) = TRAY.get() else { return };
    let mut d = data(w);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
    d.uCallbackMessage = WM_ICON;
    d.hIcon = tray.icon.load(SeqCst) as HICON;
    let tip = wide(crate::TITLE);
    d.szTip[..tip.len()].copy_from_slice(&tip);
    d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    // SAFETY: the struct is filled in and only read during the calls.
    unsafe {
        let ok = Shell_NotifyIconW(NIM_ADD, &d) != 0 && Shell_NotifyIconW(NIM_SETVERSION, &d) != 0;
        tray.shown.store(ok, SeqCst);
        set_visible(ok);
        if !ok {
            Shell_NotifyIconW(NIM_DELETE, &d);
            SetTimer(w, ICON_ID as usize, RETRY, None);
        }
    }
}

/// Opens the dashboard; the second click of a double-click doesn't open it twice.
fn open(tray: &Tray) {
    let mut last = tray.opened.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_some_and(|t| t.elapsed() < Duration::from_millis(900)) {
        return;
    }
    *last = Some(Instant::now());
    (tray.actions.open)();
}

fn menu(w: HWND, tray: &Tray) {
    let (open_label, quit_label) = (wide(OPEN), wide(QUIT));
    // SAFETY: the labels outlive the menu, which is destroyed before returning.
    let picked = unsafe {
        let m = CreatePopupMenu();
        if m.is_null() {
            return;
        }
        AppendMenuW(m, MF_STRING, CMD_OPEN, open_label.as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        AppendMenuW(m, MF_STRING, CMD_QUIT, quit_label.as_ptr());
        SetMenuDefaultItem(m, CMD_OPEN as u32, 0);
        let mut at: POINT = std::mem::zeroed();
        GetCursorPos(&mut at);
        // without the focus the menu would stay open when clicking elsewhere
        SetForegroundWindow(w);
        let picked = TrackPopupMenu(
            m,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            at.x,
            at.y,
            0,
            w,
            null(),
        );
        PostMessageW(w, WM_NULL, 0, 0);
        DestroyMenu(m);
        picked as usize
    };
    match picked {
        CMD_OPEN => open(tray),
        CMD_QUIT => (tray.actions.quit)(),
        _ => {}
    }
}

unsafe extern "system" fn on_message(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(tray) = TRAY.get() else {
        return DefWindowProcW(w, msg, wp, lp);
    };
    match msg {
        WM_ICON => {
            match (lp as u32) & 0xffff {
                NIN_SELECT | NIN_KEYSELECT => open(tray),
                WM_CONTEXTMENU => menu(w, tray),
                _ => {}
            }
            0
        }
        WM_TIMER => {
            windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(w, ICON_ID as usize);
            if !tray.shown.load(SeqCst) {
                show(w);
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(w);
            0
        }
        WM_DESTROY => {
            Shell_NotifyIconW(NIM_DELETE, &data(w));
            set_visible(false);
            DestroyIcon(tray.icon.load(SeqCst) as HICON);
            PostQuitMessage(0);
            0
        }
        _ if msg == tray.taskbar_created.load(SeqCst) && msg != 0 => {
            show(w);
            0
        }
        _ => DefWindowProcW(w, msg, wp, lp),
    }
}
