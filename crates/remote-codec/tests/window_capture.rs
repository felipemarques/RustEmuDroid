//! A window of this test, painted in four coloured quarters, captured from
//! the compositor, cut to its client area, scaled on the graphics card and
//! compressed by the card's encoder straight from the texture: the decoded
//! picture has the four colours where they were. The same through memory.
//!
//! It needs a desktop and a graphics card with an H.264 encoder, so it only
//! runs when asked for: `cargo test -p remote-codec --test window_capture --
//! --ignored`.
#![cfg(windows)]

use std::time::{Duration, Instant};

use remote_codec::{HardwareEncoder, capture::WindowCapture, open_decoder};
use remote_core::codec::{EncoderConfig, RawFrame};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, InvalidateRect,
            PAINTSTRUCT,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, MSG,
            PM_REMOVE, PeekMessageW, RegisterClassW, TranslateMessage, WINDOW_EX_STYLE, WM_PAINT,
            WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        },
    },
    core::w,
};

/// Red, green, blue and white, as (R, G, B), for the quarters in reading order.
const QUARTERS: [[u8; 3]; 4] = [[220, 30, 30], [30, 200, 30], [30, 30, 220], [240, 240, 240]];

extern "system" fn paint(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: plain painting calls inside WM_PAINT on this test's window.
    unsafe {
        if message == WM_PAINT {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(window, &mut ps);
            let mut client = RECT::default();
            let _ = GetClientRect(window, &mut client);
            let (w, h) = (client.right, client.bottom);
            for (i, [r, g, b]) in QUARTERS.iter().enumerate() {
                let (x, y) = ((i as i32 % 2) * w / 2, (i as i32 / 2) * h / 2);
                let rect = RECT {
                    left: x,
                    top: y,
                    right: x + w / 2,
                    bottom: y + h / 2,
                };
                let brush =
                    CreateSolidBrush(COLORREF(*r as u32 | (*g as u32) << 8 | (*b as u32) << 16));
                FillRect(dc, &rect, brush);
                let _ = DeleteObject(brush.into());
            }
            let _ = EndPaint(window, &ps);
            return LRESULT(0);
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}

fn pump() {
    // SAFETY: the usual message loop step on this thread's queue.
    unsafe {
        let mut message = MSG::default();
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn quarter_colour(rgba: &[u8], width: u32, height: u32, quarter: usize) -> [u8; 3] {
    let x = (quarter as u32 % 2) * width / 2 + width / 4;
    let y = (quarter as u32 / 2) * height / 2 + height / 4;
    let i = ((y * width + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2]]
}

fn close(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter()
        .zip(b)
        .all(|(x, y)| (*x as i32 - y as i32).abs() <= 24)
}

#[test]
#[ignore = "needs a desktop and a graphics card's encoder"]
fn a_window_reaches_the_encoder_as_a_texture() {
    // SAFETY: a window class and window of this test, destroyed at the end.
    let window = unsafe {
        let instance = GetModuleHandleW(None).unwrap();
        let class = WNDCLASSW {
            lpfnWndProc: Some(paint),
            hInstance: instance.into(),
            lpszClassName: w!("RemoteCodecCaptureTest"),
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("RemoteCodecCaptureTest"),
            w!("capture test"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            120,
            120,
            700,
            460,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .unwrap()
    };
    let started = Instant::now();
    while started.elapsed() < Duration::from_millis(500) {
        pump();
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut capture =
        WindowCapture::start(window.0 as isize, Duration::from_millis(1)).expect("capture");
    let mut client = RECT::default();
    // SAFETY: a plain call on this test's window.
    unsafe { GetClientRect(window, &mut client).unwrap() };
    let origin = capture.client_origin().expect("client origin");
    let crop = [
        origin[0] as u32,
        origin[1] as u32,
        client.right as u32,
        client.bottom as u32,
    ];
    let size = [320, 200];
    let config = EncoderConfig {
        width: size[0],
        height: size[1],
        fps: 30,
        bitrate_bps: 2_000_000,
        keyframe_interval: Duration::from_secs(60),
    };
    let mut encoder = HardwareEncoder::on_device(config, capture.device()).expect("encoder");
    let mut decoder = open_decoder().unwrap();
    let mut decoded = None;
    let mut read = None;
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut n = 0u64;
    while decoded.is_none() && Instant::now() < deadline {
        // A new picture of the window every round.
        // SAFETY: a plain call on this test's window.
        unsafe {
            let _ = InvalidateRect(Some(window), None, true);
        }
        pump();
        let Some(picture) = capture.next(Duration::from_millis(100)).unwrap() else {
            continue;
        };
        if read.is_none() {
            read = Some(capture.read(&picture, crop, size).unwrap());
        }
        let Some(texture) = encoder.surface().unwrap() else {
            continue;
        };
        capture.scale(&picture, crop, &texture).unwrap();
        drop(picture);
        n += 1;
        for unit in encoder.encode_surface(texture, n * 33_333, n == 1).unwrap() {
            if let Some(frame) = decoder.decode(&unit.data).unwrap() {
                decoded = Some(frame);
            }
        }
    }
    // SAFETY: the test's own window.
    unsafe {
        let _ = DestroyWindow(window);
    }
    // Gone before the capture and the encoder that read it.
    pump();
    drop(encoder);
    drop(capture);
    let frame = decoded.expect("a decoded picture");
    assert_eq!((frame.width, frame.height), (size[0], size[1]));
    let read = read.unwrap();
    let raw = RawFrame {
        width: size[0],
        height: size[1],
        rgba: &read,
        timestamp_us: 0,
    };
    assert!(raw.is_complete());
    for (quarter, want) in QUARTERS.iter().enumerate() {
        let got = quarter_colour(&frame.rgba, frame.width, frame.height, quarter);
        assert!(
            close(got, *want),
            "texture quarter {quarter}: {got:?}, not {want:?}"
        );
        let got = quarter_colour(&read, size[0], size[1], quarter);
        assert!(
            close(got, *want),
            "memory quarter {quarter}: {got:?}, not {want:?}"
        );
    }
}
