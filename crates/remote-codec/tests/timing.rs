//! Per-picture times of the encoders and the decoder at 1920x1080 and
//! 1280x720. Run on purpose, on an idle machine:
//! `cargo test --release -p remote-codec --test timing -- --ignored --nocapture`
mod common;

use std::time::{Duration, Instant};

use common::pattern;
use remote_codec::{color, open_decoder, open_encoder_on};
use remote_core::codec::{EncoderChoice, EncoderConfig, RawFrame};

const FRAMES: usize = 240;
const DISTINCT: u32 = 30;

fn summary(times: &mut [Duration]) -> String {
    times.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let mean = times.iter().sum::<Duration>() / times.len() as u32;
    format!(
        "mean {:.2} ms, median {:.2} ms, 95th {:.2} ms",
        ms(mean),
        ms(times[times.len() / 2]),
        ms(times[times.len() * 95 / 100])
    )
}

#[test]
#[ignore = "timing, run on purpose"]
fn encode_and_decode_times() {
    for (width, height, bitrate_bps, noisy) in [
        (1920, 1080, 8_000_000, false),
        (1920, 1080, 8_000_000, true),
        (1280, 720, 5_000_000, false),
        (1280, 720, 5_000_000, true),
    ] {
        let content = if noisy { "busy" } else { "plain" };
        println!(
            "-- {width}x{height}, {content} content, {} kbit/s target",
            bitrate_bps / 1000
        );
        let pictures: Vec<Vec<u8>> = (0..DISTINCT)
            .map(|n| pattern(width, height, n * 4, noisy))
            .collect();
        let raw = |n: usize| RawFrame {
            width,
            height,
            rgba: &pictures[n % DISTINCT as usize],
            timestamp_us: n as u64 * 16_667,
        };

        let mut nv12 = vec![0; color::nv12_len(width, height)];
        let mut times = vec![];
        for n in 0..FRAMES {
            let start = Instant::now();
            color::rgba_to_nv12(&raw(n), &mut nv12).unwrap();
            times.push(start.elapsed());
        }
        println!("{width}x{height} RGBA to NV12: {}", summary(&mut times));

        for choice in [EncoderChoice::Hardware, EncoderChoice::Software] {
            let config = EncoderConfig {
                width,
                height,
                fps: 60,
                bitrate_bps,
                keyframe_interval: Duration::from_secs(2),
            };
            // The adapter for the hardware encoder: the text in
            // `REMOTE_CODEC_TEST_ADAPTER`, else the system's first one.
            let adapter = std::env::var("REMOTE_CODEC_TEST_ADAPTER").ok();
            let mut encoder = match open_encoder_on(choice, config, adapter.as_deref()) {
                Ok(encoder) => encoder,
                Err(e) => {
                    println!("{width}x{height} {choice:?}: not available ({e})");
                    continue;
                }
            };
            let mut times = vec![];
            let mut outputs = vec![];
            let mut on_time = 0;
            for n in 0..FRAMES {
                let frame = raw(n);
                let start = Instant::now();
                let out = encoder.encode(&frame, false).unwrap();
                times.push(start.elapsed());
                on_time += out
                    .iter()
                    .filter(|o| o.timestamp_us == frame.timestamp_us)
                    .count();
                outputs.extend(out);
            }
            let bytes: usize = outputs.iter().map(|o| o.data.len()).sum();
            println!(
                "{width}x{height} {} encode (conversion included): {}; {on_time} of {FRAMES} pictures came out of their own call; {} kbit/s",
                encoder.describe(),
                summary(&mut times[10..].to_vec()),
                bytes as u64 * 8 * 60 / FRAMES as u64 / 1000
            );

            let mut decoder = open_decoder().unwrap();
            let mut times = vec![];
            for out in &outputs {
                let start = Instant::now();
                let picture = decoder.decode(&out.data).unwrap();
                times.push(start.elapsed());
                assert!(picture.is_some());
            }
            println!(
                "{width}x{height} decode of the {} stream (RGBA out): {}",
                encoder.describe(),
                summary(&mut times)
            );
        }
    }
}
