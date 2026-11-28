//! Each video frame carries its [`FrameStamp`] inside the H.264 stream, as
//! an SEI message of the "user data unregistered" kind placed before the
//! first slice. Decoders skip such messages; the client reads it back and
//! knows, for the exact frame it shows, when the engine made it and when the
//! host sent it, without matching RTP timestamps or counting frames.
use crate::{codec::nal_units, proto::FrameStamp};
use prost::Message as _;

/// Marks the SEI message as ours.
const UUID: [u8; 16] = [
    0x72, 0x65, 0x6d, 0x75, 0x64, 0x72, 0x6f, 0x69, 0x64, 0x2d, 0x73, 0x74, 0x61, 0x6d, 0x70, 0x31,
];
const SEI: u8 = 6;
const USER_DATA_UNREGISTERED: u8 = 5;

/// Inserts `stamp` into the access unit `annex_b`, before its first slice.
pub fn insert(annex_b: &[u8], stamp: &FrameStamp) -> Vec<u8> {
    let mut payload = UUID.to_vec();
    payload.extend(stamp.encode_to_vec());
    let mut rbsp = vec![USER_DATA_UNREGISTERED];
    let mut size = payload.len();
    while size >= 255 {
        rbsp.push(0xff);
        size -= 255;
    }
    rbsp.push(size as u8);
    rbsp.extend(payload);
    rbsp.push(0x80);
    let mut nal = vec![0, 0, 0, 1, SEI];
    escape(&rbsp, &mut nal);
    let at = first_slice(annex_b).unwrap_or(annex_b.len());
    let mut out = Vec::with_capacity(annex_b.len() + nal.len());
    out.extend_from_slice(&annex_b[..at]);
    out.extend(nal);
    out.extend_from_slice(&annex_b[at..]);
    out
}

/// The stamp the access unit carries, if any.
pub fn find(annex_b: &[u8]) -> Option<FrameStamp> {
    nal_units(annex_b)
        .filter(|nal| nal.first().is_some_and(|b| b & 0x1f == SEI))
        .find_map(|nal| read_sei(&unescape(&nal[1..])))
}

fn read_sei(rbsp: &[u8]) -> Option<FrameStamp> {
    let mut at = 0;
    loop {
        let kind = sei_number(rbsp, &mut at)?;
        let size = sei_number(rbsp, &mut at)?;
        let body = rbsp.get(at..at + size)?;
        if kind == USER_DATA_UNREGISTERED as usize && body.starts_with(&UUID) {
            return FrameStamp::decode(&body[UUID.len()..]).ok();
        }
        at += size;
        // Only the trailing bits are left.
        if rbsp.len() <= at + 1 {
            return None;
        }
    }
}

/// A payload type or size: bytes of 255 add up until one that is not.
fn sei_number(rbsp: &[u8], at: &mut usize) -> Option<usize> {
    let mut value = 0usize;
    loop {
        let byte = *rbsp.get(*at)?;
        *at += 1;
        value += byte as usize;
        if byte != 0xff {
            return Some(value);
        }
    }
}

/// The byte offset of the start code of the first slice NAL unit.
fn first_slice(annex_b: &[u8]) -> Option<usize> {
    let mut i = 0;
    while i + 3 < annex_b.len() {
        if annex_b[i] == 0 && annex_b[i + 1] == 0 && annex_b[i + 2] == 1 {
            let kind = annex_b[i + 3] & 0x1f;
            if (1..=5).contains(&kind) {
                // Include the leading zero of a four-byte start code.
                return Some(if i > 0 && annex_b[i - 1] == 0 {
                    i - 1
                } else {
                    i
                });
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    None
}

/// Adds the emulation prevention bytes: no `00 00` is followed by a byte
/// up to `03` in the NAL unit.
fn escape(rbsp: &[u8], out: &mut Vec<u8>) {
    let mut zeros = 0;
    for &byte in rbsp {
        if zeros >= 2 && byte <= 3 {
            out.push(3);
            zeros = 0;
        }
        out.push(byte);
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
}

fn unescape(nal: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(nal.len());
    let mut zeros = 0;
    for &byte in nal {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        out.push(byte);
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::is_keyframe;

    fn stamp() -> FrameStamp {
        FrameStamp {
            rtp_ts: 0,
            // Zeros in the encoded bytes need escaping.
            timestamp_us: 1 << 40,
            seq: 256,
            received_us: 1_800_000_000_000_000,
            sent_us: 1_800_000_000_004_000,
            keyframe: true,
        }
    }

    #[test]
    fn the_stamp_goes_before_the_first_slice_and_reads_back() {
        let unit = [
            0, 0, 0, 1, 0x67, 0x42, 0, 0x1f, 0, 0, 0, 1, 0x68, 0xce, 0, 0, 1, 0x65, 0x88, 0x84,
        ];
        let stamped = insert(&unit, &stamp());
        assert_eq!(find(&stamped), Some(stamp()));
        assert!(is_keyframe(&stamped));
        let kinds: Vec<u8> = nal_units(&stamped).map(|n| n[0] & 0x1f).collect();
        assert_eq!(kinds, vec![7, 8, 6, 5]);
        // Nothing of the original is lost.
        let without: Vec<&[u8]> = nal_units(&stamped).filter(|n| n[0] & 0x1f != 6).collect();
        assert_eq!(without, nal_units(&unit).collect::<Vec<_>>());
        // No start code hides inside the message.
        let sei = nal_units(&stamped).find(|n| n[0] & 0x1f == 6).unwrap();
        assert!(!sei.windows(3).any(|w| w[0] == 0 && w[1] == 0 && w[2] <= 3));
    }

    #[test]
    fn units_without_a_stamp_have_none() {
        assert_eq!(find(&[0, 0, 1, 0x41, 1, 2]), None);
        // An SEI message of another kind.
        assert_eq!(find(&[0, 0, 1, 6, 1, 1, 0, 0x80, 0, 0, 1, 0x41, 1]), None);
        assert_eq!(find(&[0, 0, 1, 6]), None);
    }

    #[test]
    fn a_unit_without_slices_gets_the_stamp_at_its_end() {
        let stamped = insert(&[0, 0, 0, 1, 0x67, 1], &stamp());
        assert_eq!(find(&stamped), Some(stamp()));
        assert_eq!(find(&insert(&[], &stamp())), Some(stamp()));
    }

    #[test]
    fn escaping_round_trips() {
        let data = [0, 0, 0, 0, 1, 0, 0, 2, 0, 0, 3, 0, 0, 4, 0, 0];
        let mut escaped = vec![];
        escape(&data, &mut escaped);
        assert_eq!(unescape(&escaped), data);
    }
}
