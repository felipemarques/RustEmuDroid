//! A live DWM thumbnail of the engine's own window inside a client window,
//! used by the interactive DWM input experiment.

use std::{
    fmt, io,
    mem::size_of,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr,
};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT, SIZE, WAIT_TIMEOUT},
    Graphics::{
        Dwm::{
            DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_RECTSOURCE,
            DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE, DWMWA_CLOAKED, DwmGetWindowAttribute,
            DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
            DwmUpdateThumbnailProperties,
        },
        Gdi::ClientToScreen,
    },
    System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        QueryFullProcessImageNameW, WaitForSingleObject,
    },
    UI::{
        HiDpi::{
            DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            SetThreadDpiAwarenessContext,
        },
        WindowsAndMessaging::{
            EnumChildWindows, EnumWindows, GA_ROOT, GW_OWNER, GetAncestor, GetClassNameW,
            GetClientRect, GetWindow, GetWindowThreadProcessId, IsChild, IsIconic, IsWindowVisible,
        },
    },
};

use super::{PreviewRect, process_creation_time};

/// The engine's executable and the class of its render surface.
const ENGINE_EXE: &str = "qemu-system-x86_64.exe";
const ENGINE_SURFACE: &str = "subWin";

#[derive(Debug)]
pub(crate) enum ThumbnailError {
    Win32(&'static str, io::Error),
    Dwm(&'static str, i32),
    InvalidDestination,
    InvalidSource,
    SourceIdentityChanged,
    SourceExited,
    NoSurface,
    AmbiguousSurface,
    SurfaceUnavailable,
    InvalidCrop,
    EmptySlot,
    Detached,
}

impl fmt::Display for ThumbnailError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Win32(api, error) => write!(out, "{api}: {error}"),
            Self::Dwm(api, code) => write!(out, "{api}: HRESULT 0x{:08X}", *code as u32),
            Self::InvalidDestination => out.write_str("The preview window is unavailable"),
            Self::InvalidSource => out.write_str("The selected process is not the engine"),
            Self::SourceIdentityChanged => out.write_str("The verified engine process changed"),
            Self::SourceExited => out.write_str("The selected engine process has exited"),
            Self::NoSurface => out.write_str("The engine has no visible render surface"),
            Self::AmbiguousSurface => {
                out.write_str("The engine has multiple visible render surfaces")
            }
            Self::SurfaceUnavailable => out.write_str("The engine render surface is unavailable"),
            Self::InvalidCrop => out.write_str("The render surface is outside its DWM source"),
            Self::EmptySlot => out.write_str("The preview area has no client pixels"),
            Self::Detached => out.write_str("The DWM thumbnail is detached"),
        }
    }
}

impl std::error::Error for ThumbnailError {}

type Result<T> = std::result::Result<T, ThumbnailError>;

