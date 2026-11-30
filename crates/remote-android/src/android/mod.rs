//! The functions the app's `org.rustemudroid.remote.Native` class calls.
//! A connection is a number the app keeps; `close` frees it, and the app
//! never uses the number after that. Nothing here lets a panic cross into
//! Java: each call catches it and answers like a failure.
mod audio;
mod video;

use crate::{
    LinkCheck, check_link,
    client::{Client, OpenAudio, OpenVideo, Options, Target},
    input::{Fingers, key_name},
    store,
};
use jni::{
    JNIEnv,
    objects::{JBooleanArray, JByteArray, JClass, JFloatArray, JIntArray, JObject, JString},
    sys::{JNI_FALSE, jboolean, jint, jlong, jstring},
};
use ndk::native_window::NativeWindow;
use remote_core::{
    identity::Fingerprint,
    proto::{Body, Key, KeyEvent, Quality},
};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    sync::{Arc, Mutex},
};
use video::{HardwareVideo, SurfaceSlot};

struct Connection {
    client: Client,
    surface: Arc<SurfaceSlot>,
    fingers: Mutex<Fingers>,
}

fn guard<T>(fallback: T, work: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(fallback)
}

fn text(env: &mut JNIEnv, value: &JString) -> Option<String> {
    if value.is_null() {
        return None;
    }
    env.get_string(value).ok().map(String::from)
}

fn java_text(env: &mut JNIEnv, value: &str) -> jstring {
    env.new_string(value)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `handle` is 0 or a number `connect` returned and `close` has not freed.
unsafe fn connection<'a>(handle: jlong) -> Option<&'a Connection> {
    // SAFETY: as the function's contract says.
    unsafe { (handle as *const Connection).as_ref() }
}

/// 0 for a good link; 1 not a pairing link, 2 damaged, 3 expired.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_rustemudroid_remote_Native_checkLink(
    mut env: JNIEnv,
    _: JClass,
    link: JString,
) -> jint {
    guard(LinkCheck::NotALink as jint, || {
        let link = text(&mut env, &link).unwrap_or_default();
        check_link(&link).0 as jint
    })
}

/// Connects with a pairing link, or to the paired computer at `address`
/// with the certificate `fingerprint` when `link` is null. Returns the
/// connection's number, 0 when the arguments make no connection.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_org_rustemudroid_remote_Native_connect(
    mut env: JNIEnv,
    _: JClass,
    directory: JString,
    name: JString,
    link: JString,
    address: JString,
    fingerprint: JString,
    max_height: jint,
    max_fps: jint,
) -> jlong {
    guard(0, || {
        let Some(directory) = text(&mut env, &directory).map(PathBuf::from) else {
            return 0;
        };
        let name = store::clean_name(&text(&mut env, &name).unwrap_or_default());
        let target = match text(&mut env, &link) {
            Some(link) => match check_link(&link) {
                (LinkCheck::Good, Some(link)) => Target::Pair(link),
                _ => return 0,
            },
            None => {
                let address = text(&mut env, &address).and_then(|a| a.parse().ok());
                let fingerprint =
                    text(&mut env, &fingerprint).and_then(|f| Fingerprint::from_hex(&f));
                match (address, fingerprint) {
                    (Some(address), Some(fingerprint)) => Target::Saved {
                        address,
                        fingerprint,
                    },
                    _ => return 0,
                }
            }
        };
        let options = Options {
            directory,
            name,
            quality: Quality {
                max_height: max_height.clamp(360, 2160) as u32,
                max_fps: max_fps.clamp(15, 120) as u32,
                max_bitrate_kbps: 20_000,
            },
        };
        let surface = Arc::new(SurfaceSlot::default());
        let open_video: OpenVideo = {
            let surface = surface.clone();
            Box::new(move |shared| Box::new(HardwareVideo::new(surface, shared)))
        };
        let open_audio: OpenAudio = Box::new(audio::PhoneSound::open);
        let connection = Connection {
            client: Client::connect(target, options, open_video, open_audio),
            surface,
            fingers: Mutex::new(Fingers::default()),
        };
        Box::into_raw(Box::new(connection)) as jlong
    })
}

/// The surface the pictures go to; null while the app has none.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_rustemudroid_remote_Native_setSurface(
    env: JNIEnv,
    _: JClass,
    handle: jlong,
    surface: JObject,
) {
    guard((), || {
        // SAFETY: the app passes a live connection's number.
        let Some(connection) = (unsafe { connection(handle) }) else {
            return;
        };
        let window = if surface.is_null() {
            None
        } else {
            // SAFETY: `surface` is an `android.view.Surface` and `env` is
            // this thread's environment.
            unsafe { NativeWindow::from_surface(env.get_raw().cast(), surface.as_raw().cast()) }
        };
        if window.is_none() {
            // The fingers on the old picture are lifted.
            for touch in connection.fingers.lock().unwrap().release() {
                connection.client.send(Body::Touch(touch));
            }
        }
        connection.surface.set(window);
    })
}

