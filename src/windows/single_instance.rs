//! Single-instance guard with cross-process activation.

use anyhow::Result;
use std::sync::Arc;
use windows::core::w;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
    INFINITE,
};

const MUTEX_NAME: windows::core::PCWSTR = w!("Local\\Chronos.SingleInstance");
const EVENT_NAME: windows::core::PCWSTR = w!("Local\\Chronos.Activate");

pub struct InstanceGuard {
    mutex: HANDLE,
    event: HANDLE,
}

// Handles are just kernel object references; moving them between threads is safe
// as long as they are not duplicated/destroyed concurrently (this type only
// closes them on drop, on the owning thread).
unsafe impl Send for InstanceGuard {}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.mutex.0.is_null() {
                let _ = CloseHandle(self.mutex);
            }
            if !self.event.0.is_null() {
                let _ = CloseHandle(self.event);
            }
        }
    }
}

pub enum InstanceStatus {
    Primary(InstanceGuard),
    Secondary,
}

pub fn acquire() -> InstanceStatus {
    unsafe {
        let mutex = match CreateMutexW(None, false, MUTEX_NAME) {
            Ok(handle) => handle,
            Err(err) => {
                log::warn!("CreateMutexW failed ({err}); continuing as primary");
                return InstanceStatus::Primary(InstanceGuard {
                    mutex: HANDLE::default(),
                    event: HANDLE::default(),
                });
            }
        };
        let already_running = GetLastError() == ERROR_ALREADY_EXISTS;
        if already_running {
            let _ = CloseHandle(mutex);
            return InstanceStatus::Secondary;
        }
        let event = CreateEventW(None, false, false, EVENT_NAME).unwrap_or_default();
        InstanceStatus::Primary(InstanceGuard { mutex, event })
    }
}

/// Signals the running instance to show its window.
pub fn notify_primary() -> bool {
    unsafe {
        let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, EVENT_NAME) else {
            return false;
        };
        let ok = SetEvent(event).is_ok();
        let _ = CloseHandle(event);
        ok
    }
}

/// Spawns a thread that invokes `on_activate` whenever another instance starts.
pub fn spawn_activation_listener<F>(on_activate: F) -> Result<()>
where
    F: Fn() + Send + Sync + 'static,
{
    let callback = Arc::new(on_activate);
    std::thread::Builder::new()
        .name("chronos-activation".into())
        .spawn(move || unsafe {
            let Ok(event) = CreateEventW(None, false, false, EVENT_NAME) else {
                log::warn!("activation listener: CreateEventW failed");
                return;
            };
            loop {
                let result = WaitForSingleObject(event, INFINITE);
                if result == WAIT_OBJECT_0 {
                    callback();
                } else {
                    log::warn!("activation listener stopped: {result:?}");
                    break;
                }
            }
        })
        .map_err(|e| anyhow::anyhow!("spawning activation listener: {e}"))?;
    Ok(())
}
