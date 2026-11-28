//! Windows helpers shared by the engine panel: client-pixel rectangles and
//! process identity.

#[cfg(test)]
pub(crate) mod thumbnail;

use std::{
    io,
    os::windows::io::{AsRawHandle, OwnedHandle},
};

use windows_sys::Win32::{Foundation::FILETIME, System::Threading::GetProcessTimes};

/// Right and bottom are exclusive. Destination rectangles are physical client pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PreviewRect {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

impl PreviewRect {
    fn nonempty(self) -> Option<Self> {
        (self.left < self.right && self.top < self.bottom).then_some(self)
    }

    /// Convert an egui slot already clipped to the destination viewport in logical points.
    pub(crate) fn from_points(min: [f32; 2], max: [f32; 2], pixels_per_point: f32) -> Option<Self> {
        if !pixels_per_point.is_finite() || pixels_per_point <= 0.0 {
            return None;
        }
        let scale = f64::from(pixels_per_point);
        let [x0, y0] = min.map(|value| (f64::from(value) * scale).ceil());
        let [x1, y1] = max.map(|value| (f64::from(value) * scale).floor());
        if ![x0, y0, x1, y1]
            .into_iter()
            .all(|value| (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&value))
        {
            return None;
        }
        Self {
            left: x0 as i32,
            top: y0 as i32,
            right: x1 as i32,
            bottom: y1 as i32,
        }
        .nonempty()
    }
}

/// The creation time of a process, which tells it apart from a later
/// process that reuses the same ID.
pub(crate) fn process_creation_time(process: &OwnedHandle) -> io::Result<u64> {
    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    if unsafe {
        GetProcessTimes(
            process.as_raw_handle(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn egui_slot_is_converted_to_client_pixels() {
        let slot = PreviewRect::from_points([10.2, 6.3], [400.9, 306.8], 1.25).unwrap();
        assert_eq!(
            slot,
            PreviewRect {
                left: 13,
                top: 8,
                right: 501,
                bottom: 383
            }
        );
        assert_eq!(
            PreviewRect::from_points([f32::NAN, 0.0], [1.0, 1.0], 1.25),
            None
        );
        assert_eq!(PreviewRect::from_points([4.0, 4.0], [4.5, 9.0], 1.0), None);
    }
}
