//! Extraction of real application icons, encoded as PNG for persistence.

use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, DrawIconEx, GetClassLongPtrW, SendMessageTimeoutW, DI_NORMAL, GCLP_HICON,
    GCLP_HICONSM, HICON, ICON_BIG, ICON_SMALL, SMTO_ABORTIFHUNG, WM_GETICON,
};

#[derive(Debug, Clone)]
pub struct IconImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl IconImage {
    pub fn to_png(&self) -> Option<Vec<u8>> {
        let image = image::RgbaImage::from_raw(self.width, self.height, self.rgba.clone())?;
        let mut out = std::io::Cursor::new(Vec::new());
        image.write_to(&mut out, image::ImageFormat::Png).ok()?;
        Some(out.into_inner())
    }
}

/// Icons obtained from a window class or `WM_GETICON` are owned by the target
/// process and must not be destroyed by us.
struct IconHandle {
    icon: HICON,
    owned: bool,
}

impl Drop for IconHandle {
    fn drop(&mut self) {
        if self.owned && !self.icon.0.is_null() {
            unsafe {
                let _ = DestroyIcon(self.icon);
            }
        }
    }
}

fn icon_from_window(hwnd: windows::Win32::Foundation::HWND) -> Option<IconHandle> {
    unsafe {
        for (msg_icon, class_icon) in [(ICON_BIG, GCLP_HICON), (ICON_SMALL, GCLP_HICONSM)] {
            let mut result: usize = 0;
            let _ = SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                windows::Win32::Foundation::WPARAM(msg_icon as usize),
                windows::Win32::Foundation::LPARAM(0),
                SMTO_ABORTIFHUNG,
                120,
                Some(&mut result),
            );
            if result != 0 {
                return Some(IconHandle {
                    icon: HICON(result as *mut std::ffi::c_void),
                    owned: false,
                });
            }
            let class_result = GetClassLongPtrW(hwnd, class_icon);
            if class_result != 0 {
                return Some(IconHandle {
                    icon: HICON(class_result as *mut std::ffi::c_void),
                    owned: false,
                });
            }
        }
    }
    None
}

fn icon_from_path(path: &Path) -> Option<IconHandle> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut info = SHFILEINFOW::default();
    let ok = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if ok == 0 || info.hIcon.0.is_null() {
        return None;
    }
    Some(IconHandle {
        icon: info.hIcon,
        owned: true,
    })
}

/// Renders an `HICON` into straight-alpha RGBA using a 32bpp DIB section.
fn render_icon(icon: HICON, size: u32) -> Option<IconImage> {
    if icon.0.is_null() || size == 0 {
        return None;
    }
    unsafe {
        let screen = GetDC(None);
        if screen.0.is_null() {
            return None;
        }
        let dc = CreateCompatibleDC(Some(screen));
        if dc.0.is_null() {
            ReleaseDC(None, screen);
            return None;
        }

        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };

        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let Ok(dib) = dib else {
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            return None;
        };
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(dib.0));
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            return None;
        }

        let previous = SelectObject(dc, HGDIOBJ(dib.0));
        // Clear the surface so fully transparent icons stay transparent.
        std::ptr::write_bytes(bits as *mut u8, 0, (size * size * 4) as usize);
        let _ = DrawIconEx(dc, 0, 0, icon, size as i32, size as i32, 0, None, DI_NORMAL);
        SelectObject(dc, previous);

        let raw = std::slice::from_raw_parts(bits as *const u8, (size * size * 4) as usize);
        let mut rgba = Vec::with_capacity(raw.len());
        let mut has_alpha = false;
        for pixel in raw.chunks_exact(4) {
            let (b, g, r, a) = (pixel[0], pixel[1], pixel[2], pixel[3]);
            if a != 0 {
                has_alpha = true;
            }
            rgba.extend_from_slice(&[r, g, b, a]);
        }

        let _ = DeleteObject(HGDIOBJ(dib.0));
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);

        if !has_alpha {
            // Opaque legacy icon: force full alpha.
            for pixel in rgba.chunks_exact_mut(4) {
                pixel[3] = 255;
            }
        } else {
            // DrawIconEx produces premultiplied alpha; convert to straight alpha.
            for pixel in rgba.chunks_exact_mut(4) {
                let a = pixel[3] as u32;
                if a > 0 && a < 255 {
                    for channel in &mut pixel[..3] {
                        let value = (*channel as u32 * 255 + a / 2) / a;
                        *channel = value.min(255) as u8;
                    }
                }
            }
        }

        Some(IconImage {
            width: size,
            height: size,
            rgba,
        })
    }
}

/// Real icon of a window, falling back to the executable icon.
pub fn icon_for_window(
    hwnd: windows::Win32::Foundation::HWND,
    exe_path: Option<&Path>,
    size: u32,
) -> Option<IconImage> {
    if let Some(handle) = icon_from_window(hwnd) {
        if let Some(image) = render_icon(handle.icon, size) {
            if image.rgba.chunks_exact(4).any(|p| p[3] != 0) {
                return Some(image);
            }
        }
    }
    exe_path.and_then(|path| icon_for_path(path, size))
}

pub fn icon_for_path(path: &Path, size: u32) -> Option<IconImage> {
    let handle = icon_from_path(path)?;
    render_icon(handle.icon, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn can_extract_icon_from_known_binary() {
        let exe = std::env::current_exe().unwrap();
        let icon = icon_for_path(&exe, 48);
        assert!(icon.is_some(), "test binary should expose an icon");
        let icon = icon.unwrap();
        assert_eq!(icon.rgba.len(), 48 * 48 * 4);
        assert!(icon.rgba.chunks_exact(4).any(|p| p[3] > 0));
        assert!(icon.to_png().is_some());
    }
}
