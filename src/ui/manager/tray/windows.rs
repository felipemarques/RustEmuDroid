//! Windows: the icon in the notification area (`Shell_NotifyIconW`), with
//! a hidden window of its own that receives the clicks and shows the menu.
//! A new version puts a sign on the icon and shows the icon's notification
//! once; a click on it opens the update.

use std::cell::RefCell;

use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Gdi::{CreateBitmap, DeleteObject},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Shell::{
                NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
                NIM_MODIFY, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                ASFW_ANY, AllowSetForegroundWindow, AppendMenuW, CreateIconIndirect,
                CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
                DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW,
                GetSystemMetrics, HICON, HMENU, ICONINFO, IDI_APPLICATION, IMAGE_ICON,
                LR_DEFAULTCOLOR, LoadIconW, LoadImageW, MF_GRAYED, MF_POPUP, MF_SEPARATOR,
                MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
                RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON, SetForegroundWindow,
                SetMenuDefaultItem, SetTimer, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
                TranslateMessage, WM_APP, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONUP, WM_NULL,
                WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_OVERLAPPED,
            },
        },
    },
    w,
};

use super::{Action, Flow, Item, Model, REFRESH, badged, icon_rgba};
use crate::Result;

/// The message the icon sends to the hidden window.
const CALLBACK: u32 = WM_APP + 1;
const ICON_ID: u32 = 1;
const TIMER: usize = 1;

