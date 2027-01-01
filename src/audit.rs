use crate::pack::{leaf_proof, verify_leaf_proof, verify_pack, Pack, TrustedRoot};
use crate::retrieval::{compare_with_exact_top_k, ClaimedHit, RANKING};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct AuditReport {
    /// The trusted root that the checker supplied.
    pub trusted_root: String,
    /// The pack is consistent and matches `trusted_root`.
    pub pack_valid: bool,
    pub entry_count: usize,
    /// Always false: this audit checks hashes and proofs, not embeddings. See
    /// [`crate::recompute`].
    pub vectors_recomputed: bool,
    pub sample_size: usize,
    pub sampled_ids: Vec<String>,
    pub all_proofs_ok: bool,
    pub errors: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct RetrievalAuditReport {
    /// The trusted root that the checker supplied.
    pub trusted_root: String,
    /// The pack is consistent and matches `trusted_root`.
    pub pack_valid: bool,
    /// The ranking rule that the claim was checked against, [`RANKING`].
    pub ranking: String,
    pub claimed_matches_exact_top_k: bool,
    pub returned_proofs_ok: bool,
    /// Always false: this audit checks hashes and proofs, not embeddings. See
    /// [`crate::recompute`].
    pub vectors_recomputed: bool,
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

fn prove_and_verify(pack: &Pack, trusted: &TrustedRoot, id: &str) -> Result<(), String> {
    let proof = leaf_proof(pack, id)?;
    let entry = pack
        .entries
        .get(proof.index)
        .ok_or_else(|| format!("entry not found: {id}"))?;
    verify_leaf_proof(&pack.header(), trusted, entry, &proof)
}

/// Amber-style random-leaf hash audit. Verifies the pack against the trusted root,
/// then checks the content, vector and inclusion proof of each sampled entry.
pub fn audit_leaf_sample(
    pack: &Pack,
    trusted: &TrustedRoot,
    samples: usize,
    seed: u64,
) -> Result<AuditReport, String> {
    let mut errors = Vec::new();
    let pack_valid = match verify_pack(pack, trusted) {
        Ok(()) => true,
        Err(e) => {
            errors.extend(e);
            false
        }
    };
    if pack.entries.is_empty() || samples == 0 {
        return Ok(AuditReport {
            trusted_root: trusted.to_hex(),
            pack_valid,
            entry_count: pack.entries.len(),
            vectors_recomputed: false,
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
        match prove_and_verify(pack, trusted, &id) {
            Ok(()) => {}
            Err(e) => {
                all_ok = false;
                errors.push(format!("{id}: {e}"));
            }
        }
    }
    Ok(AuditReport {
        trusted_root: trusted.to_hex(),
        pack_valid,
        entry_count: pack.entries.len(),
        vectors_recomputed: false,
        sample_size: ids.len(),
        sampled_ids: ids,
        all_proofs_ok: all_ok && errors.is_empty(),
        errors,
    })
}

/// Query-time audit: verify the pack against the trusted root, every returned id
/// and score against exact top-k, and inclusion proofs for the returned entries,
/// then add leaf samples.
pub fn audit_retrieval(
    pack: &Pack,
    trusted: &TrustedRoot,
    query: &[i32],
    k: usize,
    claimed: &[ClaimedHit],
    samples: usize,
    seed: u64,
) -> Result<RetrievalAuditReport, String> {
    let mut errors = Vec::new();
    let pack_valid = match verify_pack(pack, trusted) {
        Ok(()) => true,
        Err(e) => {
            errors.extend(e);
            false
        }
    };
    let claimed_matches_exact_top_k = match compare_with_exact_top_k(pack, query, k, claimed) {
        Ok(()) => true,
        Err(e) => {
            errors.extend(e);
            false
        }
    };
    let mut returned_proofs_ok = true;
    for hit in claimed {
        match prove_and_verify(pack, trusted, &hit.id) {
            Ok(()) => {}
            Err(e) => {
                returned_proofs_ok = false;
                errors.push(format!("returned {}: {e}", hit.id));
            }
        }
    }
    let sample_report = audit_leaf_sample(pack, trusted, samples, seed)?;
    if !sample_report.all_proofs_ok {
        errors.extend(sample_report.errors.clone());
    }
    let all_ok = pack_valid
        && claimed_matches_exact_top_k
        && returned_proofs_ok
        && sample_report.all_proofs_ok
        && errors.is_empty();
    Ok(RetrievalAuditReport {
        trusted_root: trusted.to_hex(),
        pack_valid,
        ranking: RANKING.into(),
        claimed_matches_exact_top_k,
        returned_proofs_ok,
        vectors_recomputed: false,
        sample_size: sample_report.sample_size,
        sampled_ids: sample_report.sampled_ids,
        all_proofs_ok: all_ok,
        errors,
    })
}
