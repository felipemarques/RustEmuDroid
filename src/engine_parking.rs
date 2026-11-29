//! Where the engine's own window waits, out of sight, while the client holds
//! its render surface.
//!
//! The window is kept off every monitor, but next to the monitor that shows
//! the client's window. A swap chain presents through the graphics card of
//! the monitor its window was nearest to when the swap chain was made, and
//! keeps doing so after the surface moves into the client's window. Made
//! next to the client's monitor, the engine's picture can go straight to the
//! screen (the compositor gives it a plane of the card that drives the
//! monitor). Made next to a monitor of another card, every frame is copied
//! across and composed, for as long as that swap chain lives.

/// The spot used when no monitor can be told apart (no monitor, or one in
/// the middle of others): far up and left of any arrangement.
pub(crate) const FALLBACK: (i32, i32) = (-25_000, -25_000);
/// Distance from the edge of the desktop.
const GAP: i32 = 2_000;
/// The smallest and largest the engine's window gets while it waits: from
/// its first, scaled-down window to the size of a large panel with its frame.
const SMALLEST: (i32, i32) = (200, 120);
const LARGEST: (i32, i32) = (4_200, 2_400);
/// Window coordinates stay inside the 16-bit range.
const LIMIT: i32 = 30_000;

/// A rectangle in physical screen pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Area {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

impl Area {
    fn at(spot: (i32, i32), size: (i32, i32)) -> Self {
        Self {
            left: spot.0,
            top: spot.1,
            right: spot.0 + size.0,
            bottom: spot.1 + size.1,
        }
    }
}

/// Squared distance between the closest points of two rectangles.
fn distance(a: Area, b: Area) -> i64 {
    let dx = (b.left - a.right).max(a.left - b.right).max(0) as i64;
    let dy = (b.top - a.bottom).max(a.top - b.bottom).max(0) as i64;
    dx * dx + dy * dy
}

/// The monitor nearest to `window`, when one is clearly nearer than all
/// the others (the next one at least a quarter farther, in squared
/// distance), so that any way of measuring agrees.
fn nearest(window: Area, monitors: &[Area]) -> Option<usize> {
    let mut order: Vec<(i64, usize)> = monitors
        .iter()
        .enumerate()
        .map(|(index, monitor)| (distance(window, *monitor), index))
        .collect();
    order.sort();
    match order.as_slice() {
        [(_, only)] => Some(*only),
        [(first, index), (second, _), ..] if second.saturating_mul(4) > first.saturating_mul(5) => {
            Some(*index)
        }
        _ => None,
    }
}

/// A spot off every monitor whose nearest monitor is `monitors[chosen]`,
/// for a window of any size the engine's window takes there.
pub(crate) fn spot_beside(chosen: usize, monitors: &[Area]) -> Option<(i32, i32)> {
    let monitor = *monitors.get(chosen)?;
    let desktop = monitors.iter().fold(monitor, |all, m| Area {
        left: all.left.min(m.left),
        top: all.top.min(m.top),
        right: all.right.max(m.right),
        bottom: all.bottom.max(m.bottom),
    });
    let candidates = [
        // Below, right, above and left of the whole desktop, in line with
        // the monitor.
        (monitor.left, desktop.bottom + GAP),
        (desktop.right + GAP, monitor.top),
        (monitor.left, desktop.top - GAP - LARGEST.1),
        (desktop.left - GAP - LARGEST.0, monitor.top),
    ];
    candidates.into_iter().find(|&spot| {
        [SMALLEST, LARGEST].into_iter().all(|size| {
            let window = Area::at(spot, size);
            [window.left, window.top, window.right, window.bottom]
                .iter()
                .all(|v| v.abs() <= LIMIT)
                && monitors.iter().all(|m| distance(window, *m) > 0)
                && nearest(window, monitors) == Some(chosen)
        })
    })
}

