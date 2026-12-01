//! "Start with Windows" via the per-user Run key (no admin rights required).

use anyhow::{Context, Result};
use std::os::windows::ffi::OsStrExt;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: PCWSTR = w!("Chronos");

fn open_run_key(access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Result<HKEY> {
    let mut key = HKEY::default();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, access, &mut key) };
    if status != ERROR_SUCCESS {
        anyhow::bail!("RegOpenKeyExW failed: {status:?}");
    }
    Ok(key)
}

fn command_line() -> Result<String> {
    let exe = std::env::current_exe().context("resolving current executable")?;
    Ok(format!("\"{}\" --minimized", exe.display()))
}

pub fn is_enabled() -> bool {
    unsafe {
        let Ok(key) = open_run_key(KEY_QUERY_VALUE) else {
            return false;
        };
        let mut size: u32 = 0;
        let status = RegQueryValueExW(key, VALUE_NAME, None, None, None, Some(&mut size));
        let _ = RegCloseKey(key);
        status == ERROR_SUCCESS && size > 0
    }
}

pub fn set_enabled(enabled: bool) -> Result<()> {
    unsafe {
        let key = open_run_key(KEY_SET_VALUE)?;
        let status = if enabled {
            let command = command_line()?;
            let wide: Vec<u16> = std::ffi::OsStr::new(&command)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let bytes = std::slice::from_raw_parts(
                wide.as_ptr() as *const u8,
                wide.len() * std::mem::size_of::<u16>(),
            );
            RegSetValueExW(key, VALUE_NAME, None, REG_SZ, Some(bytes))
        } else {
            let status = RegDeleteValueW(key, VALUE_NAME);
            if status == ERROR_FILE_NOT_FOUND {
                ERROR_SUCCESS
            } else {
                status
            }
        };
        let _ = RegCloseKey(key);
        if status != WIN32_ERROR(0) {
            anyhow::bail!("registry update failed: {status:?}");
        }
    }
    Ok(())
}
