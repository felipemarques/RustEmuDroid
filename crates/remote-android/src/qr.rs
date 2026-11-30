//! Reads the pairing code the computer shows, from the brightness plane of
//! a camera picture.

/// The pairing link in a picture of `width` × `height` brightness values,
/// `stride` bytes apart from row to row; `None` when no pairing code is seen.
pub fn find_link(luma: &[u8], width: usize, height: usize, stride: usize) -> Option<String> {
    if width == 0 || height == 0 || stride < width || luma.len() < stride * (height - 1) + width {
        return None;
    }
    // Every second pixel of a camera preview is plenty for a code that fills
    // a good part of it, and four times faster.
    let step = if width >= 1200 && height >= 700 { 2 } else { 1 };
    let (w, h) = (width / step, height / step);
    let mut image = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| {
        luma[y * step * stride + x * step]
    });
    image
        .detect_grids()
        .into_iter()
        .filter_map(|grid| grid.decode().ok().map(|(_, text)| text))
        .find(|text| remote_core::pairing::PairLink::parse(text).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The code of `text` drawn black on white, `scale` pixels per module,
    /// in a picture with a margin and a stride wider than the picture.
    fn picture(text: &str, scale: usize) -> (Vec<u8>, usize, usize, usize) {
        let code = qrcode::QrCode::new(text.as_bytes()).unwrap();
        let modules = code.width();
        let colors = code.to_colors();
        let margin = 4 * scale;
        let side = modules * scale + 2 * margin;
        let stride = side + 7;
        let mut luma = vec![255u8; stride * side];
        for y in 0..modules * scale {
            for x in 0..modules * scale {
                if colors[(y / scale) * modules + x / scale] == qrcode::Color::Dark {
                    luma[(y + margin) * stride + x + margin] = 0;
                }
            }
        }
        (luma, side, side, stride)
    }

    #[test]
    fn a_pairing_code_is_read_and_other_codes_are_not() {
        let link = remote_core::pairing::PairLink {
            address: "192.168.1.20:47800".parse().unwrap(),
            fingerprint: remote_core::identity::Fingerprint([7; 32]),
            secret: [9; 16],
            expires: 1_900_000_000,
        }
        .to_url();
        let (luma, w, h, stride) = picture(&link, 4);
        assert_eq!(
            find_link(&luma, w, h, stride).as_deref(),
            Some(link.as_str())
        );
        let (other, w, h, stride) = picture("https://example.invalid/", 4);
        assert_eq!(find_link(&other, w, h, stride), None);
        assert_eq!(find_link(&[0; 10], 4, 4, 4), None);
    }
}
