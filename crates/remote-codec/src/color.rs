//! Colour conversion between the engine's RGBA pictures and the YUV 4:2:0
//! layouts the encoders take.
//!
//! Every path uses the same colour description: BT.601 coefficients with the
//! limited ("studio") range, which is what a decoder assumes when the stream
//! says nothing, so the colours come back as they went in. The software
//! encoder also writes it into the stream.
//!
//! H.264 4:2:0 needs an even width and height. A picture with an odd size
//! loses its last column and/or row: the stream is `width & !1` by
//! `height & !1` pixels (see [`encoded_size`]).
use remote_core::codec::{CodecError, RawFrame};
use yuvutils_rs::{
    BufferStoreMut, YuvBiPlanarImageMut, YuvConversionMode, YuvPlanarImage, YuvPlanarImageMut,
    YuvRange, YuvStandardMatrix,
};

const RANGE: YuvRange = YuvRange::Limited;
const MATRIX: YuvStandardMatrix = YuvStandardMatrix::Bt601;
const MODE: YuvConversionMode = YuvConversionMode::Balanced;

/// The size of the stream for pictures of `width` by `height`: odd sizes
/// drop their last column or row.
pub fn encoded_size(width: u32, height: u32) -> Result<(u32, u32), CodecError> {
    let size = (width & !1, height & !1);
    if size.0 == 0 || size.1 == 0 {
        return Err(format!("a {width}x{height} picture is too small to encode").into());
    }
    Ok(size)
}

fn check(frame: &RawFrame) -> Result<(u32, u32), CodecError> {
    if !frame.is_complete() {
        return Err(format!(
            "the {}x{} picture has {} bytes of pixels",
            frame.width,
            frame.height,
            frame.rgba.len()
        )
        .into());
    }
    encoded_size(frame.width, frame.height)
}

fn yuv_error(e: yuvutils_rs::YuvError) -> CodecError {
    CodecError(format!("colour conversion failed: {e}"))
}

/// Planar 4:2:0 (Y, then U, then V), each plane tightly packed.
pub struct I420 {
    pub width: u32,
    pub height: u32,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}

impl I420 {
    pub fn new(width: u32, height: u32) -> Self {
        let (w, h) = (width as usize, height as usize);
        Self {
            width,
            height,
            y: vec![0; w * h],
            u: vec![0; w / 2 * (h / 2)],
            v: vec![0; w / 2 * (h / 2)],
        }
    }

    /// Fills the planes from `frame`, which must have this size (rounded
    /// down to even numbers).
    pub fn fill(&mut self, frame: &RawFrame) -> Result<(), CodecError> {
        let size = check(frame)?;
        if size != (self.width, self.height) {
            return Err(format!(
                "a {}x{} picture does not fit a {}x{} buffer",
                frame.width, frame.height, self.width, self.height
            )
            .into());
        }
        let half = self.width / 2;
        let mut image = YuvPlanarImageMut {
            y_plane: BufferStoreMut::Borrowed(&mut self.y),
            y_stride: self.width,
            u_plane: BufferStoreMut::Borrowed(&mut self.u),
            u_stride: half,
            v_plane: BufferStoreMut::Borrowed(&mut self.v),
            v_stride: half,
            width: self.width,
            height: self.height,
        };
        yuvutils_rs::rgba_to_yuv420(&mut image, frame.rgba, frame.width * 4, RANGE, MATRIX, MODE)
            .map_err(yuv_error)
    }
}

/// The bytes of an NV12 picture of `width` by `height` (both even): the Y
/// plane, then the interleaved U/V plane, both `width` bytes per row.
pub fn nv12_len(width: u32, height: u32) -> usize {
    width as usize * height as usize * 3 / 2
}

/// Writes `frame` as NV12 into `out` ([`nv12_len`] bytes for the encoded
/// size). Returns the encoded size.
pub fn rgba_to_nv12(frame: &RawFrame, out: &mut [u8]) -> Result<(u32, u32), CodecError> {
    let (width, height) = check(frame)?;
    let luma = width as usize * height as usize;
    if out.len() != nv12_len(width, height) {
        return Err(format!(
            "an NV12 buffer of {} bytes does not fit {width}x{height}",
            out.len()
        )
        .into());
    }
    let (y, uv) = out.split_at_mut(luma);
    let mut image = YuvBiPlanarImageMut {
        y_plane: BufferStoreMut::Borrowed(y),
        y_stride: width,
        uv_plane: BufferStoreMut::Borrowed(uv),
        uv_stride: width,
        width,
        height,
    };
    yuvutils_rs::rgba_to_yuv_nv12(&mut image, frame.rgba, frame.width * 4, RANGE, MATRIX, MODE)
        .map_err(yuv_error)?;
    Ok((width, height))
}

