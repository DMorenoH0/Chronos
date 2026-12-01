//! Enumeration of user-visible top-level windows.

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, GWL_EXSTYLE, GW_OWNER,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

#[derive(Debug, Clone)]
pub struct WindowInfo {
    /// Raw `HWND` value (handles are not `Send`, so the UI layer keeps an integer).
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    pub cloaked: bool,
    pub minimized: bool,
}

impl WindowInfo {
    pub fn handle(&self) -> HWND {
        HWND(self.hwnd as *mut std::ffi::c_void)
    }
}

const SHELL_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
];

pub fn window_title(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len as usize).saturating_add(1)];
    let copied = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..copied as usize])
        .trim()
        .to_string()
}

pub fn window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
    }
}

/// Window size is used to discard invisible helper windows that still report as
/// visible (some launchers create 1x1 "windows").
fn has_meaningful_bounds(hwnd: HWND) -> bool {
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        return false;
    }
    (rect.right - rect.left) >= 40 && (rect.bottom - rect.top) >= 30
}

fn is_candidate(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if ex_style & WS_EX_TOOLWINDOW.0 != 0 && ex_style & WS_EX_APPWINDOW.0 == 0 {
            return false;
        }
        let owned = GetWindow(hwnd, GW_OWNER).is_ok();
        if owned && ex_style & WS_EX_APPWINDOW.0 == 0 {
            return false;
        }
        if SHELL_CLASSES.contains(&window_class(hwnd).as_str()) {
            return false;
        }
        true
    }
}

unsafe extern "system" fn enum_callback(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    let windows = &mut *(lparam.0 as *mut Vec<WindowInfo>);
    if is_candidate(hwnd) {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 && pid != std::process::id() {
            let title = window_title(hwnd);
            if !title.is_empty() {
                let cloaked = is_cloaked(hwnd);
                if cloaked || has_meaningful_bounds(hwnd) {
                    windows.push(WindowInfo {
                        hwnd: hwnd.0 as isize,
                        pid,
                        title,
                        cloaked,
                        minimized: IsIconic(hwnd).as_bool(),
                    });
                }
            }
        }
    }
    windows::core::BOOL(1)
}

/// All visible top-level windows that belong to user applications.
pub fn open_windows() -> Vec<WindowInfo> {
    let mut windows: Vec<WindowInfo> = Vec::with_capacity(64);
    unsafe {
        let _ = EnumWindows(
            Some(enum_callback),
            LPARAM(&mut windows as *mut Vec<WindowInfo> as isize),
        );
    }
    windows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumeration_does_not_panic() {
        let windows = open_windows();
        assert!(windows.len() < 10_000);
        for window in &windows {
            assert!(!window.title.is_empty());
        }
    }
}
