use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{CreateBitmap, DeleteObject},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

use super::look::Accent;

// winresource embeds assets/rustemudroid.ico under group icon resource ID 1.
// Windows queries separate icons for the caption and the taskbar / Alt+Tab.
const SIZES: [(usize, SYSTEM_METRICS_INDEX, SYSTEM_METRICS_INDEX); 2] = [
    (ICON_SMALL as usize, SM_CXSMICON, SM_CYSMICON),
    (ICON_BIG as usize, SM_CXICON, SM_CYICON),
];

fn window(ctx: &eframe::CreationContext<'_>) -> Option<HWND> {
    let RawWindowHandle::Win32(handle) = ctx.window_handle().ok()?.as_raw() else {
        return None;
    };
    Some(handle.hwnd.get() as HWND)
}

/// The icons embedded in the executable, at the sizes Windows asks for.
fn embedded() -> Option<[(usize, HICON); 2]> {
    // SAFETY: plain resource loads; shared handles stay valid for the life
    // of the module.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let icons = SIZES.map(|(kind, width, height)| {
            let icon = LoadImageW(
                module,
                std::ptr::without_provenance(1),
                IMAGE_ICON,
                GetSystemMetrics(width),
                GetSystemMetrics(height),
                LR_SHARED,
            );
            (kind, icon as HICON)
        });
        icons
            .iter()
            .all(|(_, icon)| !icon.is_null())
            .then_some(icons)
    }
}

/// An icon made from straight RGBA pixels, `size` × `size`; destroy it with
/// `DestroyIcon` once nothing shows it.
pub(crate) fn from_rgba(rgba: &[u8], size: u32) -> Option<HICON> {
    // SAFETY: GDI objects made, used and deleted here; the pixel buffers
    // outlive the calls that copy them.
    unsafe {
        // Windows wants blue, green, red, alpha.
        let bgra: Vec<u8> = rgba
            .chunks_exact(4)
            .flat_map(|pixel| [pixel[2], pixel[1], pixel[0], pixel[3]])
            .collect();
        let color = CreateBitmap(size as i32, size as i32, 1, 32, bgra.as_ptr().cast());
        let mask_bits = vec![0u8; (size.div_ceil(16) * 2 * size) as usize];
        let mask = CreateBitmap(size as i32, size as i32, 1, 1, mask_bits.as_ptr().cast());
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(color);
        DeleteObject(mask);
        (!icon.is_null()).then_some(icon)
    }
}

/// The caption and taskbar icons of a window, in the accent shown: the
/// embedded icons for the original colours, icons made from the recoloured
/// art for the others (made once per accent, destroyed with the window's
/// app).
pub(crate) struct WindowIcon {
    /// The window, kept as a number so the app is not tied to a thread.
    window: isize,
    shown: Option<Accent>,
    made: Vec<(Accent, [isize; 2])>,
}

impl WindowIcon {
    /// Puts the embedded icons on the window.
    pub(crate) fn new(ctx: &eframe::CreationContext<'_>) -> Option<Self> {
        let mut icon = Self {
            window: window(ctx)? as isize,
            shown: None,
            made: Vec::new(),
        };
        icon.set(Accent::default());
        Some(icon)
    }

    pub(crate) fn show(&mut self, _ctx: &eframe::egui::Context, accent: Accent) {
        if self.shown != Some(accent) {
            self.set(accent);
        }
    }

    fn set(&mut self, accent: Accent) {
        let icons = if accent == Accent::default() {
            embedded().map(|icons| icons.map(|(_, icon)| icon as isize))
        } else {
            self.made(accent)
        };
        let Some(icons) = icons else {
            return;
        };
        for ((kind, _, _), icon) in SIZES.into_iter().zip(icons) {
            // SAFETY: a message to this app's own window; the icons stay
            // valid while it shows them.
            unsafe {
                SendMessageW(self.window as HWND, WM_SETICON, kind, icon);
            }
        }
        self.shown = Some(accent);
    }

    fn made(&mut self, accent: Accent) -> Option<[isize; 2]> {
        if let Some((_, icons)) = self.made.iter().find(|(made, _)| *made == accent) {
            return Some(*icons);
        }
        let mut icons = [0isize; 2];
        for (slot, (_, width, _)) in icons.iter_mut().zip(SIZES) {
            // SAFETY: a plain query.
            let size = unsafe { GetSystemMetrics(width) }.max(16) as u32;
            match from_rgba(&super::brand::icon_rgba(size, accent), size) {
                Some(icon) => *slot = icon as isize,
                None => {
                    destroy(&icons);
                    return None;
                }
            }
        }
        self.made.push((accent, icons));
        Some(icons)
    }
}

fn destroy(icons: &[isize]) {
    for &icon in icons.iter().filter(|icon| **icon != 0) {
        // SAFETY: icons this app made and no window shows any more.
        unsafe { DestroyIcon(icon as HICON) };
    }
}

impl Drop for WindowIcon {
    fn drop(&mut self) {
        if self.made.is_empty() {
            return;
        }
        // The embedded icons go back before the made ones are destroyed.
        self.set(Accent::default());
        for (_, icons) in &self.made {
            destroy(icons);
        }
    }
}

#[cfg(test)]
pub(super) fn matches_brand(ctx: &eframe::CreationContext<'_>) -> bool {
    window(ctx).zip(embedded()).is_some_and(|(hwnd, icons)| {
        icons
            .into_iter()
            .all(|(size, icon)| unsafe { SendMessageW(hwnd, WM_GETICON, size, 0) == icon as isize })
    })
}

/// The pixels of an icon, straight RGBA, and its size.
#[cfg(test)]
pub(crate) fn pixels(icon: HICON) -> Option<(u32, u32, Vec<u8>)> {
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, GetDC, GetDIBits, GetObjectW,
        ReleaseDC,
    };
    // SAFETY: plain queries on an icon and the bitmaps its info hands over,
    // which are deleted here.
    unsafe {
        let mut info: ICONINFO = std::mem::zeroed();
        if GetIconInfo(icon, &mut info) == 0 {
            return None;
        }
        let mut bitmap: BITMAP = std::mem::zeroed();
        GetObjectW(
            info.hbmColor,
            size_of::<BITMAP>() as i32,
            (&mut bitmap as *mut BITMAP).cast(),
        );
        let (width, height) = (bitmap.bmWidth, bitmap.bmHeight);
        let mut header: BITMAPINFO = std::mem::zeroed();
        header.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut bgra = vec![0u8; (width * height * 4) as usize];
        let screen = GetDC(std::ptr::null_mut());
        let lines = GetDIBits(
            screen,
            info.hbmColor,
            0,
            height as u32,
            bgra.as_mut_ptr().cast(),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(std::ptr::null_mut(), screen);
        DeleteObject(info.hbmColor);
        DeleteObject(info.hbmMask);
        (lines == height).then(|| {
            let rgba = bgra
                .chunks_exact(4)
                .flat_map(|pixel| [pixel[2], pixel[1], pixel[0], pixel[3]])
                .collect();
            (width as u32, height as u32, rgba)
        })
    }
}

/// The window of a test, as a number.
#[cfg(test)]
pub(super) fn handle(ctx: &eframe::CreationContext<'_>) -> Option<isize> {
    window(ctx).map(|window| window as isize)
}

/// The caption and taskbar icons `window` shows now.
#[cfg(test)]
pub(super) fn shown(window: isize) -> [HICON; 2] {
    SIZES.map(|(kind, _, _)| unsafe { SendMessageW(window as HWND, WM_GETICON, kind, 0) } as HICON)
}
