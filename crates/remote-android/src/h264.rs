//! The little the phone needs to know about an H.264 stream before its
//! decoder starts: the parameter sets of a keyframe and the picture's size.
use remote_core::codec::nal_units;

/// The sequence and picture parameter sets of an access unit, each with its
/// start code, as the decoder's configuration takes them.
pub fn parameter_sets(annex_b: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut sps = None;
    let mut pps = None;
    for unit in nal_units(annex_b) {
        let Some(header) = unit.first() else { continue };
        let with_start = |unit: &[u8]| [&[0, 0, 0, 1][..], unit].concat();
        match header & 0x1f {
            7 if sps.is_none() => sps = Some(with_start(unit)),
            8 if pps.is_none() => pps = Some(with_start(unit)),
            _ => {}
        }
    }
    Some((sps?, pps?))
}

/// Reads bits of a parameter set, its emulation prevention bytes removed.
struct Bits {
    bytes: Vec<u8>,
    position: usize,
}

impl Bits {
    fn new(unit: &[u8]) -> Self {
        let mut bytes = Vec::with_capacity(unit.len());
        let mut zeros = 0;
        for &byte in unit {
            if zeros >= 2 && byte == 3 {
                zeros = 0;
                continue;
            }
            zeros = if byte == 0 { zeros + 1 } else { 0 };
            bytes.push(byte);
        }
        Self { bytes, position: 0 }
    }

    fn bit(&mut self) -> Option<u32> {
        let byte = self.bytes.get(self.position / 8)?;
        let bit = (byte >> (7 - self.position % 8)) & 1;
        self.position += 1;
        Some(bit as u32)
    }

    fn bits(&mut self, count: u32) -> Option<u32> {
        (0..count).try_fold(0, |value, _| Some((value << 1) | self.bit()?))
    }

    /// An unsigned Exp-Golomb number.
    fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some((1u64 << zeros) as u32 - 1 + self.bits(zeros)?)
    }

    fn se(&mut self) -> Option<i32> {
        let value = self.ue()?;
        Some(if value % 2 == 1 {
            value.div_ceil(2) as i32
        } else {
            -((value / 2) as i32)
        })
    }
}

/// The picture's width and height from a sequence parameter set (with or
/// without its start code), after cropping.
pub fn picture_size(sps: &[u8]) -> Option<(u32, u32)> {
    let unit = nal_units(sps).next().unwrap_or(sps);
    if unit.first()? & 0x1f != 7 {
        return None;
    }
    let mut bits = Bits::new(&unit[1..]);
    let profile = bits.bits(8)?;
    bits.bits(16)?; // constraint flags and level
    bits.ue()?; // seq_parameter_set_id
    let mut chroma_format = 1;
    if matches!(
        profile,
        100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135
    ) {
        chroma_format = bits.ue()?;
        if chroma_format == 3 {
            bits.bit()?; // separate_colour_plane_flag
        }
        bits.ue()?; // bit_depth_luma
        bits.ue()?; // bit_depth_chroma
        bits.bit()?; // qpprime_y_zero_transform_bypass
        if bits.bit()? == 1 {
            let lists = if chroma_format == 3 { 12 } else { 8 };
            for list in 0..lists {
                if bits.bit()? == 1 {
                    let size = if list < 6 { 16 } else { 64 };
                    let (mut last, mut next) = (8i32, 8i32);
                    for _ in 0..size {
                        if next != 0 {
                            next = (last + bits.se()? + 256) % 256;
                        }
                        if next != 0 {
                            last = next;
                        }
                    }
                }
            }
        }
    }
    bits.ue()?; // log2_max_frame_num
    match bits.ue()? {
        0 => {
            bits.ue()?;
        }
        1 => {
            bits.bit()?;
            bits.se()?;
            bits.se()?;
            for _ in 0..bits.ue()? {
                bits.se()?;
            }
        }
        _ => {}
    }
    bits.ue()?; // max_num_ref_frames
    bits.bit()?; // gaps_in_frame_num_allowed
    let width_mbs = bits.ue()? + 1;
    let height_map_units = bits.ue()? + 1;
    let frame_mbs_only = bits.bit()?;
    if frame_mbs_only == 0 {
        bits.bit()?; // mb_adaptive_frame_field
    }
    bits.bit()?; // direct_8x8_inference
    let mut width = width_mbs * 16;
    let mut height = height_map_units * 16 * (2 - frame_mbs_only);
    if bits.bit()? == 1 {
        let (left, right, top, bottom) = (bits.ue()?, bits.ue()?, bits.ue()?, bits.ue()?);
        let (unit_x, unit_y) = match chroma_format {
            0 => (1, 2 - frame_mbs_only),
            1 => (2, 2 * (2 - frame_mbs_only)),
            2 => (2, 2 - frame_mbs_only),
            _ => (1, 2 - frame_mbs_only),
        };
        width = width.checked_sub((left + right) * unit_x)?;
        height = height.checked_sub((top + bottom) * unit_y)?;
    }
    (width > 0 && height > 0).then_some((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A baseline sequence parameter set of 1280 × 720 (80 × 45 macroblocks,
    /// no cropping) and one of 1920 × 1080 (cropped from 1088).
    const SPS_720: [u8; 9] = [0x67, 0x42, 0xc0, 0x1f, 0xda, 0x01, 0x40, 0x16, 0xe4];
    const SPS_1080: [u8; 10] = [0x67, 0x42, 0xc0, 0x1f, 0xda, 0x01, 0xe0, 0x08, 0x9f, 0x95];

    #[test]
    fn the_size_comes_from_the_sequence_parameter_set() {
        assert_eq!(picture_size(&SPS_720), Some((1280, 720)));
        assert_eq!(
            picture_size(&[&[0, 0, 0, 1][..], &SPS_1080[..]].concat()),
            Some((1920, 1080))
        );
        assert_eq!(picture_size(&[0x68, 0xce, 0x3c, 0x80]), None);
        assert_eq!(picture_size(&[]), None);
    }

    #[test]
    fn the_parameter_sets_of_a_keyframe_are_found() {
        let unit = [
            &[0, 0, 0, 1][..],
            &SPS_720,
            &[0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80],
            &[0, 0, 1, 0x65, 0x88, 0x84],
        ]
        .concat();
        let (sps, pps) = parameter_sets(&unit).unwrap();
        assert_eq!(&sps[4..], &SPS_720);
        assert_eq!(pps, [0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80]);
        assert!(parameter_sets(&[0, 0, 1, 0x41, 0x9a]).is_none());
    }
}
