//! A synthetic moving picture for the codec tests: colour bars, a block that
//! moves across them, a strip of noise that scrolls (so the encoder has real
//! work at any bitrate) and the frame number as a barcode along the top.
#![allow(dead_code)]

pub const BARS: [[u8; 3]; 8] = [
    [235, 235, 235],
    [235, 235, 16],
    [16, 235, 235],
    [16, 235, 16],
    [235, 16, 235],
    [235, 16, 16],
    [16, 16, 235],
    [16, 16, 16],
];
/// Bits of the frame number drawn along the top.
pub const CODE_BITS: u32 = 12;
pub const CODE_HEIGHT: u32 = 24;

fn noise(x: u32, y: u32) -> u8 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    (h >> 24) as u8
}

/// The picture for frame `n`. Its edges sit on even pixels, so the 4:2:0
/// colour planes do not smear one colour into the next and the quality
/// measured is the codec's.
pub fn pattern(width: u32, height: u32, n: u32, noisy: bool) -> Vec<u8> {
    let mut rgba = vec![0u8; width as usize * height as usize * 4];
    let block = (width / 8).max(8) & !1;
    let block_x = ((n * 8) % width.saturating_sub(block).max(1)) & !1;
    let block_y = height / 2 & !1;
    let cell = (width / CODE_BITS).max(2) & !1;
    let noise_top = height * 3 / 4 & !1;
    for y in 0..height {
        for x in 0..width {
            let i = (y as usize * width as usize + x as usize) * 4;
            let mut rgb = BARS[((x & !1) * 8 / width) as usize];
            if y < CODE_HEIGHT {
                let bit = x / cell;
                let on = bit < CODE_BITS && (n >> (CODE_BITS - 1 - bit)) & 1 == 1;
                rgb = if on { [235; 3] } else { [16; 3] };
            } else if (block_x..block_x + block).contains(&x)
                && (block_y..block_y + (block.min(height / 4) & !1)).contains(&y)
            {
                rgb = [200, 120, 40];
            } else if noisy && y >= noise_top {
                let v = noise(x + n * 13, y);
                rgb = [v, v.wrapping_mul(3), v.wrapping_add(90)];
            }
            rgba[i..i + 3].copy_from_slice(&rgb);
            rgba[i + 3] = 255;
        }
    }
    rgba
}

/// Reads the frame number back from a decoded picture.
pub fn read_code(rgba: &[u8], width: u32) -> u32 {
    let cell = (width / CODE_BITS).max(2) & !1;
    let y = CODE_HEIGHT / 2;
    let mut n = 0;
    for bit in 0..CODE_BITS {
        let x = bit * cell + cell / 2;
        let i = (y as usize * width as usize + x as usize) * 4;
        n = (n << 1) | u32::from(rgba[i + 1] > 128);
    }
    n
}

/// PSNR of the colour channels of `decoded` against the first `width` x
/// `height` pixels of `source` (which may be wider by a cropped column).
pub fn psnr(source: &[u8], source_width: u32, decoded: &[u8], width: u32, height: u32) -> f64 {
    let mut sum = 0f64;
    for y in 0..height as usize {
        for x in 0..width as usize {
            let a = (y * source_width as usize + x) * 4;
            let b = (y * width as usize + x) * 4;
            for c in 0..3 {
                let d = f64::from(source[a + c]) - f64::from(decoded[b + c]);
                sum += d * d;
            }
        }
    }
    let mse = sum / f64::from(width * height * 3);
    if mse == 0.0 {
        return 99.0;
    }
    10.0 * (255.0f64 * 255.0 / mse).log10()
}

/// Mean colour of a rectangle, per channel.
pub fn mean(rgba: &[u8], width: u32, x0: u32, y0: u32, w: u32, h: u32) -> [f64; 3] {
    let mut sum = [0f64; 3];
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            let i = (y as usize * width as usize + x as usize) * 4;
            for c in 0..3 {
                sum[c] += f64::from(rgba[i + c]);
            }
        }
    }
    sum.map(|s| s / f64::from(w * h))
}
