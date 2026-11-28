//! Pictures go through an encoder and the decoder and come back recognisable:
//! the right size, the right colours, the right frame, keyframes where they
//! were asked for with their parameter sets in front, and a lower bitrate
//! giving smaller pictures.
mod common;

use std::time::Duration;

use common::{BARS, CODE_HEIGHT, mean, pattern, psnr, read_code};
use remote_codec::{
    color::encoded_size, open_decoder, open_encoder, open_encoder_on, parameter_sets_lead,
};
use remote_core::codec::{
    EncodedFrame, Encoder, EncoderChoice, EncoderConfig, RawFrame, is_keyframe,
};

const FRAME_US: u64 = 33_333;

fn config(width: u32, height: u32, bitrate_bps: u32) -> EncoderConfig {
    EncoderConfig {
        width,
        height,
        fps: 30,
        bitrate_bps,
        // Longer than the tests run, so every keyframe after the first is a
        // requested one.
        keyframe_interval: Duration::from_secs(60),
    }
}

fn frame(rgba: &[u8], width: u32, height: u32, n: u32) -> RawFrame<'_> {
    RawFrame {
        width,
        height,
        rgba,
        timestamp_us: u64::from(n) * FRAME_US,
    }
}

fn number(out: &EncodedFrame) -> u32 {
    (out.timestamp_us / FRAME_US) as u32
}

/// The graphics adapter the hardware tests run on: the text in
/// `REMOTE_CODEC_TEST_ADAPTER`, else the system's first adapter.
pub fn test_adapter() -> Option<String> {
    std::env::var("REMOTE_CODEC_TEST_ADAPTER")
        .ok()
        .filter(|a| !a.is_empty())
}

fn hardware(config: EncoderConfig) -> Option<Box<dyn Encoder>> {
    match open_encoder_on(EncoderChoice::Hardware, config, test_adapter().as_deref()) {
        Ok(encoder) => {
            println!("encoder: {}", encoder.describe());
            assert!(encoder.describe().starts_with("hardware ("));
            assert!(encoder.is_hardware());
            Some(encoder)
        }
        Err(e) => {
            println!("note: no hardware encoder opened here, so its test is skipped ({e})");
            None
        }
    }
}

/// Encodes 60 frames, asking for a keyframe at frame 30, and checks what
/// comes back. A hardware encoder may still hold the last pictures.
fn round_trip(mut encoder: Box<dyn Encoder>, width: u32, height: u32, exact: bool) {
    const FRAMES: u32 = 60;
    const REQUEST: u32 = 30;
    let (ew, eh) = encoded_size(width, height).unwrap();
    let mut sources = vec![];
    let mut outputs = vec![];
    for n in 0..FRAMES {
        let pixels = pattern(width, height, n, false);
        let out = encoder
            .encode(&frame(&pixels, width, height, n), n == REQUEST)
            .unwrap();
        if exact {
            assert_eq!(out.len(), 1, "frame {n} gave {} pictures", out.len());
        }
        outputs.extend(out);
        sources.push(pixels);
    }
    assert!(
        outputs.len() >= FRAMES as usize - 3,
        "only {} of {FRAMES} pictures came out",
        outputs.len()
    );

    let first = &outputs[0];
    assert_eq!(number(first), 0);
    assert!(
        first.keyframe && is_keyframe(&first.data),
        "the first picture is not IDR"
    );
    let requested = outputs
        .iter()
        .find(|out| number(out) == REQUEST)
        .expect("the requested keyframe came out");
    assert!(
        requested.keyframe && is_keyframe(&requested.data),
        "the requested picture is not IDR"
    );
    let keyframes = outputs.iter().filter(|out| out.keyframe).count();
    if exact {
        assert_eq!(keyframes, 2, "keyframes only where asked for");
    }
    for out in &outputs {
        assert_eq!(
            out.keyframe,
            is_keyframe(&out.data),
            "frame {}",
            number(out)
        );
        if out.keyframe {
            assert!(
                parameter_sets_lead(&out.data),
                "keyframe {} without SPS/PPS in front",
                number(out)
            );
        }
    }

    let mut decoder = open_decoder().unwrap();
    let mut worst = f64::MAX;
    for out in &outputs {
        let n = number(out);
        let picture = decoder
            .decode(&out.data)
            .unwrap()
            .unwrap_or_else(|| panic!("frame {n} decoded to nothing"));
        assert_eq!((picture.width, picture.height), (ew, eh));
        assert_eq!(picture.rgba.len(), (ew * eh * 4) as usize);
        assert_eq!(
            read_code(&picture.rgba, ew),
            n,
            "frame {n} came back as another one"
        );
        let quality = psnr(&sources[n as usize], width, &picture.rgba, ew, eh);
        if n < 3 || n == REQUEST {
            println!("frame {n}: {} bytes, PSNR {quality:.1} dB", out.data.len());
        }
        worst = worst.min(quality);
        assert!(quality > 30.0, "frame {n}: PSNR {quality:.1} dB");
        // The bars between the barcode and the moving block keep their colour.
        let bar_width = ew / 8;
        for (k, colour) in BARS.iter().enumerate() {
            let got = mean(
                &picture.rgba,
                ew,
                k as u32 * bar_width + bar_width / 4,
                CODE_HEIGHT + 8,
                bar_width / 2,
                eh / 2 - CODE_HEIGHT - 16,
            );
            for c in 0..3 {
                let diff = (got[c] - f64::from(colour[c])).abs();
                assert!(diff < 6.0, "frame {n}, bar {k}: {got:?} for {colour:?}");
            }
        }
    }
    println!(
        "{}: {} pictures, worst PSNR {worst:.1} dB",
        encoder.describe(),
        outputs.len()
    );
}

