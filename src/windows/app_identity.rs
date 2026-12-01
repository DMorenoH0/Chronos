//! Application identity: turns a window/process into a *single* user-facing app.
//!
//! Win32 apps are keyed by their executable path (so all Chrome child processes
//! collapse into one app). UWP apps are keyed by their AppUserModelID. Helper
//! processes (WebView2, ApplicationFrameHost, …) are attributed to the owning
//! application by walking the parent process chain.

use super::process_info::{self, FileMeta, ProcEntry};
use super::windows_enum::WindowInfo;
use crate::config::Settings;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::PropertiesSystem::SHGetPropertyStoreForWindow;

/// Executables that must never appear as standalone applications.
const SYSTEM_PROCESSES: &[&str] = &[
    "system",
    "registry",
    "idle",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "fontdrvhost.exe",
    "dwm.exe",
    "sihost.exe",
    "taskhostw.exe",
    "ctfmon.exe",
    "explorer.exe",
    "runtimebroker.exe",
    "searchhost.exe",
    "searchapp.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "textinputhost.exe",
    "lockapp.exe",
    "widgets.exe",
    "widgetservice.exe",
    "securityhealthsystray.exe",
    "securityhealthservice.exe",
    "msmpeng.exe",
    "mpdefendercoreservice.exe",
    "backgroundtaskhost.exe",
    "applicationframehost.exe",
    "wudfhost.exe",
    "conhost.exe",
    "dllhost.exe",
    "taskmgr.exe",
    "chronos.exe",
];

/// Applications that live in the system directory but are legitimately used.
const SYSTEM_DIR_USER_APPS: &[&str] = &[
    "notepad.exe",
    "mspaint.exe",
    "charmap.exe",
    "snippingtool.exe",
    "magnify.exe",
    "narrator.exe",
    "osk.exe",
    "dxdiag.exe",
    "msconfig.exe",
    "regedit.exe",
    "cmd.exe",
    "powershell.exe",
    "windowsterminal.exe",
    "wt.exe",
];