/// One touch event: the pointer ids, their `x`, `y` pairs as fractions of
/// the picture, and whether each is down.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_rustemudroid_remote_Native_touch(
    env: JNIEnv,
    _: JClass,
    handle: jlong,
    pointers: JIntArray,
    positions: JFloatArray,
    down: JBooleanArray,
) {
    guard((), || {
        // SAFETY: the app passes a live connection's number.
        let Some(connection) = (unsafe { connection(handle) }) else {
            return;
        };
        let count = env.get_array_length(&pointers).unwrap_or(0).clamp(0, 32) as usize;
        let mut ids = vec![0; count];
        let mut xy = vec![0.0; count * 2];
        let mut flags = vec![JNI_FALSE; count];
        if env.get_int_array_region(&pointers, 0, &mut ids).is_err()
            || env.get_float_array_region(&positions, 0, &mut xy).is_err()
            || env.get_boolean_array_region(&down, 0, &mut flags).is_err()
        {
            return;
        }
        let flags: Vec<bool> = flags.iter().map(|f| *f != JNI_FALSE).collect();
        for touch in connection.fingers.lock().unwrap().event(&ids, &xy, &flags) {
            connection.client.send(Body::Touch(touch));
        }
    })
}

/// A key of the phone's keyboard or a controller, by Android key code.
/// Returns whether the computer takes that key.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_rustemudroid_remote_Native_key(
    _: JNIEnv,
    _: JClass,
    handle: jlong,
    code: jint,
    down: jboolean,
) -> jboolean {
    guard(JNI_FALSE, || {
        // SAFETY: the app passes a live connection's number.
        let Some(connection) = (unsafe { connection(handle) }) else {
            return JNI_FALSE;
        };
        let Some(key) = key_name(code) else {
            return JNI_FALSE;
        };
        let event = if down != JNI_FALSE {
            KeyEvent::Down
        } else {
            KeyEvent::Up
        };
        connection.client.send(Body::Key(Key {
            key,
            event: event as i32,
        }));
        1
    })
}

/// Presses and lets go of a key by the engine's name: Android's back, home
/// and recent apps buttons.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_rustemudroid_remote_Native_press(
    mut env: JNIEnv,
    _: JClass,
    handle: jlong,
    name: JString,
) {
    guard((), || {
        // SAFETY: the app passes a live connection's number.
        let Some(connection) = (unsafe { connection(handle) }) else {
            return;
        };
        let Some(key) = text(&mut env, &name) else {
            return;
        };
        if matches!(key.as_str(), "GoBack" | "GoHome" | "AppSwitch") {
            connection.client.send(Body::Key(Key {
                key,
                event: KeyEvent::Press as i32,
            }));
        }
    })
}

/// The connection's state and figures, as JSON.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_rustemudroid_remote_Native_status(
    mut env: JNIEnv,
    _: JClass,
    handle: jlong,
) -> jstring {
    let json = guard(None, || {
        // SAFETY: the app passes a live connection's number.
        unsafe { connection(handle) }.map(|c| c.client.status_json())
    });
    match json {
        Some(json) => java_text(&mut env, &json),
        None => std::ptr::null_mut(),
    }
}

/// Ends the connection and frees its number.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_rustemudroid_remote_Native_close(
    _: JNIEnv,
    _: JClass,
    handle: jlong,
) {
    guard((), || {
        if handle != 0 {
            // SAFETY: the number came from `Box::into_raw` in `connect`, and
            // the app never uses it again.
            let connection = unsafe { Box::from_raw(handle as *mut Connection) };
            for touch in connection.fingers.lock().unwrap().release() {
                connection.client.send(Body::Touch(touch));
            }
            drop(connection);
        }
    })
}

/// The paired computers, most recently used first, as JSON.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_rustemudroid_remote_Native_hosts(
    mut env: JNIEnv,
    _: JClass,
    directory: JString,
) -> jstring {
    let json = guard(String::from("[]"), || {
        let directory = text(&mut env, &directory).map(PathBuf::from);
        directory
            .map(|d| store::load_hosts(&d))
            .and_then(|hosts| serde_json::to_string(&hosts).ok())
            .unwrap_or_else(|| "[]".into())
    });
    java_text(&mut env, &json)
}

/// Forgets a paired computer by its certificate's fingerprint.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_rustemudroid_remote_Native_forget(
    mut env: JNIEnv,
    _: JClass,
    directory: JString,
    fingerprint: JString,
) {
    guard((), || {
        if let (Some(directory), Some(fingerprint)) =
            (text(&mut env, &directory), text(&mut env, &fingerprint))
        {
            let _ = store::forget_host(&PathBuf::from(directory), &fingerprint);
        }
    })
}

/// The pairing link in a camera picture's brightness plane, or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_rustemudroid_remote_Native_findLink(
    mut env: JNIEnv,
    _: JClass,
    luma: JByteArray,
    width: jint,
    height: jint,
    stride: jint,
) -> jstring {
    let found = guard(None, || {
        let bytes = env.convert_byte_array(&luma).ok()?;
        crate::qr::find_link(
            &bytes,
            width.max(0) as usize,
            height.max(0) as usize,
            stride.max(0) as usize,
        )
    });
    match found {
        Some(link) => java_text(&mut env, &link),
        None => std::ptr::null_mut(),
    }
}
