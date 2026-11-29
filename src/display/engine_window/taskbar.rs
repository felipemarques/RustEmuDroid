//! Takes the buttons of the engine's windows off the taskbar.
//!
//! The shell gives a window its button when the window shows, from the styles
//! it has then, and keeps the button while the window stays visible, whatever
//! its styles become. The engine's main window shows before the keeper can
//! change its styles, so the button it gets is removed here, through the
//! shell's documented taskbar list interface, on a thread of its own: the call
//! waits for the shell.

use std::{
    collections::HashMap,
    ffi::c_void,
    ptr,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    },
    core::GUID,
};

const CLSID_TASKBAR_LIST: GUID = GUID::from_u128(0x56fdf344_fd6d_11d0_958a_006097c9a090);
const IID_ITASKBAR_LIST: GUID = GUID::from_u128(0x56fdf342_fd6d_11d0_958a_006097c9a090);
/// The shell adds a button a moment after the window shows: a window is taken
/// off again this long after it was asked for, in case its button came later.
const AGAIN_AFTER: [Duration; 4] = [
    Duration::ZERO,
    Duration::from_millis(250),
    Duration::from_secs(1),
    Duration::from_secs(3),
];

enum Request {
    Drop(isize),
    Restore(isize),
}

/// Asks the shell to drop the taskbar buttons of the windows it is given.
pub(super) struct Taskbar {
    requests: Option<Sender<Request>>,
}

impl Taskbar {
    pub(super) fn start() -> Self {
        let (requests, received) = mpsc::channel();
        let started = thread::Builder::new()
            .name("engine taskbar".into())
            .spawn(move || serve(received));
        Self {
            requests: started.is_ok().then_some(requests),
        }
    }

    /// The window `window` should have no button: any it has now or gets in
    /// the next seconds is removed.
    pub(super) fn drop_button(&self, window: isize) {
        self.send(Request::Drop(window));
    }

    /// The window `window` turned out to need its button (a dialog of the
    /// engine): it gets it back.
    pub(super) fn restore_button(&self, window: isize) {
        self.send(Request::Restore(window));
    }

    fn send(&self, request: Request) {
        if let Some(requests) = &self.requests {
            let _ = requests.send(request);
        }
    }
}

/// The removals still to make, by window: when each one is due.
#[derive(Default)]
struct Schedule(HashMap<isize, Vec<Instant>>);

impl Schedule {
    fn ask(&mut self, window: isize, now: Instant) {
        self.0.insert(
            window,
            AGAIN_AFTER.iter().map(|after| now + *after).collect(),
        );
    }

    /// The windows due at `now`, each once, taken off the schedule.
    fn due(&mut self, now: Instant) -> Vec<isize> {
        let mut windows = Vec::new();
        self.0.retain(|window, times| {
            let before = times.len();
            times.retain(|at| *at > now);
            if times.len() != before {
                windows.push(*window);
            }
            !times.is_empty()
        });
        windows
    }

    fn cancel(&mut self, window: isize) {
        self.0.remove(&window);
    }

    fn next(&self) -> Option<Instant> {
        self.0.values().flatten().min().copied()
    }
}

fn serve(received: Receiver<Request>) {
    let Some(list) = TaskbarList::create() else {
        if std::env::var_os("RUSTEMUDROID_FRAME_STATS").is_some() {
            println!("engine_window taskbar_list unavailable");
        }
        return;
    };
    let mut schedule = Schedule::default();
    loop {
        let wait = schedule.next().map_or(Duration::from_secs(3600), |at| {
            at.saturating_duration_since(Instant::now())
        });
        match received.recv_timeout(wait) {
            Ok(Request::Drop(window)) => schedule.ask(window, Instant::now()),
            Ok(Request::Restore(window)) => {
                schedule.cancel(window);
                list.add_tab(window);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        for window in schedule.due(Instant::now()) {
            list.delete_tab(window);
        }
    }
}

/// The shell's ITaskbarList, created on this thread's apartment.
struct TaskbarList {
    object: *mut c_void,
    apartment: bool,
}

impl TaskbarList {
    fn create() -> Option<Self> {
        let apartment = unsafe { CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as _) } >= 0;
        let mut object = ptr::null_mut();
        let created = unsafe {
            CoCreateInstance(
                &CLSID_TASKBAR_LIST,
                ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ITASKBAR_LIST,
                &mut object,
            )
        };
        let list = Self { object, apartment };
        if created < 0 || object.is_null() {
            return None;
        }
        // HrInit.
        let init: unsafe extern "system" fn(*mut c_void) -> i32 = unsafe { list.method(3) };
        (unsafe { init(list.object) } >= 0).then_some(list)
    }

    /// # Safety
    /// `index` must be a method of ITaskbarList with the signature `F`.
    unsafe fn method<F: Copy>(&self, index: usize) -> F {
        unsafe {
            let table = *(self.object as *const *const usize);
            std::mem::transmute_copy(&*table.add(index))
        }
    }

    fn add_tab(&self, window: isize) {
        let add: unsafe extern "system" fn(*mut c_void, isize) -> i32 = unsafe { self.method(4) };
        unsafe { add(self.object, window) };
    }

    fn delete_tab(&self, window: isize) {
        let delete: unsafe extern "system" fn(*mut c_void, isize) -> i32 =
            unsafe { self.method(5) };
        unsafe { delete(self.object, window) };
    }
}

impl Drop for TaskbarList {
    fn drop(&mut self) {
        if !self.object.is_null() {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = unsafe { self.method(2) };
            unsafe { release(self.object) };
        }
        if self.apartment {
            unsafe { CoUninitialize() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_taken_off_at_once_and_again_while_the_shell_may_still_add_it() {
        let start = Instant::now();
        let mut schedule = Schedule::default();
        schedule.ask(7, start);
        assert_eq!(schedule.due(start), vec![7]);
        assert_eq!(schedule.next(), Some(start + AGAIN_AFTER[1]));
        assert!(schedule.due(start + Duration::from_millis(100)).is_empty());
        assert_eq!(schedule.due(start + Duration::from_millis(300)), vec![7]);
        // Asked again: the count starts over.
        schedule.ask(7, start + Duration::from_millis(500));
        assert_eq!(schedule.due(start + Duration::from_millis(500)), vec![7]);
        assert_eq!(schedule.due(start + Duration::from_secs(10)), vec![7]);
        assert_eq!(schedule.next(), None);
        // A window that gets its button back is not taken off again.
        schedule.ask(8, start);
        schedule.cancel(8);
        assert_eq!(schedule.next(), None);
    }
}