/// Helper hosts that should be attributed to their parent application.
const HELPER_PROCESSES: &[&str] = &[
    "applicationframehost.exe",
    "msedgewebview2.exe",
    "webviewhost.exe",
    "pwsh.exe",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedApp {
    pub app_id: String,
    pub name: String,
    pub exe_path: Option<String>,
    pub exe_name: Option<String>,
    pub is_uwp: bool,
}

pub struct IdentityResolver {
    settings: Settings,
    meta_cache: HashMap<String, FileMeta>,
    windows_dir: Option<PathBuf>,
}

impl IdentityResolver {
    pub fn new(settings: Settings) -> Self {
        let windows_dir = std::env::var("SystemRoot").ok().map(PathBuf::from);
        Self {
            settings,
            meta_cache: HashMap::new(),
            windows_dir,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn set_settings(&mut self, settings: Settings) {
        self.settings = settings;
        self.meta_cache.clear();
    }

    fn meta_for(&mut self, path: &Path) -> FileMeta {
        let key = path.to_string_lossy().to_lowercase();
        if let Some(meta) = self.meta_cache.get(&key) {
            return meta.clone();
        }
        let meta = process_info::file_meta(path);
        // Bound the cache: applications come and go, metadata never changes.
        if self.meta_cache.len() > 256 {
            self.meta_cache.clear();
        }
        self.meta_cache.insert(key, meta.clone());
        meta
    }

    pub fn is_system_exe(&self, exe_name: &str, path: &Path) -> bool {
        if !self.settings.exclude_system_apps {
            return false;
        }
        let lower = exe_name.to_lowercase();
        if SYSTEM_PROCESSES.contains(&lower.as_str()) {
            return true;
        }
        if SYSTEM_DIR_USER_APPS.contains(&lower.as_str()) {
            return false;
        }
        if let Some(windows) = &self.windows_dir {
            let win_lower = windows.to_string_lossy().to_lowercase();
            let path_lower = path.to_string_lossy().to_lowercase();
            if path_lower.starts_with(&win_lower) {
                // Anything under the Windows directory that is not a known user
                // application is an OS component.
                return true;
            }
        }
        false
    }

    fn is_excluded(&self, app_id: &str, exe_name: Option<&str>) -> bool {
        self.settings.is_excluded(app_id, exe_name)
    }

    /// Resolve the app that owns a given process, following helper hosts up the
    /// process tree.
    pub fn resolve_pid(
        &mut self,
        pid: u32,
        procs: &HashMap<u32, ProcEntry>,
    ) -> Option<ResolvedApp> {
        let owner_pid = if self.settings.group_child_processes {
            follow_helpers(pid, procs)
        } else {
            pid
        };
        let path = process_info::process_image_path(owner_pid)
            .or_else(|| process_info::process_image_path(pid))?;
        self.resolve_path(&path)
    }

    pub fn resolve_path(&mut self, path: &Path) -> Option<ResolvedApp> {
        let exe_name = process_info::exe_file_name(path)?;
        if self.is_system_exe(&exe_name, path) {
            return None;
        }
        if let Ok(current) = std::env::current_exe() {
            if current
                .to_string_lossy()
                .eq_ignore_ascii_case(&path.to_string_lossy())
            {
                return None;
            }
        }

        let meta = self.meta_for(path);
        let name = display_name(&meta, &exe_name, path);
        let app_id = path.to_string_lossy().to_lowercase();
        if self.is_excluded(&app_id, Some(&exe_name)) {
            return None;
        }
        Some(ResolvedApp {
            app_id,
            name,
            exe_path: Some(path.to_string_lossy().to_string()),
            exe_name: Some(exe_name),
            is_uwp: false,
        })
    }

    /// Resolve a window, preferring its AppUserModelID for UWP apps.
    pub fn resolve_window(
        &mut self,
        window: &WindowInfo,
        procs: &HashMap<u32, ProcEntry>,
    ) -> Option<ResolvedApp> {
        let hwnd = HWND(window.hwnd as *mut std::ffi::c_void);
        let path = process_info::process_image_path(window.pid);
        let exe_name = path
            .as_deref()
            .and_then(process_info::exe_file_name)
            .unwrap_or_default();

        let is_host = matches!(
            exe_name.as_str(),
            "applicationframehost.exe" | "windows.ui.core.corewindow"
        );
        if is_host || path.is_none() {
            if let Some(aumid) = window_aumid(hwnd) {
                return self.resolve_uwp(&aumid, &window.title);
            }
            if is_host {
                // System frame host without a resolvable package: ignore.
                return None;
            }
        }

        self.resolve_pid(window.pid, procs).map(|mut app| {
            // For UWP windows that are not hosted by ApplicationFrameHost, try
            // the window's AUMID to get a stable identity.
            if app.name.is_empty() {
                app.name = process_info::prettify_stem(&exe_name);
            }
            app
        })
    }

    fn resolve_uwp(&mut self, aumid: &str, title: &str) -> Option<ResolvedApp> {
        let aumid = aumid.trim();
        if aumid.is_empty() {
            return None;
        }
        let app_id = format!("uwp:{}", aumid.to_lowercase());
        if self.is_excluded(&app_id, None) {
            return None;
        }
        let name = if !title.is_empty() {
            title.to_string()
        } else {
            aumid
                .split('!')
                .next()
                .unwrap_or(aumid)
                .split('_')
                .next()
                .unwrap_or(aumid)
                .to_string()
        };
        Some(ResolvedApp {
            app_id,
            name,
            exe_path: None,
            exe_name: None,
            is_uwp: true,
        })
    }
}

fn display_name(meta: &FileMeta, exe_name: &str, path: &Path) -> String {
    let generic = |text: &str| {
        let lower = text.to_lowercase();
        lower.contains("windows") && lower.contains("operating system")
    };
    if !meta.description.is_empty() && !generic(&meta.description) {
        return meta.description.clone();
    }
    if !meta.product.is_empty() && !generic(&meta.product) {
        return meta.product.clone();
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| exe_name.trim_end_matches(".exe").to_string());
    process_info::prettify_stem(&stem)
}

fn follow_helpers(pid: u32, procs: &HashMap<u32, ProcEntry>) -> u32 {
    let mut current = pid;
    for _ in 0..6 {
        let Some(entry) = procs.get(&current) else {
            break;
        };
        let name = entry.exe_name.to_lowercase();
        if !HELPER_PROCESSES.contains(&name.as_str()) {
            break;
        }
        match procs.get(&entry.parent_pid) {
            Some(parent) if parent.pid != 0 && parent.pid != current => current = parent.pid,
            _ => break,
        }
    }
    current
}

/// Reads `PKEY_AppUserModel_ID` from a window property store.
pub fn window_aumid(hwnd: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let string = PropVariantToStringAlloc(&value).ok()?;
        let text = string.to_string().ok()?;
        CoTaskMemFree(Some(string.0 as *const std::ffi::c_void));
        let text = text.trim().to_string();
        (!text.is_empty()).then_some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(pid: u32, parent_pid: u32, exe: &str) -> ProcEntry {
        ProcEntry {
            pid,
            parent_pid,
            exe_name: exe.to_string(),
        }
    }

    #[test]
    fn helper_processes_are_attributed_to_parent() {
        let mut procs = HashMap::new();
        procs.insert(10, entry(10, 1, "explorer.exe"));
        procs.insert(20, entry(20, 10, "MyApp.exe"));
        procs.insert(30, entry(30, 20, "msedgewebview2.exe"));
        procs.insert(40, entry(40, 30, "msedgewebview2.exe"));
        assert_eq!(follow_helpers(40, &procs), 20);
        assert_eq!(follow_helpers(20, &procs), 20);
    }

    #[test]
    fn helper_without_parent_stays_itself() {
        let mut procs = HashMap::new();
        procs.insert(30, entry(30, 999, "msedgewebview2.exe"));
        assert_eq!(follow_helpers(30, &procs), 30);
    }

    #[test]
    fn system_processes_are_filtered() {
        let resolver = IdentityResolver::new(Settings::default());
        assert!(
            resolver.is_system_exe("svchost.exe", Path::new(r"C:\Windows\System32\svchost.exe"))
        );
        assert!(resolver.is_system_exe("explorer.exe", Path::new(r"C:\Windows\explorer.exe")));
        assert!(
            !resolver.is_system_exe("notepad.exe", Path::new(r"C:\Windows\System32\notepad.exe"))
        );
        assert!(!resolver.is_system_exe(
            "chrome.exe",
            Path::new(r"C:\Program Files\Google\Chrome\Application\chrome.exe")
        ));
    }

    #[test]
    fn exclusions_drop_the_app() {
        let mut settings = Settings::default();
        settings.excluded_apps = vec!["steam.exe".into()];
        let resolver = IdentityResolver::new(settings);
        assert!(resolver.is_excluded("steam", Some("Steam.exe")));
    }
}
