//! Windows: the graphics card identity of a game profile, handed to the Vulkan
//! compatibility layer in the engine (`native/windows/vulkan_guard.c`).
//!
//! Some games choose their quality and frame-rate limits from the name of the
//! graphics card Android reports. A game profile can name another card; the
//! client then sets it in a small memory region it shares with the engine,
//! while that game's process runs, and the layer puts it into the answers to
//! the physical device property queries (`deviceName`, and the vendor and
//! device IDs when the profile gives them). The region is made before the
//! engine starts and is empty until a game asks for it, so the engine chooses
//! its card with the real name and every other game sees the real name.
//!
//! Layout (shared with the C layer, little-endian, 276 bytes): magic, a
//! sequence number that is odd while the client writes, armed, vendor ID,
//! device ID (0: keep the real one), and the name with its terminating zero.
// The command-line build starts no game profile.
#![cfg_attr(not(feature = "ui"), allow(dead_code))]

use std::io;

/// Read by the layer: the name of the region.
pub(crate) const VARIABLE: &str = "RUSTEMUDROID_GPU_IDENTITY";
const MAGIC: u32 = 0x4449_4752;
const NAME_BYTES: usize = 256;

#[repr(C)]
struct Region {
    magic: u32,
    sequence: u32,
    armed: u32,
    vendor_id: u32,
    device_id: u32,
    name: [u8; NAME_BYTES],
}

#[cfg(any(windows, test))]
const REGION_BYTES: usize = std::mem::size_of::<Region>();

/// What the layer reads: the identity in force, if any.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reported {
    pub name: String,
    pub vendor_id: u32,
    pub device_id: u32,
}

/// The client's end of the region. Lives as long as the session.
pub(crate) struct Switch {
    name: String,
    view: *mut Region,
    #[cfg(windows)]
    handle: windows_sys::Win32::Foundation::HANDLE,
    #[cfg(not(windows))]
    _memory: Box<Region>,
}

// The region is written only through `&self` methods that use volatile
// accesses and fences; the handle is owned by this value.
unsafe impl Send for Switch {}
unsafe impl Sync for Switch {}

impl Switch {
    /// A fresh, empty region with a name of this client process.
    #[cfg(windows)]
    pub(crate) fn create() -> io::Result<Self> {
        use std::sync::atomic::{AtomicU32, Ordering};
        use windows_sys::Win32::{
            Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
            System::Memory::{
                CreateFileMappingW, FILE_MAP_ALL_ACCESS, MapViewOfFile, PAGE_READWRITE,
            },
        };
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "Local\\RustEmuDroid-gpu-identity-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        );
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let handle = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                REGION_BYTES as u32,
                wide.as_ptr(),
            );
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let view = MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, REGION_BYTES);
            if view.Value.is_null() {
                let error = io::Error::last_os_error();
                CloseHandle(handle);
                return Err(error);
            }
            let view = view.Value.cast::<Region>();
            std::ptr::write_bytes(view, 0, 1);
            std::ptr::write_volatile(&raw mut (*view).magic, MAGIC);
            Ok(Self { name, view, handle })
        }
    }

    /// Outside Windows there is no layer: a region in this process only.
    #[cfg(not(windows))]
    pub(crate) fn create() -> io::Result<Self> {
        let mut memory = Box::new(Region {
            magic: MAGIC,
            sequence: 0,
            armed: 0,
            vendor_id: 0,
            device_id: 0,
            name: [0; NAME_BYTES],
        });
        let view: *mut Region = &mut *memory;
        Ok(Self {
            name: String::new(),
            view,
            _memory: memory,
        })
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    fn write(&self, armed: bool, name: &str, vendor_id: u32, device_id: u32) {
        use std::sync::atomic::{Ordering, fence};
        let mut bytes = [0u8; NAME_BYTES];
        let cut = name.len().min(NAME_BYTES - 1);
        bytes[..cut].copy_from_slice(&name.as_bytes()[..cut]);
        unsafe {
            let region = self.view;
            let sequence = std::ptr::read_volatile(&raw const (*region).sequence);
            std::ptr::write_volatile(&raw mut (*region).sequence, sequence.wrapping_add(1) | 1);
            fence(Ordering::SeqCst);
            std::ptr::write_volatile(&raw mut (*region).vendor_id, vendor_id);
            std::ptr::write_volatile(&raw mut (*region).device_id, device_id);
            std::ptr::write_volatile(&raw mut (*region).name, bytes);
            std::ptr::write_volatile(&raw mut (*region).armed, u32::from(armed));
            fence(Ordering::SeqCst);
            let odd = std::ptr::read_volatile(&raw const (*region).sequence);
            std::ptr::write_volatile(&raw mut (*region).sequence, odd.wrapping_add(1));
        }
    }

    /// From now on the layer reports this card.
    pub(crate) fn arm(&self, name: &str, vendor_id: Option<u32>, device_id: Option<u32>) {
        self.write(true, name, vendor_id.unwrap_or(0), device_id.unwrap_or(0));
    }

    /// From now on the layer reports the real card.
    pub(crate) fn disarm(&self) {
        self.write(false, "", 0, 0);
    }

    /// What a reader sees now, as the layer reads it.
    #[cfg(test)]
    pub(crate) fn reported(&self) -> Option<Reported> {
        use std::sync::atomic::{Ordering, fence};
        unsafe {
            let region = self.view;
            if std::ptr::read_volatile(&raw const (*region).magic) != MAGIC {
                return None;
            }
            loop {
                let before = std::ptr::read_volatile(&raw const (*region).sequence);
                if before & 1 == 1 {
                    std::hint::spin_loop();
                    continue;
                }
                fence(Ordering::SeqCst);
                let armed = std::ptr::read_volatile(&raw const (*region).armed) != 0;
                let vendor_id = std::ptr::read_volatile(&raw const (*region).vendor_id);
                let device_id = std::ptr::read_volatile(&raw const (*region).device_id);
                let bytes = std::ptr::read_volatile(&raw const (*region).name);
                fence(Ordering::SeqCst);
                if std::ptr::read_volatile(&raw const (*region).sequence) != before {
                    continue;
                }
                if !armed {
                    return None;
                }
                let end = bytes.iter().position(|&b| b == 0).unwrap_or(NAME_BYTES);
                return Some(Reported {
                    name: String::from_utf8_lossy(&bytes[..end]).into_owned(),
                    vendor_id,
                    device_id,
                });
            }
        }
    }
}

