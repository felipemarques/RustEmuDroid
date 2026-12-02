//! Windows: finding an instance's window by its process, asking it to close,
//! moving it, and the manager's shortcuts.

use std::{
    ffi::c_void,
    path::{Path, PathBuf},
};

use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, RECT},
        Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        },
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize,
        },
        System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::Shell::SHGetKnownFolderPath,
        UI::WindowsAndMessaging::{
            EnumWindows, GW_OWNER, GetClassNameW, GetWindow, GetWindowRect, GetWindowTextW,
            GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, PostMessageW,
            SW_RESTORE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow, WM_CLOSE,
        },
    },
    core::GUID,
};

use super::layout::Rect;

const STILL_ACTIVE: u32 = 259;

/// The executable of a live process, if it can be read.
pub(crate) fn process_image(pid: u32) -> Option<std::path::PathBuf> {
    // SAFETY: plain query calls on a handle closed below.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut code = 0u32;
        let running = GetExitCodeProcess(handle, &mut code) != 0 && code == STILL_ACTIVE;
        let mut buffer = [0u16; 1024];
        let mut size = buffer.len() as u32;
        let named =
            QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut size)
                != 0;
        CloseHandle(handle);
        (running && named).then(|| String::from_utf16_lossy(&buffer[..size as usize]).into())
    }
}

