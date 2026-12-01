//! Native process inspection: executable paths, process tree and file metadata.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

fn wide_z(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(std::iter::once(0)).collect()
}

/// Full image path for a process id, or `None` for protected processes.
pub fn process_image_path(pid: u32) -> Option<PathBuf> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        result.ok()?;
        if len == 0 {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(
            &buf[..len as usize],
        )))
    }
}

#[derive(Debug, Clone)]
pub struct ProcEntry {
    pub pid: u32,
    pub parent_pid: u32,
    pub exe_name: String,
}

/// Snapshot of the process tree (pid + parent pid + image name).
pub fn process_snapshot() -> Vec<ProcEntry> {
    let mut out = Vec::with_capacity(256);
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let name_len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                out.push(ProcEntry {
                    pid: entry.th32ProcessID,
                    parent_pid: entry.th32ParentProcessID,
                    exe_name: String::from_utf16_lossy(&entry.szExeFile[..name_len]),
                });
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    out
}

pub fn process_map() -> HashMap<u32, ProcEntry> {
    process_snapshot()
        .into_iter()
        .map(|entry| (entry.pid, entry))
        .collect()
}

#[derive(Debug, Clone, Default)]
pub struct FileMeta {
    pub description: String,
    pub company: String,
    pub product: String,
}

fn query_string(block: &[u8], key: &str) -> Option<String> {
    let wide: Vec<u16> = key.encode_utf16().chain(std::iter::once(0)).collect();
    let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    let mut len: u32 = 0;
    unsafe {
        if !VerQueryValueW(
            block.as_ptr() as *const _,
            PCWSTR(wide.as_ptr()),
            &mut ptr,
            &mut len,
        )
        .as_bool()
            || ptr.is_null()
            || len == 0
        {
            return None;
        }
        let units = (len as usize) / 2;
        let slice = std::slice::from_raw_parts(ptr as *const u16, units);
        let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        let value = String::from_utf16_lossy(&slice[..end]).trim().to_string();
        (!value.is_empty()).then_some(value)
    }
}

/// Reads the version-information strings (description/company) of a binary.
pub fn file_meta(path: &Path) -> FileMeta {
    let mut meta = FileMeta::default();
    let wide = wide_z(path.as_os_str());
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(wide.as_ptr()), None);
        if size == 0 {
            return meta;
        }
        let mut block = vec![0u8; size as usize];
        if GetFileVersionInfoW(
            PCWSTR(wide.as_ptr()),
            None,
            size,
            block.as_mut_ptr() as *mut std::ffi::c_void,
        )
        .is_err()
        {
            return meta;
        }

        // Translation table gives the language/codepage pair used by the strings.
        let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut len: u32 = 0;
        let translation_key: Vec<u16> = "\\VarFileInfo\\Translation\0".encode_utf16().collect();
        let mut language = 0x0409u16;
        let mut codepage = 0x04B0u16;
        if VerQueryValueW(
            block.as_ptr() as *const _,
            PCWSTR(translation_key.as_ptr()),
            &mut ptr,
            &mut len,
        )
        .as_bool()
            && !ptr.is_null()
            && len >= 4
        {
            let pair = std::slice::from_raw_parts(ptr as *const u16, 2);
            language = pair[0];
            codepage = pair[1];
        }

        let base = format!("\\StringFileInfo\\{language:04x}{codepage:04x}\\");
        if let Some(v) = query_string(&block, &format!("{base}FileDescription")) {
            meta.description = v;
        }
        if let Some(v) = query_string(&block, &format!("{base}CompanyName")) {
            meta.company = v;
        }
        if let Some(v) = query_string(&block, &format!("{base}ProductName")) {
            meta.product = v;
        }
    }
    meta
}

/// Whether the given handle still refers to a live process.
pub fn is_process_alive(pid: u32) -> bool {
    unsafe {
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(handle) => {
                let _ = CloseHandle(handle);
                true
            }
            Err(_) => false,
        }
    }
}

pub fn exe_stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}

pub fn exe_file_name(path: &Path) -> Option<String> {
    path.file_name().map(|s| s.to_string_lossy().to_lowercase())
}

/// Turns `some-app` / `SomeApp` into `Some App` for a friendlier fallback name.
pub fn prettify_stem(stem: &str) -> String {
    if stem.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(stem.len() + 4);
    let mut prev_lower = false;
    for (i, ch) in stem.chars().enumerate() {
        if i == 0 {
            out.extend(ch.to_uppercase());
            prev_lower = ch.is_lowercase();
            continue;
        }
        match ch {
            '-' | '_' | '.' => {
                out.push(' ');
                prev_lower = false;
            }
            c if c.is_uppercase() && prev_lower => {
                out.push(' ');
                out.push(c);
                prev_lower = false;
            }
            c => {
                out.push(c);
                prev_lower = c.is_lowercase();
            }
        }
    }
    out
}

/// Handles are not `Send`; this is only used to close them from helper code.
pub fn close_handle(handle: HANDLE) {
    unsafe {
        let _ = CloseHandle(handle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prettifies_executable_stems() {
        assert_eq!(prettify_stem("visual-studio-code"), "Visual studio code");
        assert_eq!(prettify_stem("GoogleChrome"), "Google Chrome");
        assert_eq!(prettify_stem("notepad"), "Notepad");
    }

    #[test]
    fn current_process_is_visible_in_snapshot() {
        let snapshot = process_map();
        assert!(snapshot.contains_key(&std::process::id()));
    }
}