impl Drop for Switch {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::{
                Foundation::CloseHandle,
                System::Memory::{MEMORY_MAPPED_VIEW_ADDRESS, UnmapViewOfFile},
            };
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                Value: self.view.cast(),
            });
            CloseHandle(self.handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_region_has_the_layout_of_the_layer() {
        assert_eq!(REGION_BYTES, 276);
        assert_eq!(std::mem::offset_of!(Region, sequence), 4);
        assert_eq!(std::mem::offset_of!(Region, armed), 8);
        assert_eq!(std::mem::offset_of!(Region, vendor_id), 12);
        assert_eq!(std::mem::offset_of!(Region, device_id), 16);
        assert_eq!(std::mem::offset_of!(Region, name), 20);
    }

    #[test]
    fn empty_until_armed_and_empty_again_after() {
        let switch = Switch::create().unwrap();
        assert_eq!(switch.reported(), None);
        switch.arm("Mobile GPU 740", Some(0x5143), None);
        assert_eq!(
            switch.reported(),
            Some(Reported {
                name: "Mobile GPU 740".into(),
                vendor_id: 0x5143,
                device_id: 0,
            })
        );
        let long = "x".repeat(400);
        switch.arm(&long, None, Some(7));
        assert_eq!(switch.reported().unwrap().name.len(), NAME_BYTES - 1);
        switch.disarm();
        assert_eq!(switch.reported(), None);
    }

    /// Another process opens the region by name, as the engine does.
    #[cfg(windows)]
    #[test]
    fn the_region_opens_by_its_name() {
        use windows_sys::Win32::{
            Foundation::CloseHandle,
            System::Memory::{
                FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW,
                UnmapViewOfFile,
            },
        };
        let switch = Switch::create().unwrap();
        assert!(
            switch
                .name()
                .starts_with("Local\\RustEmuDroid-gpu-identity-")
        );
        switch.arm("Mobile GPU", None, None);
        let wide: Vec<u16> = switch.name().encode_utf16().chain(Some(0)).collect();
        unsafe {
            let handle = OpenFileMappingW(FILE_MAP_READ, 0, wide.as_ptr());
            assert!(!handle.is_null());
            let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, REGION_BYTES);
            assert!(!view.Value.is_null());
            let bytes = std::slice::from_raw_parts(view.Value.cast::<u8>(), REGION_BYTES);
            assert_eq!(&bytes[0..4], &MAGIC.to_le_bytes());
            assert_eq!(&bytes[8..12], &1u32.to_le_bytes());
            assert_eq!(&bytes[20..30], b"Mobile GPU");
            assert_eq!(bytes[30], 0);
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: view.Value });
            CloseHandle(handle);
        }
    }
}