fn text(window: HWND, get: unsafe extern "system" fn(HWND, *mut u16, i32) -> i32) -> String {
    let mut buffer = [0u16; 256];
    // SAFETY: the buffer and its length.
    let length = unsafe { get(window, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

/// The program's own top-level windows of a process: visible, without an
/// owner, titled "RustEmuDroid…", and not the engine surfaces it hosts.
pub(crate) fn windows_of(pid: u32) -> Vec<HWND> {
    struct Search {
        pid: u32,
        found: Vec<HWND>,
    }
    unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> i32 {
        // SAFETY: `data` is the `Search` passed to EnumWindows below.
        let search = unsafe { &mut *(data as *mut Search) };
        let mut owner_pid = 0u32;
        unsafe { GetWindowThreadProcessId(window, &mut owner_pid) };
        if owner_pid == search.pid
            && unsafe { IsWindowVisible(window) } != 0
            && unsafe { GetWindow(window, GW_OWNER) }.is_null()
            && text(window, GetWindowTextW).starts_with("RustEmuDroid")
            && !text(window, GetClassNameW).starts_with("RustEmuDroidEngine")
        {
            search.found.push(window);
        }
        1
    }
    let mut search = Search { pid, found: vec![] };
    // SAFETY: the callback only reads windows and writes into `search`.
    unsafe { EnumWindows(Some(visit), &mut search as *mut Search as LPARAM) };
    search.found
}

/// The main window of a process: the largest of its own.
pub(crate) fn main_window(pid: u32) -> Option<HWND> {
    windows_of(pid)
        .into_iter()
        .max_by_key(|&window| outer(window).map_or(0, |r| r.width * r.height))
}

/// Asks every window of the process to close, as its close button does.
pub(crate) fn close_windows(pid: u32) {
    for window in windows_of(pid) {
        // SAFETY: posting a message to a window handle just enumerated.
        unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
    }
}

pub(crate) fn outer(window: HWND) -> Option<Rect> {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: a valid out pointer.
    (unsafe { GetWindowRect(window, &mut rect) } != 0).then(|| Rect {
        x: rect.left,
        y: rect.top,
        width: rect.right - rect.left,
        height: rect.bottom - rect.top,
    })
}

/// The free area (without the taskbar) of the screen a window is on.
pub(crate) fn work_area(window: HWND) -> Option<Rect> {
    // SAFETY: plain queries with valid out pointers.
    unsafe {
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let work = info.rcWork;
        Some(Rect {
            x: work.left,
            y: work.top,
            width: work.right - work.left,
            height: work.bottom - work.top,
        })
    }
}

/// Moves and sizes a window, first restoring it when minimised or maximised.
pub(crate) fn place(window: HWND, rect: Rect) -> bool {
    // SAFETY: calls on a window handle just enumerated.
    unsafe {
        if IsIconic(window) != 0 || IsZoomed(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetWindowPos(
            window,
            std::ptr::null_mut(),
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        ) != 0
    }
}

/// Makes "RustEmuDroid Multi" shortcuts on the desktop and in the Start menu
/// that open the manager on `base`. Returns the files written.
pub(crate) fn create_shortcuts(base: &Path, name: &str) -> crate::Result<Vec<PathBuf>> {
    create_shortcuts_for(base, name, "manager")
}

/// Set, shortcuts go to `<folder>\Desktop` and `<folder>\Programs` instead
/// of the user's desktop and Start menu, so a test leaves those alone.
pub(crate) const SHORTCUT_FOLDER: &str = "RUSTEMUDROID_SHORTCUT_FOLDER";

/// Where shortcuts go: the desktop and the Start menu.
fn shortcut_folders() -> Vec<PathBuf> {
    if let Some(folder) = std::env::var_os(SHORTCUT_FOLDER).filter(|value| !value.is_empty()) {
        let folder = PathBuf::from(folder);
        return vec![folder.join("Desktop"), folder.join("Programs")];
    }
    const DESKTOP: GUID = GUID::from_u128(0xb4bfcc3a_db2c_424c_b029_7fe99a87c641);
    const PROGRAMS: GUID = GUID::from_u128(0xa77f5d77_2e2b_44c3_a6a2_aba601054a51);
    [known_folder(&DESKTOP), known_folder(&PROGRAMS)]
        .into_iter()
        .flatten()
        .collect()
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    let mut raw = std::ptr::null_mut();
    // SAFETY: a known folder ID and an out pointer freed below.
    unsafe {
        if SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut raw) < 0 {
            return None;
        }
        let length = (0..).take_while(|&i| *raw.add(i) != 0).count();
        let path = String::from_utf16_lossy(std::slice::from_raw_parts(raw, length));
        CoTaskMemFree(raw.cast());
        Some(path.into())
    }
}

/// Shortcuts named `name` on the desktop and in the Start menu that run
/// `subcommand` on `base`. Returns the files written.
pub(crate) fn create_shortcuts_for(
    base: &Path,
    name: &str,
    subcommand: &'static str,
) -> crate::Result<Vec<PathBuf>> {
    let link = Link::new(&std::env::current_exe()?, base, subcommand);
    let (name, folders) = (name.to_owned(), shortcut_folders());
    on_com_thread(move || write_links(&link, &name, &folders))
}

/// The shortcuts that [`create_shortcuts_for`] makes are all there and run
/// this program's `subcommand` on `base`.
pub(crate) fn shortcuts_present(base: &Path, name: &str, subcommand: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let link = Link::new(&exe, base, subcommand);
    let (name, folders) = (name.to_owned(), shortcut_folders());
    on_com_thread(move || Ok(links_present(&link, &name, &folders))).unwrap_or(false)
}

/// What a shortcut runs.
#[derive(Clone, Debug)]
struct Link {
    exe: PathBuf,
    arguments: String,
}

impl Link {
    fn new(exe: &Path, base: &Path, subcommand: &str) -> Self {
        Self {
            exe: exe.to_owned(),
            arguments: format!("--state-dir \"{}\" {subcommand}", base.display()),
        }
    }

    fn same(&self, other: &Self) -> bool {
        self.arguments == other.arguments
            && self
                .exe
                .to_string_lossy()
                .eq_ignore_ascii_case(&other.exe.to_string_lossy())
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Runs `work` on a thread of its own, with its own COM apartment.
fn on_com_thread<T: Send + 'static>(
    work: impl FnOnce() -> crate::Result<T> + Send + 'static,
) -> crate::Result<T> {
    std::thread::spawn(move || {
        // SAFETY: initialised and uninitialised on this thread only.
        let initialized =
            unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) } >= 0;
        let result = work().map_err(|error| error.to_string());
        if initialized {
            unsafe { CoUninitialize() };
        }
        result
    })
    .join()
    .map_err(|_| "shortcut thread")?
    .map_err(Into::into)
}

const IID_PERSIST_FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);

/// A COM object, released when dropped.
struct Com(*mut c_void);

impl Com {
    unsafe fn method<F: Copy>(&self, index: usize) -> F {
        unsafe {
            let table = *(self.0 as *const *const usize);
            std::mem::transmute_copy(&*table.add(index))
        }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let release: unsafe extern "system" fn(*mut c_void) -> u32 = self.method(2);
                release(self.0);
            }
        }
    }
}