fn from_rect(rect: RECT) -> PreviewRect {
    PreviewRect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

fn as_rect(rect: PreviewRect) -> RECT {
    RECT {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

fn dimensions(rect: PreviewRect) -> (i64, i64) {
    (
        i64::from(rect.right) - i64::from(rect.left),
        i64::from(rect.bottom) - i64::from(rect.top),
    )
}

fn intersect(a: PreviewRect, b: PreviewRect) -> Option<PreviewRect> {
    let rect = PreviewRect {
        left: a.left.max(b.left),
        top: a.top.max(b.top),
        right: a.right.min(b.right),
        bottom: a.bottom.min(b.bottom),
    };
    (rect.left < rect.right && rect.top < rect.bottom).then_some(rect)
}

/// The largest rectangle with the aspect of `source` centred in `slot`.
fn fit(slot: PreviewRect, source: PreviewRect) -> PreviewRect {
    let (width, height) = dimensions(slot);
    let (source_width, source_height) = dimensions(source);
    let scale = (width as f64 / source_width as f64).min(height as f64 / source_height as f64);
    let shown_width = ((source_width as f64 * scale).round() as i64).clamp(1, width);
    let shown_height = ((source_height as f64 * scale).round() as i64).clamp(1, height);
    let left = i64::from(slot.left) + (width - shown_width) / 2;
    let top = i64::from(slot.top) + (height - shown_height) / 2;
    PreviewRect {
        left: left as i32,
        top: top as i32,
        right: (left + shown_width) as i32,
        bottom: (top + shown_height) as i32,
    }
}

fn source_crop(root: PreviewRect, renderer: PreviewRect, size: SIZE) -> Result<PreviewRect> {
    if intersect(root, renderer) != Some(renderer) {
        return Err(ThumbnailError::InvalidCrop);
    }
    // Widen first: monitors to the left of the primary screen can have negative coordinates.
    let relative = |edge: i32, origin: i32, bound: i32| {
        let value = i64::from(edge) - i64::from(origin);
        (0..=i64::from(bound))
            .contains(&value)
            .then_some(value as i32)
    };
    let edges = (
        relative(renderer.left, root.left, size.cx),
        relative(renderer.top, root.top, size.cy),
        relative(renderer.right, root.left, size.cx),
        relative(renderer.bottom, root.top, size.cy),
    );
    match edges {
        (Some(left), Some(top), Some(right), Some(bottom)) => Ok(PreviewRect {
            left,
            top,
            right,
            bottom,
        }),
        _ => Err(ThumbnailError::InvalidCrop),
    }
}

fn last_error(api: &'static str) -> ThumbnailError {
    ThumbnailError::Win32(api, io::Error::last_os_error())
}

fn dwm(api: &'static str, code: i32) -> Result<()> {
    if code < 0 {
        Err(ThumbnailError::Dwm(api, code))
    } else {
        Ok(())
    }
}

struct PhysicalPixels(DPI_AWARENESS_CONTEXT);

impl PhysicalPixels {
    fn enter() -> Result<Self> {
        let previous =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        if previous.is_null() {
            return Err(last_error("SetThreadDpiAwarenessContext"));
        }
        Ok(Self(previous))
    }
}

impl Drop for PhysicalPixels {
    fn drop(&mut self) {
        unsafe { SetThreadDpiAwarenessContext(self.0) };
    }
}

/// A retained handle to the verified source process.
struct Source(OwnedHandle);

impl Source {
    fn open(pid: u32, expected_creation_time: u64, exe_name: &str) -> Result<Self> {
        if pid == 0 || pid == std::process::id() {
            return Err(ThumbnailError::InvalidSource);
        }
        let handle = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            )
        };
        if handle.is_null() {
            return Err(last_error("OpenProcess"));
        }
        let source = Self(unsafe { OwnedHandle::from_raw_handle(handle) });
        source.verify_creation_time(expected_creation_time)?;
        let mut image = vec![0u16; 32768];
        let mut length = image.len() as u32;
        if unsafe {
            QueryFullProcessImageNameW(source.0.as_raw_handle(), 0, image.as_mut_ptr(), &mut length)
        } == 0
        {
            return Err(last_error("QueryFullProcessImageNameW"));
        }
        let image = String::from_utf16_lossy(&image[..length as usize]);
        if !image
            .rsplit(['\\', '/'])
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case(exe_name))
        {
            return Err(ThumbnailError::InvalidSource);
        }
        source.check()?;
        Ok(source)
    }

    fn verify_creation_time(&self, expected: u64) -> Result<()> {
        let actual = process_creation_time(&self.0)
            .map_err(|error| ThumbnailError::Win32("GetProcessTimes", error))?;
        if expected == 0 || actual != expected {
            return Err(ThumbnailError::SourceIdentityChanged);
        }
        Ok(())
    }

    fn check(&self) -> Result<()> {
        if unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) } != WAIT_TIMEOUT {
            return Err(ThumbnailError::SourceExited);
        }
        Ok(())
    }
}

fn window_pid(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

fn is_root(window: HWND) -> bool {
    !window.is_null() && unsafe { GetAncestor(window, GA_ROOT) } == window
}

fn is_source_root(window: HWND, pid: u32) -> bool {
    window_pid(window) == pid
        && is_root(window)
        && unsafe { GetWindow(window, GW_OWNER) }.is_null()
        && unsafe { IsWindowVisible(window) != 0 && IsIconic(window) == 0 }
}

fn is_renderer(window: HWND, pid: u32, class_name: &str) -> bool {
    if window_pid(window) != pid || unsafe { IsWindowVisible(window) } == 0 {
        return false;
    }
    let mut class = [0u16; 32];
    let length = unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) } as usize;
    class
        .get(..length)
        .is_some_and(|name| name.iter().copied().eq(class_name.encode_utf16()))
}

