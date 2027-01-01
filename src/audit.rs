use crate::pack::{leaf_proof, verify_leaf_proof, verify_pack, Pack};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct AuditReport {
    pub pack_valid: bool,
    pub entry_count: usize,
    pub sample_size: usize,
    pub sampled_ids: Vec<String>,
    pub all_proofs_ok: bool,
    pub errors: Vec<String>,
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

fn sample_indices(n: usize, k: usize, seed: u64) -> Vec<usize> {
    let k = k.min(n);
    let mut chosen = HashSet::with_capacity(k);
    let mut out = Vec::with_capacity(k);
    let mut state = seed;
    while out.len() < k {
        let idx = (splitmix64(&mut state) % n as u64) as usize;
        if chosen.insert(idx) {
            out.push(idx);
        }
    }
    out
}

/// Amber-style random-leaf audit, plus Merkle inclusion proofs to the three
/// committed roots. A single-leaf reference implementation: the verifier checks
/// leaf content, vectors and proofs without recomputing the whole pack.
pub fn audit_leaf_sample(pack: &Pack, samples: usize, seed: u64) -> Result<AuditReport, String> {
    let mut errors = Vec::new();
    let pack_valid = verify_pack(pack).is_ok();
    if !pack_valid {
        errors.extend(verify_pack(pack).err().unwrap_or_default());
    }
    if pack.entries.is_empty() || samples == 0 {
        return Ok(AuditReport {
            pack_valid,
            entry_count: pack.entries.len(),
            sample_size: 0,
            sampled_ids: vec![],
            all_proofs_ok: errors.is_empty(),
            errors,
        });
    }
    let indices = sample_indices(pack.entries.len(), samples, seed);
    let mut ids = Vec::with_capacity(indices.len());
    let mut all_ok = true;
    for idx in indices {
        let id = pack.entries[idx].id.clone();
        ids.push(id.clone());
        match leaf_proof(pack, &id).and_then(|proof| verify_leaf_proof(pack, &id, &proof)) {
            Ok(()) => {}
            Err(e) => {
                all_ok = false;
                errors.push(format!("{id}: {e}"));
            }
        }
    }
    Ok(AuditReport {
        pack_valid,
        entry_count: pack.entries.len(),
        sample_size: ids.len(),
        sampled_ids: ids,
        all_proofs_ok: all_ok && errors.is_empty(),
        errors,
    })
}