fn check(hr: i32, what: &str) -> crate::Result<()> {
    if hr < 0 {
        Err(format!("{what}: 0x{:08X}", hr as u32).into())
    } else {
        Ok(())
    }
}

/// A shell link and its file side (IShellLinkW, IPersistFile). Call on a
/// thread with COM initialised.
unsafe fn shell_link() -> crate::Result<(Com, Com)> {
    const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
    const IID_SHELL_LINK: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
    // SAFETY: COM calls through the documented vtable order of IUnknown, on
    // pointers owned by `Com`.
    unsafe {
        let mut raw = std::ptr::null_mut();
        check(
            CoCreateInstance(
                &CLSID_SHELL_LINK,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_SHELL_LINK,
                &mut raw,
            ),
            "ShellLink",
        )?;
        let link = Com(raw);
        let query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32 =
            link.method(0);
        let mut raw = std::ptr::null_mut();
        check(query(link.0, &IID_PERSIST_FILE, &mut raw), "IPersistFile")?;
        Ok((link, Com(raw)))
    }
}

fn write_links(link: &Link, name: &str, folders: &[PathBuf]) -> crate::Result<Vec<PathBuf>> {
    let mut written = Vec::new();
    for folder in folders {
        std::fs::create_dir_all(folder)?;
        let path = folder.join(format!("{name}.lnk"));
        // SAFETY: COM calls through the documented vtable order of
        // IShellLinkW and IPersistFile, on pointers owned by `Com`.
        unsafe {
            let (shell, file) = shell_link()?;
            type SetText = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
            type SetIcon = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32;
            let set_path: SetText = shell.method(20);
            let set_arguments: SetText = shell.method(11);
            let set_directory: SetText = shell.method(9);
            let set_description: SetText = shell.method(7);
            let set_icon: SetIcon = shell.method(17);
            let exe = wide(&link.exe.to_string_lossy());
            check(set_path(shell.0, exe.as_ptr()), "SetPath")?;
            check(
                set_arguments(shell.0, wide(&link.arguments).as_ptr()),
                "SetArguments",
            )?;
            if let Some(directory) = link.exe.parent() {
                check(
                    set_directory(shell.0, wide(&directory.to_string_lossy()).as_ptr()),
                    "SetWorkingDirectory",
                )?;
            }
            check(
                set_description(shell.0, wide(name).as_ptr()),
                "SetDescription",
            )?;
            check(set_icon(shell.0, exe.as_ptr(), 0), "SetIconLocation")?;
            let save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32 =
                file.method(6);
            check(
                save(file.0, wide(&path.to_string_lossy()).as_ptr(), 1),
                "Save",
            )?;
        }
        written.push(path);
    }
    Ok(written)
}

/// What the shortcut file at `path` runs, if it can be read.
fn read_link(path: &Path) -> Option<Link> {
    if !path.is_file() {
        return None;
    }
    type GetPath = unsafe extern "system" fn(*mut c_void, *mut u16, i32, *mut c_void, u32) -> i32;
    type GetText = unsafe extern "system" fn(*mut c_void, *mut u16, i32) -> i32;
    let text = |buffer: &[u16]| {
        let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..length])
    };
    // SAFETY: COM calls through the documented vtable order of IShellLinkW
    // and IPersistFile, on pointers owned by `Com`, with buffers and their
    // lengths.
    unsafe {
        let (shell, file) = shell_link().ok()?;
        let load: unsafe extern "system" fn(*mut c_void, *const u16, u32) -> i32 = file.method(5);
        // STGM_READ.
        if load(file.0, wide(&path.to_string_lossy()).as_ptr(), 0) < 0 {
            return None;
        }
        let get_path: GetPath = shell.method(3);
        let get_arguments: GetText = shell.method(10);
        let mut exe = vec![0u16; 4096];
        // S_FALSE (1): the shortcut runs no file.
        if get_path(
            shell.0,
            exe.as_mut_ptr(),
            exe.len() as i32,
            std::ptr::null_mut(),
            0,
        ) != 0
        {
            return None;
        }
        let mut arguments = vec![0u16; 4096];
        if get_arguments(shell.0, arguments.as_mut_ptr(), arguments.len() as i32) < 0 {
            return None;
        }
        Some(Link {
            exe: text(&exe).into(),
            arguments: text(&arguments),
        })
    }
}

