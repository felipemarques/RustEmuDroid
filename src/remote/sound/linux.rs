//! The client's sound on Linux: a playback stream of the system's sound
//! server, through the server's simple playback library. The library is
//! loaded when the sound starts, not when the program starts, so the client
//! also runs on a system without it, only without sound.
use super::Unavailable;
use libloading::Library;
use remote_codec::audio::{CHANNELS, FRAME, RATE};
use std::{
    collections::VecDeque,
    ffi::{CStr, c_char, c_int, c_void},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

/// The library's file. Systems whose sound server is the newer one provide
/// it too, with its compatibility service.
pub(super) const LIBRARY: &str = "libpulse-simple.so.0";

/// What the sound server keeps for the device: the output's own reserve,
/// like the start-up reserve of the Windows output. The network's share
/// waits in [`Queue`] on top of it.
pub(super) const RESERVE_MS: u32 = 40;
/// Sound the server waits for before it starts playing.
const START_MS: u32 = 20;
/// The server asks for sound in pieces of this size.
const REQUEST_MS: u32 = 10;
/// After this long without sound, what the server still holds is played out
/// even when it is less than [`START_MS`]: the end of a short sound.
const IDLE: Duration = Duration::from_millis(60);

const BYTES_PER_MS: u32 = RATE / 1000 * CHANNELS as u32 * 2;
const SAMPLE_S16LE: c_int = 3;
const STREAM_PLAYBACK: c_int = 1;

#[repr(C)]
struct SampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
#[derive(Debug, PartialEq)]
struct BufferAttr {
    maxlength: u32,
    tlength: u32,
    prebuf: u32,
    minreq: u32,
    fragsize: u32,
}

/// The server's buffer: [`RESERVE_MS`] in all, playing from [`START_MS`].
fn buffer_attr() -> BufferAttr {
    BufferAttr {
        maxlength: u32::MAX,
        tlength: RESERVE_MS * BYTES_PER_MS,
        prebuf: START_MS * BYTES_PER_MS,
        minreq: REQUEST_MS * BYTES_PER_MS,
        fragsize: u32::MAX,
    }
}

type New = unsafe extern "C" fn(
    *const c_char,
    *const c_char,
    c_int,
    *const c_char,
    *const c_char,
    *const SampleSpec,
    *const c_void,
    *const BufferAttr,
    *mut c_int,
) -> *mut c_void;
type Free = unsafe extern "C" fn(*mut c_void);
type Write = unsafe extern "C" fn(*mut c_void, *const c_void, usize, *mut c_int) -> c_int;
type Drain = unsafe extern "C" fn(*mut c_void, *mut c_int) -> c_int;
type Describe = unsafe extern "C" fn(c_int) -> *const c_char;

/// An open playback stream. It lives on the output thread only.
struct Stream {
    handle: *mut c_void,
    free: Free,
    write: Write,
    drain: Drain,
    describe: Option<Describe>,
    // Last: the functions above belong to it.
    _library: Library,
}

impl Stream {
    fn open(library: &str) -> Result<Self, Unavailable> {
        // SAFETY: loading the library runs its initialisers, which only set
        // up the library itself.
        let library = unsafe { Library::new(library) }.map_err(|_| Unavailable::NoLibrary)?;
        // SAFETY: the types match the library's documented functions.
        let (new, free, write, drain) = unsafe {
            let symbol = |error: libloading::Error| Unavailable::Server(error.to_string());
            (
                *library.get::<New>(b"pa_simple_new\0").map_err(symbol)?,
                *library.get::<Free>(b"pa_simple_free\0").map_err(symbol)?,
                *library.get::<Write>(b"pa_simple_write\0").map_err(symbol)?,
                *library.get::<Drain>(b"pa_simple_drain\0").map_err(symbol)?,
            )
        };
        // In the library the simple one is built on, which the lookup also
        // searches.
        // SAFETY: as above.
        let describe = unsafe { library.get::<Describe>(b"pa_strerror\0") }
            .ok()
            .map(|symbol| *symbol);
        let spec = SampleSpec {
            format: SAMPLE_S16LE,
            rate: RATE,
            channels: CHANNELS as u8,
        };
        let attr = buffer_attr();
        let mut error = 0;
        // SAFETY: valid, nul-terminated strings and structures that outlive
        // the call; no server, device or channel map: the defaults.
        let handle = unsafe {
            new(
                std::ptr::null(),
                c"RustEmuDroid Remote".as_ptr(),
                STREAM_PLAYBACK,
                std::ptr::null(),
                c"Android".as_ptr(),
                &spec,
                std::ptr::null(),
                &attr,
                &mut error,
            )
        };
        if handle.is_null() {
            return Err(Unavailable::Server(describe_error(describe, error)));
        }
        Ok(Self {
            handle,
            free,
            write,
            drain,
            describe,
            _library: library,
        })
    }

    /// Blocks while the server's buffer is full.
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut error = 0;
        // SAFETY: a live stream and a valid buffer of that length.
        let result =
            unsafe { (self.write)(self.handle, bytes.as_ptr().cast(), bytes.len(), &mut error) };
        if result < 0 {
            return Err(describe_error(self.describe, error));
        }
        Ok(())
    }

    /// Blocks until what the server holds has played.
    fn drain(&mut self) -> Result<(), String> {
        let mut error = 0;
        // SAFETY: a live stream.
        if unsafe { (self.drain)(self.handle, &mut error) } < 0 {
            return Err(describe_error(self.describe, error));
        }
        Ok(())
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: the stream is live and freed once.
        unsafe { (self.free)(self.handle) };
    }
}