fn find_source(pid: u32, class_name: &'static str) -> Result<(HWND, HWND)> {
    struct Search {
        pid: u32,
        class_name: &'static str,
        root: HWND,
        pairs: Vec<(HWND, HWND)>,
    }
    unsafe extern "system" fn child(window: HWND, context: LPARAM) -> i32 {
        // Enumeration is synchronous and context points to our live Search.
        let search = unsafe { &mut *(context as *mut Search) };
        if is_renderer(window, search.pid, search.class_name) {
            search.pairs.push((search.root, window));
        }
        1
    }
    unsafe extern "system" fn root(window: HWND, context: LPARAM) -> i32 {
        let search = unsafe { &mut *(context as *mut Search) };
        if is_source_root(window, search.pid) {
            search.root = window;
            unsafe { EnumChildWindows(window, Some(child), context) };
        }
        1
    }
    let mut search = Search {
        pid,
        class_name,
        root: ptr::null_mut(),
        pairs: Vec::new(),
    };
    if unsafe { EnumWindows(Some(root), (&mut search as *mut Search) as LPARAM) } == 0 {
        return Err(last_error("EnumWindows"));
    }
    match search.pairs.as_slice() {
        [pair] => Ok(*pair),
        [] => Err(ThumbnailError::NoSurface),
        _ => Err(ThumbnailError::AmbiguousSurface),
    }
}

fn client_rect(window: HWND) -> Result<PreviewRect> {
    let mut rect = RECT::default();
    if unsafe { GetClientRect(window, &mut rect) } == 0 {
        return Err(last_error("GetClientRect"));
    }
    Ok(from_rect(rect))
}

fn screen_client_rect(window: HWND) -> Result<PreviewRect> {
    let client = client_rect(window)?;
    let mut a = POINT {
        x: client.left,
        y: client.top,
    };
    let mut b = POINT {
        x: client.right,
        y: client.bottom,
    };
    if unsafe { ClientToScreen(window, &mut a) == 0 || ClientToScreen(window, &mut b) == 0 } {
        return Err(last_error("ClientToScreen"));
    }
    Ok(PreviewRect {
        left: a.x,
        top: a.y,
        right: b.x,
        bottom: b.y,
    })
}

fn is_cloaked(window: HWND) -> Result<bool> {
    let mut flags = 0u32;
    dwm("DwmGetWindowAttribute", unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED as u32,
            (&mut flags as *mut u32).cast(),
            size_of::<u32>() as u32,
        )
    })?;
    Ok(flags != 0)
}

pub(crate) struct ThumbnailPreview {
    destination: HWND,
    source: HWND,
    renderer: HWND,
    process: Source,
    pid: u32,
    thumbnail: isize,
    shown: Option<(PreviewRect, PreviewRect)>,
}

impl ThumbnailPreview {
    /// Bind to a verified, separately running engine window. Call on the destination UI thread.
    pub(crate) fn attach_qt_emulator(destination: HWND, pid: u32, creation: u64) -> Result<Self> {
        let _dpi = PhysicalPixels::enter()?;
        if !is_root(destination) || window_pid(destination) != std::process::id() {
            return Err(ThumbnailError::InvalidDestination);
        }
        let process = Source::open(pid, creation, ENGINE_EXE)?;
        let (source, renderer) = find_source(pid, ENGINE_SURFACE)?;
        if is_cloaked(source)? {
            return Err(ThumbnailError::SurfaceUnavailable);
        }
        process.check()?;
        let mut thumbnail = 0;
        dwm("DwmRegisterThumbnail", unsafe {
            DwmRegisterThumbnail(destination, source, &mut thumbnail)
        })?;
        if thumbnail == 0 {
            return Err(ThumbnailError::Detached);
        }
        let preview = Self {
            destination,
            source,
            renderer,
            process,
            pid,
            thumbnail,
            shown: None,
        };
        preview.process.check()?;
        Ok(preview)
    }

    pub(crate) fn lab_windows(&self) -> (HWND, HWND, HWND) {
        (self.destination, self.source, self.renderer)
    }

    /// Show the aspect-fitted image and return the exact client rectangle for pointer hit testing.
    pub(crate) fn position(&mut self, slot: PreviewRect) -> Result<PreviewRect> {
        let result = self.show(slot);
        if result.is_err() {
            let _ = self.hide();
        }
        result
    }

