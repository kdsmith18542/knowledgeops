use crate::pack::{leaf_proof, verify_leaf_proof, verify_pack, Pack};
use crate::retrieval::{verify_claimed_retrieval, ClaimedHit};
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

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct RetrievalAuditReport {
    pub pack_valid: bool,
    pub claimed_matches_exact_top_k: bool,
    pub returned_proofs_ok: bool,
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

/// Query-time audit: verify every returned id and score against exact top-k,
/// verify inclusion proofs for the returned entries, and add leaf samples.
/// This is the first concrete form of returned-passage + boundary auditing.
pub fn audit_retrieval(
    pack: &Pack,
    query: &[i32],
    k: usize,
    claimed: &[ClaimedHit],
    samples: usize,
    seed: u64,
) -> Result<RetrievalAuditReport, String> {
    let mut errors = Vec::new();
    let pack_valid = verify_pack(pack).is_ok();
    if !pack_valid {
        errors.extend(verify_pack(pack).err().unwrap_or_default());
    }
    let claimed_matches_exact_top_k = match verify_claimed_retrieval(pack, query, k, claimed) {
        Ok(()) => true,
        Err(e) => {
            errors.extend(e);
            false
        }
    };
    let mut returned_proofs_ok = true;
    for hit in claimed {
        match leaf_proof(pack, &hit.id).and_then(|proof| verify_leaf_proof(pack, &hit.id, &proof)) {
            Ok(()) => {}
            Err(e) => {
                returned_proofs_ok = false;
                errors.push(format!("returned {}: {e}", hit.id));
            }
        }
    }
    let sample_report = audit_leaf_sample(pack, samples, seed)?;
    if !sample_report.all_proofs_ok {
        errors.extend(sample_report.errors.clone());
    }
    let all_ok = pack_valid
        && claimed_matches_exact_top_k
        && returned_proofs_ok
        && sample_report.all_proofs_ok
        && errors.is_empty();
    Ok(RetrievalAuditReport {
        pack_valid,
        claimed_matches_exact_top_k,
        returned_proofs_ok,
        sample_size: sample_report.sample_size,
        sampled_ids: sample_report.sampled_ids,
        all_proofs_ok: all_ok,
        errors,
    })
}
