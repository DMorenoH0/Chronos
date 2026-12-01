//! Foreground window queries.

use super::windows_enum::{window_class, window_title, WindowInfo};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// Current foreground window, if it belongs to another process.
pub fn foreground_window() -> Option<WindowInfo> {
    let hwnd: HWND = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    let class = window_class(hwnd);
    if matches!(
        class.as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    ) {
        return None;
    }
    Some(WindowInfo {
        hwnd: hwnd.0 as isize,
        pid,
        title: window_title(hwnd),
        cloaked: false,
        minimized: false,
    })
}

pub fn foreground_pid() -> Option<u32> {
    foreground_window().map(|w| w.pid)
}

/// Milliseconds since the last user input (keyboard or mouse).
pub fn idle_millis() -> u32 {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe {
        if GetLastInputInfo(&mut info).as_bool() {
            GetTickCount().wrapping_sub(info.dwTime)
        } else {
            0
        }
    }
}
