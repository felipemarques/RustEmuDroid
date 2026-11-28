//! Keeps the sequence and picture parameter sets (SPS/PPS) an encoder wrote
//! last, so every keyframe can carry them in band even when the encoder put
//! them only in front of the first one, or only in its output format.
use remote_core::codec::nal_units;

const SPS: u8 = 7;
const PPS: u8 = 8;
const START_CODE: [u8; 4] = [0, 0, 0, 1];

fn kind(nal: &[u8]) -> u8 {
    nal.first().map_or(0, |b| b & 0x1f)
}

#[derive(Default)]
pub struct ParameterSets {
    sps: Vec<u8>,
    pps: Vec<u8>,
}

impl ParameterSets {
    /// Remembers the parameter sets found in `annex_b`.
    pub fn learn(&mut self, annex_b: &[u8]) {
        for nal in nal_units(annex_b) {
            match kind(nal) {
                SPS => nal.clone_into(&mut self.sps),
                PPS => nal.clone_into(&mut self.pps),
                _ => {}
            }
        }
    }

    /// Learns from `access_unit` and, when it is a keyframe without its own
    /// parameter sets, puts the remembered ones in front of it.
    pub fn complete(&mut self, access_unit: Vec<u8>, keyframe: bool) -> Vec<u8> {
        let (mut has_sps, mut has_pps) = (false, false);
        for nal in nal_units(&access_unit) {
            has_sps |= kind(nal) == SPS;
            has_pps |= kind(nal) == PPS;
        }
        if has_sps || has_pps {
            self.learn(&access_unit);
        }
        if !keyframe || (has_sps && has_pps) || self.sps.is_empty() || self.pps.is_empty() {
            return access_unit;
        }
        let mut out = Vec::with_capacity(access_unit.len() + self.sps.len() + self.pps.len() + 8);
        if !has_sps {
            out.extend_from_slice(&START_CODE);
            out.extend_from_slice(&self.sps);
        }
        if !has_pps {
            out.extend_from_slice(&START_CODE);
            out.extend_from_slice(&self.pps);
        }
        out.extend_from_slice(&access_unit);
        out
    }
}

/// Whether `annex_b` holds both parameter sets ahead of its first slice.
pub fn parameter_sets_lead(annex_b: &[u8]) -> bool {
    let (mut sps, mut pps) = (false, false);
    for nal in nal_units(annex_b) {
        match kind(nal) {
            SPS => sps = true,
            PPS => pps = true,
            1 | 5 => return sps && pps,
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keyframe_without_parameter_sets_gets_the_last_ones() {
        let mut sets = ParameterSets::default();
        let first = vec![
            0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 2, 0, 0, 0, 1, 0x65, 3,
        ];
        assert_eq!(sets.complete(first.clone(), true), first);
        assert!(parameter_sets_lead(&first));
        let bare = vec![0, 0, 0, 1, 0x65, 4];
        let fixed = sets.complete(bare, true);
        assert_eq!(
            fixed,
            vec![
                0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 2, 0, 0, 0, 1, 0x65, 4
            ]
        );
        assert!(parameter_sets_lead(&fixed));
        let delta = vec![0, 0, 0, 1, 0x41, 5];
        assert_eq!(sets.complete(delta.clone(), false), delta);
        assert!(!parameter_sets_lead(&delta));
    }
}