/// A decoded planar 4:2:0 picture, as the decoder hands it out.
pub struct I420View<'a> {
    pub width: u32,
    pub height: u32,
    pub y: &'a [u8],
    pub y_stride: u32,
    pub u: &'a [u8],
    pub v: &'a [u8],
    pub uv_stride: u32,
}

/// Converts a decoded picture to tightly packed RGBA.
pub fn i420_to_rgba(picture: &I420View, out: &mut Vec<u8>) -> Result<(), CodecError> {
    out.clear();
    out.resize(picture.width as usize * picture.height as usize * 4, 0);
    let image = YuvPlanarImage {
        y_plane: picture.y,
        y_stride: picture.y_stride,
        u_plane: picture.u,
        u_stride: picture.uv_stride,
        v_plane: picture.v,
        v_stride: picture.uv_stride,
        width: picture.width,
        height: picture.height,
    };
    yuvutils_rs::yuv420_to_rgba(&image, out, picture.width * 4, RANGE, MATRIX).map_err(yuv_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
        rgba.iter()
            .copied()
            .cycle()
            .take(width as usize * height as usize * 4)
            .collect()
    }

    #[test]
    fn odd_sizes_drop_the_last_column_and_row() {
        assert_eq!(encoded_size(1920, 1080).unwrap(), (1920, 1080));
        assert_eq!(encoded_size(641, 361).unwrap(), (640, 360));
        assert!(encoded_size(1, 100).is_err());
    }

    #[test]
    fn colours_survive_the_round_trip_through_i420() {
        for colour in [
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
            [128, 64, 32, 255],
        ] {
            let (width, height) = (33, 17);
            let pixels = solid(width, height, colour);
            let frame = RawFrame {
                width,
                height,
                rgba: &pixels,
                timestamp_us: 0,
            };
            let mut planes = I420::new(32, 16);
            planes.fill(&frame).unwrap();
            let mut back = vec![];
            i420_to_rgba(
                &I420View {
                    width: 32,
                    height: 16,
                    y: &planes.y,
                    y_stride: 32,
                    u: &planes.u,
                    v: &planes.v,
                    uv_stride: 16,
                },
                &mut back,
            )
            .unwrap();
            for pixel in back.chunks(4) {
                for c in 0..3 {
                    let diff = (pixel[c] as i32 - colour[c] as i32).abs();
                    assert!(diff <= 3, "{colour:?} came back as {pixel:?}");
                }
            }
        }
    }

    #[test]
    fn an_odd_picture_converts_like_its_cropped_copy() {
        let (width, height) = (35, 19);
        let pixels: Vec<u8> = (0..width * height * 4)
            .map(|i| (i * 13 % 253) as u8)
            .collect();
        let cropped: Vec<u8> = pixels
            .chunks(width as usize * 4)
            .take(18)
            .flat_map(|row| row[..34 * 4].to_vec())
            .collect();
        let frame = |w, h, rgba| RawFrame {
            width: w,
            height: h,
            rgba,
            timestamp_us: 0,
        };
        let mut odd = I420::new(34, 18);
        odd.fill(&frame(width, height, &pixels)).unwrap();
        let mut even = I420::new(34, 18);
        even.fill(&frame(34, 18, &cropped)).unwrap();
        assert_eq!(odd.y, even.y);
        assert_eq!(odd.u, even.u);
        assert_eq!(odd.v, even.v);
        let mut odd_nv12 = vec![0; nv12_len(34, 18)];
        rgba_to_nv12(&frame(width, height, &pixels), &mut odd_nv12).unwrap();
        let mut even_nv12 = vec![0; nv12_len(34, 18)];
        rgba_to_nv12(&frame(34, 18, &cropped), &mut even_nv12).unwrap();
        assert_eq!(odd_nv12, even_nv12);
    }

    #[test]
    fn nv12_matches_i420() {
        let (width, height) = (16, 8);
        let pixels: Vec<u8> = (0..width * height * 4)
            .map(|i| (i * 7 % 251) as u8)
            .collect();
        let frame = RawFrame {
            width,
            height,
            rgba: &pixels,
            timestamp_us: 0,
        };
        let mut nv12 = vec![0; nv12_len(width, height)];
        rgba_to_nv12(&frame, &mut nv12).unwrap();
        let mut planes = I420::new(width, height);
        planes.fill(&frame).unwrap();
        let luma = (width * height) as usize;
        assert_eq!(&nv12[..luma], &planes.y[..]);
        for (i, pair) in nv12[luma..].chunks(2).enumerate() {
            assert!((pair[0] as i32 - planes.u[i] as i32).abs() <= 1);
            assert!((pair[1] as i32 - planes.v[i] as i32).abs() <= 1);
        }
    }
}