#[cfg(windows)]
mod system {
    use super::{Area, FALLBACK, spot_beside};
    use std::ptr;
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT, TRUE},
        Graphics::Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
            MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
        },
    };

    fn monitors() -> Vec<(HMONITOR, Area)> {
        unsafe extern "system" fn each(
            monitor: HMONITOR,
            _: HDC,
            _: *mut RECT,
            found: LPARAM,
        ) -> i32 {
            // SAFETY: `found` is the vector passed below, alive for the call.
            let found = unsafe { &mut *(found as *mut Vec<(HMONITOR, Area)>) };
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
                let r = info.rcMonitor;
                found.push((
                    monitor,
                    Area {
                        left: r.left,
                        top: r.top,
                        right: r.right,
                        bottom: r.bottom,
                    },
                ));
            }
            TRUE
        }
        let mut found: Vec<(HMONITOR, Area)> = Vec::new();
        unsafe {
            EnumDisplayMonitors(
                ptr::null_mut(),
                ptr::null(),
                Some(each),
                (&mut found as *mut Vec<(HMONITOR, Area)>) as LPARAM,
            )
        };
        found
    }

    /// The spot for the engine's window while `window` (0: none yet, the
    /// primary monitor is taken) shows its picture, and the monitor it is
    /// next to (0 when only the fallback is left). Coordinates are physical
    /// pixels for a thread aware of each monitor's scale.
    pub(crate) fn spot(window: isize) -> ((i32, i32), isize) {
        let chosen = unsafe {
            if window == 0 {
                MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
            } else {
                MonitorFromWindow(window as HWND, MONITOR_DEFAULTTONEAREST)
            }
        };
        let all = monitors();
        let areas: Vec<Area> = all.iter().map(|(_, area)| *area).collect();
        all.iter()
            .position(|(monitor, _)| *monitor == chosen)
            .and_then(|index| spot_beside(index, &areas))
            .map_or((FALLBACK, 0), |spot| (spot, chosen as isize))
    }
}

#[cfg(windows)]
pub(crate) use system::spot;

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_HD: (i32, i32) = (1920, 1080);

    fn monitor(left: i32, top: i32, size: (i32, i32)) -> Area {
        Area::at((left, top), size)
    }

    #[test]
    fn the_spot_is_off_every_monitor_and_next_to_the_chosen_one() {
        // Two monitors, one above the other (the one below is the primary).
        let stacked = [monitor(0, 0, FULL_HD), monitor(0, -1080, FULL_HD)];
        assert_eq!(spot_beside(0, &stacked), Some((0, 3_080)));
        assert_eq!(
            spot_beside(1, &stacked),
            Some((0, -1_080 - GAP - LARGEST.1))
        );
        // Side by side.
        let row = [monitor(0, 0, FULL_HD), monitor(1920, 0, (2560, 1440))];
        assert_eq!(spot_beside(1, &row), Some((1920, 1440 + GAP)));
        assert_eq!(spot_beside(0, &row), Some((-GAP - LARGEST.0, 0)));
        // One monitor.
        assert_eq!(spot_beside(0, &row[..1]), Some((0, 1080 + GAP)));
        for (index, layout) in [
            (0, &stacked[..]),
            (1, &stacked[..]),
            (0, &row[..]),
            (1, &row[..]),
        ] {
            let spot = spot_beside(index, layout).unwrap();
            for size in [SMALLEST, LARGEST] {
                assert_eq!(nearest(Area::at(spot, size), layout), Some(index));
            }
        }
    }

    #[test]
    fn a_monitor_surrounded_by_others_gets_no_spot_of_its_own() {
        let mut grid = Vec::new();
        for row in -1..=1 {
            for column in -1..=1 {
                grid.push(monitor(column * 1920, row * 1080, FULL_HD));
            }
        }
        let middle = grid.iter().position(|m| m.left == 0 && m.top == 0).unwrap();
        assert_eq!(spot_beside(middle, &grid), None);
        assert_eq!(spot_beside(grid.len(), &grid), None);
    }
}