fn describe_error(describe: Option<Describe>, error: c_int) -> String {
    describe
        // SAFETY: the library returns a static string for any code.
        .map(|describe| unsafe { describe(error) })
        .filter(|text| !text.is_null())
        // SAFETY: a nul-terminated string the library keeps.
        .map(|text| {
            unsafe { CStr::from_ptr(text) }
                .to_string_lossy()
                .into_owned()
        })
        .unwrap_or_else(|| format!("error {error}"))
}

/// The sound that waits for the server: interleaved samples.
#[derive(Default)]
pub(super) struct Queue {
    samples: Mutex<VecDeque<i16>>,
    arrived: Condvar,
}

impl Queue {
    /// At most one second waits; older samples are dropped first.
    pub(super) fn push(&self, samples: &[i16]) {
        let limit = RATE as usize * CHANNELS;
        let mut queued = self.samples.lock().unwrap();
        queued.extend(samples);
        let excess = queued.len().saturating_sub(limit);
        queued.drain(..excess);
        self.arrived.notify_one();
    }

    /// How much sound waits, in milliseconds.
    pub(super) fn waiting_ms(&self) -> f32 {
        let samples = self.samples.lock().unwrap().len();
        (samples / CHANNELS) as f32 * 1000.0 / RATE as f32
    }

    /// Up to `most` samples, waiting at most `wait` for the first.
    fn take(&self, most: usize, wait: Duration) -> Vec<i16> {
        let queued = self.samples.lock().unwrap();
        let (mut queued, _) = self
            .arrived
            .wait_timeout_while(queued, wait, |queued| queued.is_empty())
            .unwrap();
        let count = queued.len().min(most);
        queued.drain(..count).collect()
    }

    fn wake(&self) {
        self.arrived.notify_all();
    }
}

/// The client's output: a thread that moves the queue to the server.
pub(super) struct Output {
    queue: Arc<Queue>,
    stop: Arc<AtomicBool>,
    failure: Arc<Mutex<Option<Unavailable>>>,
}

impl Output {
    pub(super) fn start() -> Result<Self, Unavailable> {
        Self::start_with(LIBRARY)
    }

