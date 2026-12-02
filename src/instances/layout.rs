//! Where "Arrange windows" puts each instance's window.

use super::{Arrangement, ManagerSettings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Cascade: each window this much lower and to the right of the previous.
const STEP: i32 = 36;

/// The places for `sizes.len()` windows (their current sizes, in order) in
/// the free area of the screen.
pub(crate) fn arrange(area: Rect, sizes: &[(i32, i32)], settings: &ManagerSettings) -> Vec<Rect> {
    let count = sizes.len();
    if count == 0 || area.width <= 0 || area.height <= 0 {
        return vec![];
    }
    match settings.arrangement {
        Arrangement::Grid => {
            let columns = (settings.per_row.max(1) as usize).min(count);
            let rows = count.div_ceil(columns);
            let (cell_width, cell_height) = if settings.fit_screen {
                (area.width / columns as i32, area.height / rows as i32)
            } else {
                let widest = sizes.iter().map(|size| size.0).max().unwrap_or(0);
                let tallest = sizes.iter().map(|size| size.1).max().unwrap_or(0);
                (widest, tallest)
            };
            sizes
                .iter()
                .enumerate()
                .map(|(index, &(width, height))| {
                    let (column, row) = ((index % columns) as i32, (index / columns) as i32);
                    let (width, height) = if settings.fit_screen {
                        (cell_width, cell_height)
                    } else {
                        (width, height)
                    };
                    Rect {
                        x: area.x + column * cell_width,
                        y: area.y + row * cell_height,
                        width,
                        height,
                    }
                })
                .collect()
        }
        Arrangement::Cascade => {
            let (fit_width, fit_height) = (area.width * 3 / 5, area.height * 3 / 5);
            sizes
                .iter()
                .enumerate()
                .map(|(index, &(width, height))| {
                    let (width, height) = if settings.fit_screen {
                        (fit_width, fit_height)
                    } else {
                        (width, height)
                    };
                    // Starts again at the top once the next one would leave the screen.
                    let room_x = (area.width - width).max(0) / STEP + 1;
                    let room_y = (area.height - height).max(0) / STEP + 1;
                    let steps = (index as i32) % room_x.min(room_y).max(1);
                    Rect {
                        x: area.x + steps * STEP,
                        y: area.y + steps * STEP,
                        width,
                        height,
                    }
                })
                .collect()
        }
    }
}

/// Places the windows of the open instances, in the order of the list, as the
/// manager's settings say. Returns where each one went (by id).
///
/// Windows: the windows are moved here, on the screen of the window of
/// process `near` (the manager), else of the first instance. Elsewhere each
/// window is asked to move itself, in parts of its screen (X11; a Wayland
/// session does not let programs place windows).
pub(crate) fn arrange_open(
    base: &std::path::Path,
    registry: &super::Registry,
    near: Option<u32>,
) -> Result<Vec<(String, Rect)>, String> {
    let open: Vec<(String, std::path::PathBuf, u32)> = registry
        .instances
        .iter()
        .filter_map(|instance| {
            let root = instance.root(base);
            super::session::client(&root).map(|client| (instance.id.clone(), root, client.pid))
        })
        .collect();
    let settings = &registry.manager;
    #[cfg(windows)]
    {
        use super::windows_desktop as desktop;
        let windows: Vec<_> = open
            .iter()
            .filter_map(|(id, _, pid)| desktop::main_window(*pid).map(|window| (id, window)))
            .collect();
        let area = near
            .and_then(desktop::main_window)
            .and_then(desktop::work_area)
            .or_else(|| {
                windows
                    .first()
                    .and_then(|(_, window)| desktop::work_area(*window))
            })
            .ok_or("no window")?;
        let sizes: Vec<_> = windows
            .iter()
            .map(|(_, window)| desktop::outer(*window).map_or((1080, 680), |r| (r.width, r.height)))
            .collect();
        let places = arrange(area, &sizes, settings);
        Ok(windows
            .iter()
            .zip(places)
            .filter(|((_, window), rect)| desktop::place(*window, *rect))
            .map(|((id, _), rect)| ((*id).clone(), rect))
            .collect())
    }
    #[cfg(not(windows))]
    {
        let _ = near;
        // Parts of the screen, in ten-thousandths.
        const WHOLE: i32 = 10_000;
        let area = Rect {
            x: 0,
            y: 0,
            width: WHOLE,
            height: WHOLE,
        };
        let sizes = vec![(WHOLE / 2, WHOLE / 2); open.len()];
        let places = arrange(area, &sizes, settings);
        let part = |value: i32| value as f32 / WHOLE as f32;
        Ok(open
            .iter()
            .zip(places)
            .filter(|((_, root, _), rect)| {
                let keep = !settings.fit_screen;
                super::session::request_placement(
                    root,
                    super::session::Placement {
                        x: part(rect.x),
                        y: part(rect.y),
                        width: if keep { 0. } else { part(rect.width) },
                        height: if keep { 0. } else { part(rect.height) },
                    },
                )
                .is_ok()
            })
            .map(|((id, _, _), rect)| (id.clone(), rect))
            .collect())
    }
}

/// A Wayland session: programs cannot place other programs' windows.
pub(crate) fn wayland() -> bool {
    cfg!(unix)
        && std::env::var_os("WAYLAND_DISPLAY").is_some()
        && std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "wayland")
}

pub(crate) fn wayland_note(l: crate::locale::Locale) -> &'static str {
    l.pick(
        "No Wayland o sistema não deixa um programa mover as janelas de outro. Organize-as pelo sistema ou use uma sessão X11.",
        "On Wayland the system does not let one program move another's windows. Arrange them with the system, or use an X11 session.",
        "En Wayland el sistema no deja que un programa mueva las ventanas de otro. Organízalas con el sistema o usa una sesión X11.",
    )
}