fn links_present(link: &Link, name: &str, folders: &[PathBuf]) -> bool {
    !folders.is_empty()
        && folders.iter().all(|folder| {
            read_link(&folder.join(format!("{name}.lnk"))).is_some_and(|found| found.same(link))
        })
}

/// A visible top-level window of a RustEmuDroid process with exactly this
/// title (the manager's).
pub(crate) fn find_titled(title: &str) -> Option<HWND> {
    struct Search<'a> {
        title: &'a str,
        found: Option<HWND>,
    }
    unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> i32 {
        // SAFETY: `data` is the `Search` passed to EnumWindows below.
        let search = unsafe { &mut *(data as *mut Search<'_>) };
        if unsafe { IsWindowVisible(window) } != 0 && text(window, GetWindowTextW) == search.title {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(window, &mut pid) };
            if super::session::alive(pid) {
                search.found = Some(window);
                return 0;
            }
        }
        1
    }
    let mut search = Search { title, found: None };
    // SAFETY: the callback only reads windows and writes into `search`.
    unsafe { EnumWindows(Some(visit), &mut search as *mut Search<'_> as LPARAM) };
    search.found
}

/// Restores a window if minimised and brings it to the front.
pub(crate) fn bring_to_front(window: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    // SAFETY: calls on a window handle just found.
    unsafe {
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_counts_only_when_every_copy_runs_this_program_on_this_folder() {
        let temp = tempfile::tempdir().unwrap();
        let folders = [temp.path().join("Desktop"), temp.path().join("Programs")];
        let exe = Path::new(r"C:\Apps\Rust Emu\rustemudroid.exe");
        let base = Path::new(r"D:\data folder");
        let link = Link::new(exe, base, "remote");
        assert_eq!(link.arguments, r#"--state-dir "D:\data folder" remote"#);
        let name = "RustEmuDroid Remote";
        let present = |link: &Link, folders: &[PathBuf]| {
            let (link, folders) = (link.clone(), folders.to_vec());
            on_com_thread(move || Ok(links_present(&link, name, &folders))).unwrap()
        };
        assert!(!present(&link, &folders));
        let written = {
            let (link, folders) = (link.clone(), folders.to_vec());
            on_com_thread(move || write_links(&link, name, &folders)).unwrap()
        };
        assert_eq!(
            written,
            folders
                .iter()
                .map(|folder| folder.join("RustEmuDroid Remote.lnk"))
                .collect::<Vec<_>>()
        );
        assert!(present(&link, &folders));
        // The path's case does not matter on Windows.
        let upper = Link::new(
            Path::new(r"C:\APPS\RUST EMU\RUSTEMUDROID.EXE"),
            base,
            "remote",
        );
        assert!(present(&upper, &folders));
        // Another data folder, another program or another window: not this one.
        assert!(!present(
            &Link::new(exe, Path::new(r"D:\other"), "remote"),
            &folders
        ));
        assert!(!present(
            &Link::new(Path::new(r"C:\Old\rustemudroid.exe"), base, "remote"),
            &folders
        ));
        assert!(!present(&Link::new(exe, base, "manager"), &folders));
        // One copy gone (or no place to look): make them again.
        std::fs::remove_file(&written[1]).unwrap();
        assert!(!present(&link, &folders));
        assert!(!present(&link, &[]));
        // A file that is not a shortcut.
        std::fs::write(&written[1], b"not a shortcut").unwrap();
        assert!(!present(&link, &folders));
    }
}