    fn show(&mut self, slot: PreviewRect) -> Result<PreviewRect> {
        if self.thumbnail == 0 {
            return Err(ThumbnailError::Detached);
        }
        let _dpi = PhysicalPixels::enter()?;
        self.process.check()?;
        if !is_root(self.destination)
            || window_pid(self.destination) != std::process::id()
            || unsafe { IsWindowVisible(self.destination) == 0 || IsIconic(self.destination) != 0 }
            || is_cloaked(self.destination)?
        {
            return Err(ThumbnailError::InvalidDestination);
        }
        if !is_source_root(self.source, self.pid)
            || !is_renderer(self.renderer, self.pid, ENGINE_SURFACE)
            || unsafe { IsChild(self.source, self.renderer) } == 0
            || is_cloaked(self.source)?
        {
            return Err(ThumbnailError::SurfaceUnavailable);
        }
        let slot =
            intersect(slot, client_rect(self.destination)?).ok_or(ThumbnailError::EmptySlot)?;
        let mut size = SIZE::default();
        dwm("DwmQueryThumbnailSourceSize", unsafe {
            DwmQueryThumbnailSourceSize(self.thumbnail, &mut size)
        })?;
        let crop = source_crop(
            screen_client_rect(self.source)?,
            screen_client_rect(self.renderer)?,
            size,
        )?;
        let destination = fit(slot, crop);
        if self.shown != Some((crop, destination)) {
            let properties = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION
                    | DWM_TNP_RECTSOURCE
                    | DWM_TNP_OPACITY
                    | DWM_TNP_VISIBLE
                    | DWM_TNP_SOURCECLIENTAREAONLY,
                rcDestination: as_rect(destination),
                rcSource: as_rect(crop),
                opacity: 255,
                fVisible: 1,
                fSourceClientAreaOnly: 1,
            };
            dwm("DwmUpdateThumbnailProperties", unsafe {
                DwmUpdateThumbnailProperties(self.thumbnail, &properties)
            })?;
            self.shown = Some((crop, destination));
        }
        Ok(destination)
    }

    /// Hide while the UI slot is covered, inactive, or too small.
    pub(crate) fn hide(&mut self) -> Result<()> {
        if self.shown.is_none() {
            return Ok(());
        }
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_VISIBLE,
            fVisible: 0,
            ..Default::default()
        };
        match dwm("DwmUpdateThumbnailProperties", unsafe {
            DwmUpdateThumbnailProperties(self.thumbnail, &properties)
        }) {
            Ok(()) => {
                self.shown = None;
                Ok(())
            }
            Err(error) => {
                let _ = self.unregister();
                Err(error)
            }
        }
    }

    fn unregister(&mut self) -> Result<()> {
        if self.thumbnail != 0 {
            dwm("DwmUnregisterThumbnail", unsafe {
                DwmUnregisterThumbnail(self.thumbnail)
            })?;
            self.shown = None;
            self.thumbnail = 0;
        }
        Ok(())
    }
}

impl Drop for ThumbnailPreview {
    fn drop(&mut self) {
        let _ = self.unregister();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_source_handle_rejects_a_stale_creation_time() {
        let handle = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                std::process::id(),
            )
        };
        assert!(!handle.is_null());
        let source = Source(unsafe { OwnedHandle::from_raw_handle(handle) });
        let created = process_creation_time(&source.0).unwrap();
        source.verify_creation_time(created).unwrap();
        for different in [0, created + 1] {
            assert!(matches!(
                source.verify_creation_time(different),
                Err(ThumbnailError::SourceIdentityChanged)
            ));
        }
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> PreviewRect {
        PreviewRect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn recorded_crop_uses_the_root_client_origin() {
        let root = rect(-1920, 54, 70, 1021);
        let renderer = rect(-1622, 87, 37, 1020);
        let size = SIZE { cx: 1990, cy: 967 };
        let crop = source_crop(root, renderer, size).unwrap();
        assert_eq!(crop, rect(298, 33, 1957, 966));
        assert_eq!(fit(rect(12, 68, 842, 535), crop), rect(12, 68, 842, 535));
    }

    #[test]
    fn crop_rejects_partial_or_empty_render_surfaces_and_old_source_sizes() {
        let root = rect(7, 10, 31, 34);
        let size = SIZE { cx: 24, cy: 24 };
        assert!(source_crop(root, rect(6, 10, 20, 25), size).is_err());
        assert!(source_crop(root, rect(7, 10, 7, 30), size).is_err());
        assert!(source_crop(root, rect(7, 10, 30, 34), SIZE { cx: 20, cy: 24 }).is_err());
    }

    #[test]
    fn slot_is_letterboxed_to_the_source_aspect() {
        let slot = PreviewRect::from_points([10.2, 6.3], [400.9, 306.8], 1.25).unwrap();
        assert_eq!(fit(slot, rect(0, 0, 1600, 900)), rect(13, 58, 501, 333));
    }
}
