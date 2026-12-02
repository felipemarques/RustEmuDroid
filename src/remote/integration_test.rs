//! The whole way on this machine: the stand-in engine draws numbered frames
//! and records the touches it gets; the host shares it on the loopback
//! interface with the software encoder; a client pairs with the link,
//! decodes, reads the numbers back, touches, asks for a keyframe, lives
//! through packet loss, and is refused once unpaired or revoked. The host
//! runs as in the panel, whose picture the client's own window covers: the
//! device gets Android's picture only, at the size the panel shows it, and
//! its touches reach Android.
use super::{
    EngineLink, HostCommand, HostOptions, PanelView, PanelWatch, RemoteHost,
    client::{ClientOptions, ClientState, RemoteClient, Target},
};
use crate::display::fake_engine::{FakeEngine, Files, read_barcode};
use remote_core::{
    codec::EncoderChoice,
    identity::Fingerprint,
    pairing::PairLink,
    proto::{self, Body, Contact, Quality, RefusedReason, Touch},
    session::Loss,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

fn wait_for(limit: Duration, what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < limit, "waited {limit:?} for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn client(target: Target, directory: &std::path::Path, name: &str) -> RemoteClient {
    RemoteClient::connect_with(
        target,
        ClientOptions {
            directory: directory.to_owned(),
            name: name.into(),
            quality: Quality {
                max_height: 720,
                max_fps: 60,
                max_bitrate_kbps: 4_000,
            },
        },
        Arc::new(|| {}),
        remote_codec::open_decoder,
    )
}

/// The numbers of the pictures the client decoded, as they come, with the
/// latency of each counted as if shown at once.
fn numbers(client: &RemoteClient, seen: &mut Vec<u32>) {
    let mut shared = client.shared.lock().unwrap();
    if !std::mem::take(&mut shared.fresh) {
        return;
    }
    let Some(picture) = &shared.picture else {
        return;
    };
    let (number, stamp, decoded_us) = (
        read_barcode(
            &picture.frame.rgba,
            picture.frame.width,
            picture.frame.height,
        ),
        picture.stamp,
        picture.decoded_us,
    );
    if let Some(stamp) = stamp {
        shared.presented(&stamp, decoded_us);
    }
    seen.extend(number);
}

#[test]
fn a_paired_client_sees_the_frames_touches_android_and_is_refused_once_revoked() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let engine = FakeEngine::new([640, 360], Files::Posix, []);
    engine.draw_barcodes();
    engine.post(1);
    let channel = runtime.block_on(engine.serve_channel());
    engine.draw(Duration::from_millis(16));
    let temp = tempfile::tempdir().unwrap();
    let loss = Loss::default();
    let mut options = HostOptions::new("Test PC".into());
    options.port = 0;
    options.bind = vec!["127.0.0.1".parse().unwrap()];
    options.encoder = EncoderChoice::Software;
    options.loss = Some(loss.clone());
    // The panel shows Android at 480×270 under a window of the client's own
    // (no real window: it is never captured while covered).
    let panel = PanelWatch::default();
    *panel.lock().unwrap() = Some(PanelView {
        window: 0,
        rect: [0, 0, 480, 270],
        rotation: 0,
        covered: true,
        cleared: None,
    });
    options.panel = Some(panel.clone());
    let host = RemoteHost::start_with(
        EngineLink::Direct(channel),
        temp.path().join("host"),
        options,
        Arc::new(|| {}),
        Arc::new(remote_codec::open_encoder),
    );
    wait_for(Duration::from_secs(10), "the host to listen", || {
        !host.status().listening.is_empty()
    });
    let status = host.status();
    assert!(status.error.is_none(), "{:?}", status.error);
    let address = status.listening[0];
    assert!(address.ip().is_loopback());

    // Before pairing: a device that only knows the host is turned away.
    let host_fingerprint = {
        host.send(HostCommand::OpenPairing);
        wait_for(Duration::from_secs(5), "the pairing link", || {
            host.status().pairing.is_some()
        });
        let link = PairLink::parse(&host.status().pairing.unwrap().link).unwrap();
        assert_eq!(link.address, address);
        link
    };
    let stranger = client(
        Target::Saved {
            address,
            fingerprint: host_fingerprint.fingerprint,
        },
        &temp.path().join("stranger"),
        "Stranger",
    );
    wait_for(Duration::from_secs(10), "the stranger's refusal", || {
        stranger.state() == ClientState::Refused(RefusedReason::NotPaired)
    });
    drop(stranger);
    // A wrong host certificate fails before anything is sent.
    let impostor = client(
        Target::Saved {
            address,
            fingerprint: Fingerprint::of(b"someone else"),
        },
        &temp.path().join("stranger"),
        "Stranger",
    );
    wait_for(Duration::from_secs(10), "the wrong certificate", || {
        matches!(impostor.state(), ClientState::Failed(_))
    });
    drop(impostor);

    // Pairing with the link.
    let phone_dir = temp.path().join("phone");
    let phone = client(Target::Pair(host_fingerprint.clone()), &phone_dir, "Phone");
    wait_for(Duration::from_secs(15), "the session", || {
        phone.state() == ClientState::Connected
    });
    assert_eq!(host.status().devices.len(), 1);
    assert!(host.status().pairing.is_none(), "the secret works once");
    let session = &host.status().sessions[0];
    assert_eq!(
        session.safety_number,
        phone.shared.lock().unwrap().safety_number
    );
    assert_eq!(session.safety_number.len(), 6);

    // The frames arrive in order and with their numbers.
    let mut seen = vec![];
    wait_for(Duration::from_secs(15), "decoded frames", || {
        numbers(&phone, &mut seen);
        seen.len() >= 60
    });
    assert!(
        seen.windows(2).all(|w| w[0] <= w[1]),
        "out of order: {seen:?}"
    );
    let drawn = engine.drawn();
    assert!(
        *seen.last().unwrap() + 30 >= drawn,
        "behind the engine: {} of {drawn}",
        seen.last().unwrap()
    );
    // From the engine, never from the covered window; on Windows (where the
    // window is a source) at the size the panel shows.
    wait_for(Duration::from_secs(5), "the session's source", || {
        host.status().sessions[0].stats.source == "engine"
    });
    let size = {
        let shared = phone.shared.lock().unwrap();
        let frame = &shared.picture.as_ref().unwrap().frame;
        [frame.width, frame.height]
    };
    if cfg!(windows) {
        assert_eq!(size, [480, 270]);
    } else {
        assert_eq!(size, [640, 360]);
    }

    // A touch reaches the engine with the remote ids and the engine's pixels.
    phone.send(Body::Touch(Touch {
        contacts: vec![Contact {
            id: 2,
            x: 0.25,
            y: 0.5,
            down: true,
        }],
    }));
    phone.send(Body::Touch(Touch {
        contacts: vec![Contact {
            id: 2,
            x: 0.25,
            y: 0.5,
            down: false,
        }],
    }));
    wait_for(Duration::from_secs(5), "the touches", || {
        engine.touches().len() >= 2
    });
    let touches = engine.touches();
    let first = &touches[0].touches[0];
    assert_eq!((first.x, first.y, first.identifier), (160, 180, 18));
    assert!(first.pressure > 0);
    assert_eq!(touches[1].touches[0].pressure, 0);
    // And a key, by its name.
    phone.send(Body::Key(proto::Key {
        key: "KeyW".into(),
        event: proto::KeyEvent::Down as i32,
    }));
    wait_for(Duration::from_secs(5), "the key", || {
        !engine.keys().is_empty()
    });
    assert_eq!(engine.keys()[0].key, "KeyW");

    // A keyframe follows a request.
    let before = phone.shared.lock().unwrap().keyframes;
    std::thread::sleep(Duration::from_millis(500));
    let asked = Instant::now();
    phone.request_keyframe();
    wait_for(Duration::from_secs(2), "the keyframe", || {
        phone.shared.lock().unwrap().keyframes > before
    });
    let after = asked.elapsed();
    assert!(after < Duration::from_secs(1), "keyframe after {after:?}");

    // Packet loss: frames keep coming.
    loss.set_per_mille(50);
    let during = seen.len();
    wait_for(Duration::from_secs(15), "frames through the loss", || {
        numbers(&phone, &mut seen);
        seen.len() >= during + 60
    });
    loss.set_per_mille(0);
    let stats = phone.shared.lock().unwrap().stats.clone();
    let latency = stats.latency_p50_ms;
    assert!(
        latency.is_some_and(|ms| ms > 0.0 && ms < 1000.0),
        "latency {latency:?}"
    );

    // Revoked: the session ends and the device is turned away afterwards.
    let device = host.status().devices[0].id.clone();
    host.send(HostCommand::Revoke(device));
    wait_for(Duration::from_secs(10), "the revocation", || {
        phone.state() == ClientState::Refused(RefusedReason::Revoked)
    });
    drop(phone);
    let again = client(
        Target::Saved {
            address,
            fingerprint: host_fingerprint.fingerprint,
        },
        &phone_dir,
        "Phone",
    );
    wait_for(
        Duration::from_secs(10),
        "the refusal after revoking",
        || again.state() == ClientState::Refused(RefusedReason::NotPaired),
    );
    drop(again);
    assert!(host.status().sessions.is_empty());
    drop(host);
    engine.shut_down();
}