/// Sum of the picture sizes for frames `from..to`.
fn bytes(outputs: &[EncodedFrame], from: u32, to: u32) -> usize {
    outputs
        .iter()
        .filter(|out| (from..to).contains(&number(out)))
        .map(|out| out.data.len())
        .sum()
}

fn bitrate_drop(mut encoder: Box<dyn Encoder>, width: u32, height: u32) {
    let mut outputs = vec![];
    for n in 0..180u32 {
        if n == 90 {
            encoder.set_bitrate(300_000).unwrap();
        }
        let pixels = pattern(width, height, n, true);
        outputs.extend(
            encoder
                .encode(&frame(&pixels, width, height, n), false)
                .unwrap(),
        );
    }
    let before = bytes(&outputs, 30, 90);
    let after = bytes(&outputs, 120, 180);
    println!(
        "{}: {} kbit/s before the change, {} kbit/s after",
        encoder.describe(),
        before * 8 / 2 / 1000,
        after * 8 / 2 / 1000
    );
    assert!(
        after * 2 < before,
        "the lower bitrate did not shrink the pictures ({before} -> {after} bytes)"
    );
}

#[test]
fn software_round_trip() {
    let encoder = open_encoder(EncoderChoice::Software, config(640, 360, 2_000_000)).unwrap();
    assert_eq!(encoder.describe(), "software");
    assert!(!encoder.is_hardware());
    round_trip(encoder, 640, 360, true);
}

#[test]
fn software_round_trip_with_an_odd_size() {
    let encoder = open_encoder(EncoderChoice::Software, config(321, 241, 1_000_000)).unwrap();
    round_trip(encoder, 321, 241, true);
}

#[test]
fn software_bitrate_change_takes_effect() {
    let encoder = open_encoder(EncoderChoice::Software, config(640, 360, 3_000_000)).unwrap();
    bitrate_drop(encoder, 640, 360);
}

#[test]
fn hardware_round_trip_when_present() {
    if let Some(encoder) = hardware(config(640, 360, 2_000_000)) {
        round_trip(encoder, 640, 360, false);
    }
}

#[test]
fn hardware_bitrate_change_takes_effect_when_present() {
    if let Some(encoder) = hardware(config(640, 360, 3_000_000)) {
        bitrate_drop(encoder, 640, 360);
    }
}

#[test]
fn auto_opens_one_of_them() {
    let adapter = test_adapter();
    let encoder = open_encoder_on(
        EncoderChoice::Auto,
        config(320, 240, 500_000),
        adapter.as_deref(),
    )
    .unwrap();
    let kind = encoder.describe();
    println!("auto: {kind}");
    assert!(
        kind.starts_with("hardware (") || kind == "software",
        "{kind}"
    );
    assert_eq!(encoder.is_hardware(), kind != "software");
    // The availability check looks at the system's first adapter, so it
    // only runs when the tests are not pointed at another one.
    if adapter.is_none() {
        assert_eq!(
            remote_codec::hardware_encoder_available(),
            encoder.is_hardware(),
            "Auto and the availability check disagree"
        );
    }
}

#[test]
fn a_picture_of_the_wrong_size_is_refused() {
    let mut encoder = open_encoder(EncoderChoice::Software, config(64, 64, 200_000)).unwrap();
    let pixels = vec![0; 32 * 32 * 4];
    assert!(encoder.encode(&frame(&pixels, 32, 32, 0), false).is_err());
    let short = vec![0; 10];
    assert!(encoder.encode(&frame(&short, 64, 64, 0), false).is_err());
}

#[test]
fn the_decoder_waits_for_a_keyframe() {
    let mut encoder = open_encoder(EncoderChoice::Software, config(160, 96, 300_000)).unwrap();
    let mut outputs = vec![];
    for n in 0..5 {
        let pixels = pattern(160, 96, n, false);
        outputs.extend(encoder.encode(&frame(&pixels, 160, 96, n), n == 3).unwrap());
    }
    let mut decoder = open_decoder().unwrap();
    // Joining late: the pictures before the next keyframe give nothing.
    assert!(decoder.decode(&outputs[1].data).unwrap().is_none());
    assert!(decoder.decode(&outputs[2].data).unwrap().is_none());
    assert!(decoder.decode(&outputs[3].data).unwrap().is_some());
    assert!(decoder.decode(&outputs[4].data).unwrap().is_some());
}

/// A still picture with bitrate to spare drives a hardware encoder to its
/// finest quantiser; the stream must stay within what the decoder takes.
#[test]
fn hardware_stream_with_bitrate_to_spare_decodes_when_present() {
    let (width, height) = (1280, 720);
    let mut config = config(width, height, 8_000_000);
    config.fps = 60;
    config.keyframe_interval = Duration::from_secs(2);
    let Some(mut encoder) = hardware(config) else {
        return;
    };
    let pictures: Vec<Vec<u8>> = (0..30)
        .map(|n| pattern(width, height, n * 4, false))
        .collect();
    let mut decoder = open_decoder().unwrap();
    let mut decoded = 0;
    for n in 0..240u32 {
        let pixels = &pictures[n as usize % pictures.len()];
        for out in encoder
            .encode(&frame(pixels, width, height, n), false)
            .unwrap()
        {
            let picture = decoder
                .decode(&out.data)
                .unwrap_or_else(|e| panic!("frame {}: {e}", number(&out)));
            assert!(picture.is_some(), "frame {} gave no picture", number(&out));
            decoded += 1;
        }
    }
    assert!(decoded >= 237, "only {decoded} pictures decoded");
}
