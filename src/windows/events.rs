//! Native Windows notifications (foreground changes, session lock, suspend).
//!
//! A dedicated thread owns a hidden top-level window and a WinEvent hook. Events
//! are forwarded to the tracker so it can react immediately instead of polling.

use anyhow::Result;
use crossbeam_channel::Sender;
use std::sync::OnceLock;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostQuitMessage,
    RegisterClassW, TranslateMessage, EVENT_SYSTEM_FOREGROUND, MSG, WINDOW_EX_STYLE, WINDOW_STYLE,
    WINEVENT_OUTOFCONTEXT, WNDCLASSW, WS_POPUP,
};

const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const WM_POWERBROADCAST: u32 = 0x0218;
const PBT_APMSUSPEND: usize = 0x0004;
const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
const WTS_SESSION_LOCK: usize = 0x7;
const WTS_SESSION_UNLOCK: usize = 0x8;
const WTS_SESSION_LOGOFF: usize = 0x6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemEvent {
    ForegroundChanged,
    SessionLocked,
    SessionUnlocked,
    Suspended,
    Resumed,
}

static EVENT_SENDER: OnceLock<Sender<SystemEvent>> = OnceLock::new();

fn emit(event: SystemEvent) {
    if let Some(sender) = EVENT_SENDER.get() {
        let _ = sender.send(event);
    }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    emit(SystemEvent::ForegroundChanged);
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_WTSSESSION_CHANGE => match wparam.0 {
            WTS_SESSION_LOCK | WTS_SESSION_LOGOFF => emit(SystemEvent::SessionLocked),
            WTS_SESSION_UNLOCK => emit(SystemEvent::SessionUnlocked),
            _ => {}
        },
        WM_POWERBROADCAST => match wparam.0 {
            PBT_APMSUSPEND => emit(SystemEvent::Suspended),
            PBT_APMRESUMEAUTOMATIC => emit(SystemEvent::Resumed),
            _ => {}
        },
        windows::Win32::UI::WindowsAndMessaging::WM_DESTROY => PostQuitMessage(0),
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Starts the native event listener thread. Safe to call once per process.
pub fn start_listener(sender: Sender<SystemEvent>) -> Result<()> {
    if EVENT_SENDER.set(sender).is_err() {
        return Ok(());
    }

    std::thread::Builder::new()
        .name("chronos-events".into())
        .spawn(|| {
            unsafe {
                let instance = match GetModuleHandleW(None) {
                    Ok(h) => h,
                    Err(err) => {
                        log::error!("event listener: no module handle: {err}");
                        return;
                    }
                };
                let class_name = w!("Chronos.NativeEvents");
                let window_class = WNDCLASSW {
                    lpfnWndProc: Some(window_proc),
                    hInstance: instance.into(),
                    lpszClassName: class_name,
                    ..Default::default()
                };
                if RegisterClassW(&window_class) == 0 {
                    log::warn!("event listener: RegisterClassW failed");
                    return;
                }

                let hwnd = match CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    class_name,
                    w!("Chronos Events"),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    Some(instance.into()),
                    None,
                ) {
                    Ok(hwnd) => hwnd,
                    Err(err) => {
                        log::error!("event listener: CreateWindowExW failed: {err}");
                        return;
                    }
                };

                if let Err(err) = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) {
                    log::warn!("WTSRegisterSessionNotification failed: {err}");
                }

                let hook = SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                );
                if hook.is_invalid() {
                    log::warn!("SetWinEventHook failed; falling back to polling");
                }
                log::info!("native event listener ready");

                let mut msg = MSG::default();
                // Blocks until WM_QUIT; a zero return also ends the loop.
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                let _ = WTSRegisterSessionNotification(hwnd, 0);
                let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
            }
        })
        .map_err(|e| anyhow::anyhow!("spawning event listener thread: {e}"))?;
    Ok(())
}

/// Placeholder so the module is usable on non-Windows builds during analysis.
pub fn dummy_class_name() -> PCWSTR {
    w!("Chronos.NativeEvents")
}

#[allow(dead_code)]
fn _assert_send(_: WINDOW_STYLE) {}
