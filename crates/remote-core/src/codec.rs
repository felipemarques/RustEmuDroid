//! What the session needs from a video encoder and decoder. The
//! implementations live in `remote-codec`; the core only moves their output.
use std::{fmt, time::Duration};

/// A picture as the engine delivers it: RGBA, 4 bytes per pixel, rows from
/// the top, `width * 4` bytes per row.
#[derive(Clone, Copy)]
pub struct RawFrame<'a> {
    pub width: u32,
    pub height: u32,
    pub rgba: &'a [u8],
    /// When the engine produced the picture, in its own microseconds.
    pub timestamp_us: u64,
}

impl RawFrame<'_> {
    /// Whether the pixels fill the picture exactly.
    pub fn is_complete(&self) -> bool {
        self.width > 0
            && self.height > 0
            && (self.width as usize)
                .checked_mul(self.height as usize)
                .and_then(|p| p.checked_mul(4))
                == Some(self.rgba.len())
    }
}

/// One compressed picture: H.264 in Annex B form (start codes before each
/// NAL unit), with the parameter sets in front of every keyframe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedFrame {
    pub data: Vec<u8>,
    pub keyframe: bool,
    /// The [`RawFrame::timestamp_us`] of the picture it carries.
    pub timestamp_us: u64,
}

/// How an encoder starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncoderConfig {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// Constant bitrate target, bits per second.
    pub bitrate_bps: u32,
    /// A keyframe at least this often, besides the ones asked for.
    pub keyframe_interval: Duration,
}

/// Which encoder to use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EncoderChoice {
    /// The graphics card's encoder when there is one, else software.
    #[default]
    Auto,
    Hardware,
    Software,
}

#[derive(Debug)]
pub struct CodecError(pub String);

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CodecError {}

impl From<String> for CodecError {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for CodecError {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

/// H.264 Constrained Baseline (no B-frames), constant bitrate, one picture in
/// and as soon as possible one picture out. A new picture size needs a new
/// encoder.
pub trait Encoder: Send {
    /// Compresses `frame`; with `keyframe` the result is an IDR picture.
    /// Returns what the encoder finished, which may be nothing yet (a
    /// hardware encoder may hold a picture or two) or more than one picture.
    fn encode(&mut self, frame: &RawFrame, keyframe: bool)
    -> Result<Vec<EncodedFrame>, CodecError>;
    /// Changes the bitrate target from the next picture on.
    fn set_bitrate(&mut self, bitrate_bps: u32) -> Result<(), CodecError>;
    /// A short description for the session details ("hardware", "software").
    fn describe(&self) -> String;
    fn is_hardware(&self) -> bool;
}

/// A decoded picture, RGBA like [`RawFrame`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub trait Decoder: Send {
    /// Decodes one access unit in Annex B form. `None` when it gave no
    /// picture (parameter sets only, or a picture that references one that
    /// was lost).
    fn decode(&mut self, annex_b: &[u8]) -> Result<Option<DecodedFrame>, CodecError>;
}

/// Whether an Annex B access unit holds an IDR slice.
pub fn is_keyframe(annex_b: &[u8]) -> bool {
    nal_units(annex_b).any(|nal| nal.first().is_some_and(|b| b & 0x1f == 5))
}

/// The NAL units of an Annex B stream, without their start codes.
pub fn nal_units(annex_b: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut starts = vec![];
    let mut i = 0;
    while i + 3 <= annex_b.len() {
        if annex_b[i] == 0 && annex_b[i + 1] == 0 && annex_b[i + 2] == 1 {
            starts.push((i, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut units = Vec::with_capacity(starts.len());
    for (n, &(_, begin)) in starts.iter().enumerate() {
        let mut end = starts.get(n + 1).map_or(annex_b.len(), |&(next, _)| next);
        // A four-byte start code leaves its leading zero at the end of the unit before.
        while end > begin && annex_b[end - 1] == 0 && n + 1 < starts.len() {
            end -= 1;
        }
        units.push(&annex_b[begin..end]);
    }
    units.into_iter()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_units_after_both_start_code_lengths() {
        let stream = [
            0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 0, 1, 0x65, 9,
        ];
        let units: Vec<_> = nal_units(&stream).collect();
        assert_eq!(units, vec![&[0x67, 1, 2][..], &[0x68, 3], &[0x65, 9]]);
        assert!(is_keyframe(&stream));
        assert!(!is_keyframe(&[0, 0, 1, 0x41, 7]));
        assert_eq!(nal_units(&[1, 2, 3]).count(), 0);
    }

    #[test]
    fn a_frame_is_complete_only_with_every_pixel() {
        let pixels = [0u8; 16];
        let frame = |width, height, rgba| RawFrame {
            width,
            height,
            rgba,
            timestamp_us: 0,
        };
        assert!(frame(2, 2, &pixels).is_complete());
        assert!(!frame(2, 3, &pixels).is_complete());
        assert!(!frame(0, 0, &[]).is_complete());
        assert!(!frame(u32::MAX, u32::MAX, &pixels).is_complete());
    }
}