struct Tray {
    model: Model,
    window: HWND,
    icon: HICON,
    /// The icon with the sign of a new version, made when first needed.
    badge: Option<HICON>,
    /// Sent to every window when Explorer starts again: the icon is added anew.
    taskbar_created: u32,
    tip: String,
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

/// The taskbar's notification area exists in this session.
pub(super) fn host() -> bool {
    // SAFETY: a plain query.
    !unsafe { FindWindowW(w!("Shell_TrayWnd"), std::ptr::null()) }.is_null()
}

pub(super) fn allow_foreground() {
    // SAFETY: a plain call; it fails harmlessly when this process may not.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// `&` marks a menu's keyboard letter: names show it as it is.
fn menu_text(label: &str) -> Vec<u16> {
    wide(&label.replace('&', "&&"))
}

fn notify(tray: &Tray, message: u32) -> bool {
    notify_with(tray, message, None)
}

/// Copies `text` into a fixed field, cut to fit with its ending zero.
fn fill(field: &mut [u16], text: &str) {
    let text: Vec<u16> = text.encode_utf16().take(field.len() - 1).collect();
    field[..text.len()].copy_from_slice(&text);
}

/// Adds or changes the icon; `balloon` is a notification to show with it.
fn notify_with(tray: &Tray, message: u32, balloon: Option<(&str, &str)>) -> bool {
    // SAFETY: zeroed is valid for this plain C struct; the fields are set below.
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = tray.window;
    data.uID = ICON_ID;
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = CALLBACK;
    data.hIcon = match (&tray.model.update, tray.badge) {
        (Some(_), Some(badge)) => badge,
        _ => tray.icon,
    };
    fill(&mut data.szTip, &tray.tip);
    if let Some((title, text)) = balloon {
        data.uFlags |= NIF_INFO;
        data.dwInfoFlags = NIIF_INFO;
        fill(&mut data.szInfoTitle, title);
        fill(&mut data.szInfo, text);
    }
    // SAFETY: the struct is complete and outlives the call.
    unsafe { Shell_NotifyIconW(message, &data) != 0 }
}

/// The app's icon with the sign of a new version, at the size of the
/// notification area.
fn badge_icon() -> Option<HICON> {
    // SAFETY: plain queries and GDI objects made, used and deleted here.
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON).max(16) as u32;
        let rgba = badged(icon_rgba(size)?, size);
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

/// The small icon embedded in the executable (resource 1), at the size the
/// notification area uses.
fn load_icon() -> HICON {
    // SAFETY: plain resource loads; a missing resource gives a null handle.
    unsafe {
        let icon = LoadImageW(
            GetModuleHandleW(std::ptr::null()),
            1 as _,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        );
        if icon.is_null() {
            LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
        } else {
            icon as HICON
        }
    }
}

pub(super) fn run(model: Model) -> Result<()> {
    if !host() {
        return Ok(());
    }
    // SAFETY: Win32 calls on this thread's own window class and window; the
    // state they use is in `TRAY`, on this same thread.
    unsafe {
        // Sharp icon and menu on screens with scaling.
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(std::ptr::null());
        let class = w!("RustEmuDroidManagerTray");
        let mut description: WNDCLASSW = std::mem::zeroed();
        description.lpfnWndProc = Some(procedure);
        description.hInstance = instance;
        description.lpszClassName = class;
        RegisterClassW(&description);
        // A hidden top-level window (not message-only): it hears Explorer
        // start again.
        let window = CreateWindowExW(
            0,
            class,
            w!("RustEmuDroid Multi"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if window.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let tray = Tray {
            tip: model.tooltip(),
            badge: model.update.as_ref().and_then(|_| badge_icon()),
            model,
            window,
            icon: load_icon(),
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
        };
        if !notify(&tray, NIM_ADD) {
            DestroyWindow(window);
            return Ok(());
        }
        TRAY.with(|cell| *cell.borrow_mut() = Some(tray));
        SetTimer(window, TIMER, REFRESH.as_millis() as u32, None);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        TRAY.with(|cell| cell.borrow_mut().take());
    }
    Ok(())
}

/// Builds a Win32 menu from the items; `actions[id - 1]` is what entry `id`
/// does.
fn build(menu: HMENU, items: &[Item], actions: &mut Vec<Action>) {
    for item in items {
        // SAFETY: appending to a menu this function's caller owns; the texts
        // live until each call returns (the menu copies them).
        unsafe {
            match item {
                Item::Separator => {
                    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                }
                Item::Action {
                    label,
                    action,
                    default,
                } => {
                    let text = menu_text(label);
                    match action {
                        Some(action) => {
                            actions.push(action.clone());
                            let id = actions.len();
                            AppendMenuW(menu, MF_STRING, id, text.as_ptr());
                            if *default {
                                SetMenuDefaultItem(menu, id as u32, 0);
                            }
                        }
                        None => {
                            AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, text.as_ptr());
                        }
                    }
                }
                Item::Sub { label, items } => {
                    let sub = CreatePopupMenu();
                    build(sub, items, actions);
                    let text = menu_text(label);
                    AppendMenuW(menu, MF_STRING | MF_POPUP, sub as usize, text.as_ptr());
                }
            }
        }
    }
}

/// Shows the menu where the pointer is and returns the entry chosen.
fn choose(window: HWND, items: &[Item]) -> Option<Action> {
    let mut actions = Vec::new();
    // SAFETY: a menu made, shown and destroyed here, on the window's thread.
    unsafe {
        let menu = CreatePopupMenu();
        build(menu, items, &mut actions);
        let mut point = POINT { x: 0, y: 0 };
        GetCursorPos(&mut point);
        // Without this the menu does not close when the user clicks elsewhere.
        SetForegroundWindow(window);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            window,
            std::ptr::null(),
        );
        PostMessageW(window, WM_NULL, 0, 0);
        DestroyMenu(menu);
        usize::try_from(chosen)
            .ok()
            .and_then(|id| id.checked_sub(1))
            .and_then(|index| actions.get(index).cloned())
    }
}

/// Runs an action on the model; the icon goes when it says so.
fn perform(action: Action) {
    let flow = TRAY.with(|cell| {
        cell.try_borrow_mut().ok().and_then(|mut tray| {
            tray.as_mut()
                .map(|tray| (tray.model.perform(&action), tray.window))
        })
    });
    if let Some((Flow::Exit, window)) = flow {
        // SAFETY: the window of this thread.
        unsafe { DestroyWindow(window) };
    }
}

/// Reads the instances again: the tooltip and the sign follow, a new
/// version is announced once, and the icon goes when the setting is turned
/// off or a newer version was installed (which starts its own).
fn refresh() {
    let gone = TRAY.with(|cell| {
        let Ok(mut tray) = cell.try_borrow_mut() else {
            return None;
        };
        let tray = tray.as_mut()?;
        let had_update = tray.model.update.is_some();
        tray.model.refresh();
        if !tray.model.enabled || tray.model.replaced {
            return Some(tray.window);
        }
        if tray.model.update.is_some() && tray.badge.is_none() {
            tray.badge = badge_icon();
        }
        let tip = tray.model.tooltip();
        let announcement = tray.model.take_announcement();
        if tip != tray.tip || had_update != tray.model.update.is_some() || announcement.is_some() {
            tray.tip = tip;
            let balloon = announcement
                .as_ref()
                .map(|(title, text)| (title.as_str(), text.as_str()));
            notify_with(tray, NIM_MODIFY, balloon);
        }
        None
    });
    if let Some(window) = gone {
        // SAFETY: the window of this thread.
        unsafe { DestroyWindow(window) };
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        CALLBACK => {
            match lparam as u32 {
                // A double click is two of these; the model opens one window.
                WM_LBUTTONUP => perform(Action::Open),
                // The notification of a new version.
                NIN_BALLOONUSERCLICK => perform(Action::Update),
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    // The menu runs its own message loop: no borrow is held
                    // while it is shown.
                    let items = TRAY.with(|cell| {
                        let mut tray = cell.try_borrow_mut().ok()?;
                        let tray = tray.as_mut()?;
                        tray.model.refresh();
                        Some(tray.model.menu())
                    });
                    if let Some(action) = items.and_then(|items| choose(window, &items)) {
                        perform(action);
                    }
                }
                _ => {}
            }
            0
        }
        WM_TIMER => {
            refresh();
            0
        }
        WM_DESTROY => {
            TRAY.with(|cell| {
                if let Ok(tray) = cell.try_borrow()
                    && let Some(tray) = tray.as_ref()
                {
                    notify(tray, NIM_DELETE);
                    if let Some(badge) = tray.badge {
                        // SAFETY: an icon this thread made and no longer shows.
                        unsafe { DestroyIcon(badge) };
                    }
                }
            });
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => {
            let added_again = TRAY.with(|cell| {
                cell.try_borrow().ok().and_then(|tray| {
                    tray.as_ref()
                        .filter(|tray| tray.taskbar_created != 0 && message == tray.taskbar_created)
                        .map(|tray| notify(tray, NIM_ADD))
                })
            });
            if added_again.is_some() {
                return 0;
            }
            // SAFETY: the default handling of a message to this window.
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_keep_their_ampersands_in_the_menu() {
        let text = super::menu_text("Tom & Jerry");
        assert_eq!(
            String::from_utf16_lossy(&text[..text.len() - 1]),
            "Tom && Jerry"
        );
    }
}
