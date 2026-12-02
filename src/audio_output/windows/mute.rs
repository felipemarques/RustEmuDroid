//! Turns the sound of this window and of the engine it started on or off,
//! through the volume of their own audio sessions. Other programs' sessions
//! and the system volume are never changed.

use super::{Apartment, CLSCTX_ALL, Com, Out, check, enumerator, inventory, wide};
use std::ffi::c_void;
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
    },
    core::GUID,
};

const IID_SESSION_MANAGER2: GUID = GUID::from_u128(0x77aa99a0_1bd6_484f_8bc7_2c654c9a9b6f);
const IID_SESSION_CONTROL2: GUID = GUID::from_u128(0xbfb7ff88_7239_4fc9_8fa2_07c950be9c6d);
const IID_SIMPLE_VOLUME: GUID = GUID::from_u128(0x87ce5498_68d6_44e5_9215_6da47ef883d8);

/// This process and every process it started, directly or not.
pub(crate) fn this_process_tree() -> Vec<u32> {
    let own = std::process::id();
    let mut pairs = Vec::new();
    // SAFETY: a snapshot walked with a correctly sized entry and closed after.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return vec![own];
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            pairs.push((entry.th32ProcessID, entry.th32ParentProcessID));
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    let mut tree = vec![own];
    // Breadth first; a reused parent ID cannot loop since each ID joins once.
    let mut index = 0;
    while index < tree.len() {
        let parent = tree[index];
        for &(pid, ppid) in &pairs {
            if ppid == parent && pid != parent && !tree.contains(&pid) {
                tree.push(pid);
            }
        }
        index += 1;
    }
    tree
}

/// Mutes or unmutes the audio sessions of `pids` on every active output.
/// Returns how many sessions it changed.
pub(crate) fn set_mute(pids: &[u32], mute: bool) -> Result<usize, String> {
    let devices = inventory()?.devices;
    let _com = Apartment::enter();
    let enumerator = enumerator()?;
    let mut changed = 0;
    // SAFETY: COM calls through the documented vtable order of
    // IMMDeviceEnumerator, IMMDevice, IAudioSessionManager2,
    // IAudioSessionEnumerator, IAudioSessionControl2 and ISimpleAudioVolume,
    // on pointers owned by `Com`.
    unsafe {
        let get_device: unsafe extern "system" fn(*mut c_void, *const u16, Out) -> i32 =
            enumerator.method(5);
        for device in &devices {
            let id = wide(&device.id);
            let mut raw = std::ptr::null_mut();
            if get_device(enumerator.0, id.as_ptr(), &mut raw) < 0 {
                continue;
            }
            let endpoint = Com(raw);
            let activate: unsafe extern "system" fn(
                *mut c_void,
                *const GUID,
                u32,
                *mut c_void,
                Out,
            ) -> i32 = endpoint.method(3);
            let mut raw = std::ptr::null_mut();
            if activate(
                endpoint.0,
                &IID_SESSION_MANAGER2,
                CLSCTX_ALL,
                std::ptr::null_mut(),
                &mut raw,
            ) < 0
            {
                continue;
            }
            let manager = Com(raw);
            let sessions: unsafe extern "system" fn(*mut c_void, Out) -> i32 = manager.method(5);
            let mut raw = std::ptr::null_mut();
            check(sessions(manager.0, &mut raw), "GetSessionEnumerator")?;
            let list = Com(raw);
            let count_fn: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 = list.method(3);
            let item: unsafe extern "system" fn(*mut c_void, i32, Out) -> i32 = list.method(4);
            let mut count = 0;
            count_fn(list.0, &mut count);
            for index in 0..count {
                let mut raw = std::ptr::null_mut();
                if item(list.0, index, &mut raw) < 0 {
                    continue;
                }
                let control = Com(raw);
                let query: unsafe extern "system" fn(*mut c_void, *const GUID, Out) -> i32 =
                    control.method(0);
                let mut raw = std::ptr::null_mut();
                if query(control.0, &IID_SESSION_CONTROL2, &mut raw) < 0 {
                    continue;
                }
                let control2 = Com(raw);
                let pid_fn: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
                    control2.method(14);
                let mut pid = 0;
                if pid_fn(control2.0, &mut pid) < 0 || !pids.contains(&pid) {
                    continue;
                }
                let mut raw = std::ptr::null_mut();
                if query(control.0, &IID_SIMPLE_VOLUME, &mut raw) < 0 {
                    continue;
                }
                let volume = Com(raw);
                let get_mute: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
                    volume.method(6);
                let set_mute: unsafe extern "system" fn(*mut c_void, i32, *const GUID) -> i32 =
                    volume.method(5);
                let mut now = 0;
                if get_mute(volume.0, &mut now) >= 0
                    && (now != 0) != mute
                    && set_mute(volume.0, i32::from(mute), std::ptr::null()) >= 0
                {
                    changed += 1;
                }
            }
        }
    }
    Ok(changed)
}