    /// Opens the stream on the output's thread and waits for the outcome.
    pub(super) fn start_with(library: &'static str) -> Result<Self, Unavailable> {
        let queue = Arc::new(Queue::default());
        let stop = Arc::new(AtomicBool::new(false));
        let failure = Arc::new(Mutex::new(None));
        let (opened, outcome) = mpsc::channel();
        {
            let (queue, stop, failure) = (queue.clone(), stop.clone(), failure.clone());
            std::thread::Builder::new()
                .name("remote sound output".into())
                .spawn(move || match Stream::open(library) {
                    Err(error) => {
                        let _ = opened.send(Err(error));
                    }
                    Ok(stream) => {
                        let _ = opened.send(Ok(()));
                        if let Err(error) = play(stream, &queue, &stop) {
                            *failure.lock().unwrap() = Some(Unavailable::Stopped(error));
                        }
                    }
                })
                .map_err(|error| Unavailable::Server(error.to_string()))?;
        }
        // Connecting to a local server takes milliseconds.
        match outcome.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Self {
                queue,
                stop,
                failure,
            }),
            Ok(Err(error)) => Err(error),
            Err(_) => {
                stop.store(true, Ordering::Release);
                Err(Unavailable::Server("timeout".into()))
            }
        }
    }

    pub(super) fn push(&self, samples: &[i16]) {
        self.queue.push(samples);
    }

    pub(super) fn waiting_ms(&self) -> f32 {
        self.queue.waiting_ms()
    }

    /// Why the output stopped during the session, if it did.
    pub(super) fn failure(&self) -> Option<Unavailable> {
        self.failure.lock().unwrap().clone()
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        // The thread ends at its next look; a write the server holds up
        // never holds up the session.
        self.stop.store(true, Ordering::Release);
        self.queue.wake();
    }
}

/// Writes the queue to the server in 10 ms pieces until stopped.
fn play(mut stream: Stream, queue: &Queue, stop: &AtomicBool) -> Result<(), String> {
    let piece = FRAME * CHANNELS;
    let mut bytes = Vec::with_capacity(piece * 2);
    let mut last_sound: Option<Instant> = None;
    while !stop.load(Ordering::Acquire) {
        let samples = queue.take(piece, Duration::from_millis(10));
        if samples.is_empty() {
            if last_sound.is_some_and(|at| at.elapsed() >= IDLE) {
                last_sound = None;
                stream.drain()?;
            }
            continue;
        }
        bytes.clear();
        bytes.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
        stream.write(&bytes)?;
        last_sound = Some(Instant::now());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_keeps_a_short_reserve() {
        let attr = buffer_attr();
        // 48 kHz, two channels of two bytes: 192 bytes a millisecond.
        assert_eq!(BYTES_PER_MS, 192);
        assert_eq!(attr.tlength, 40 * 192);
        assert!(attr.prebuf < attr.tlength && attr.minreq <= attr.prebuf);
        assert_eq!(attr.maxlength, u32::MAX);
        assert!(IDLE > Duration::from_millis(RESERVE_MS as u64));
    }

    #[test]
    fn the_queue_says_how_much_waits_and_keeps_at_most_a_second() {
        let queue = Queue::default();
        assert_eq!(queue.waiting_ms(), 0.0);
        queue.push(&[1; FRAME * CHANNELS]);
        assert!((queue.waiting_ms() - 10.0).abs() < 0.01);
        assert_eq!(queue.take(100, Duration::ZERO).len(), 100);
        queue.push(&vec![2; RATE as usize * CHANNELS * 2]);
        assert!((queue.waiting_ms() - 1000.0).abs() < 0.01);
        // The newest second stays.
        assert_eq!(queue.take(1, Duration::ZERO), [2]);
        let empty = Queue::default();
        let started = Instant::now();
        assert!(empty.take(10, Duration::from_millis(30)).is_empty());
        assert!(started.elapsed() >= Duration::from_millis(25));
    }

    #[test]
    fn a_missing_library_means_no_sound_not_a_failure_to_start() {
        assert_eq!(
            Output::start_with("librustemudroid-no-such-library.so.0").err(),
            Some(Unavailable::NoLibrary)
        );
    }

    /// With a sound server (a desktop session), the stream opens and plays;
    /// without one, it says why.
    #[test]
    fn the_output_opens_or_explains() {
        match Output::start() {
            Ok(output) => {
                output.push(&[0; FRAME * CHANNELS * 3]);
                let started = Instant::now();
                while output.waiting_ms() > 0.0 && started.elapsed() < Duration::from_secs(2) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                assert_eq!(output.waiting_ms(), 0.0);
                assert_eq!(output.failure(), None);
            }
            Err(Unavailable::NoLibrary | Unavailable::Server(_)) => {}
            Err(other) => panic!("{other:?}"),
        }
    }
}
