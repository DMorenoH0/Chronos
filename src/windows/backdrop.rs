//! Native window composition: Mica / Mica Alt / Acrylic backdrop, dark title bar
//! and rounded corners. Windhawk backdrop mods compose with these attributes.

use crate::config::BackdropMode;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::UI::Controls::MARGINS;

const DWMSBT_NONE: u32 = 1;
const DWMSBT_MAINWINDOW: u32 = 2;
const DWMSBT_TRANSIENTWINDOW: u32 = 3;
const DWMSBT_TABBEDWINDOW: u32 = 4;
const DWMWCP_ROUND: u32 = 2;

fn set_attribute(
    hwnd: HWND,
    attribute: windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE,
    value: &u32,
) {
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            attribute,
            value as *const u32 as *const std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

/// Applies backdrop + rounded corners. Returns the backdrop that was requested.
pub fn apply(hwnd: HWND, mode: BackdropMode, dark: bool) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let dark_flag: u32 = u32::from(dark);
    set_attribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark_flag);
    set_attribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND);

    let backdrop = match mode {
        BackdropMode::None => DWMSBT_NONE,
        BackdropMode::Mica => DWMSBT_MAINWINDOW,
        BackdropMode::MicaAlt => DWMSBT_TABBEDWINDOW,
        // Windows 11 exposes acrylic through the transient backdrop; legacy
        // SetWindowCompositionAttribute acrylic is not composited reliably.
        BackdropMode::Acrylic => DWMSBT_TRANSIENTWINDOW,
    };
    set_attribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &backdrop);

    if !matches!(mode, BackdropMode::None) {
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        unsafe {
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
    }
    true
}

pub fn set_dark_titlebar(hwnd: HWND, dark: bool) {
    let value: u32 = u32::from(dark);
    set_attribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &value);
}
