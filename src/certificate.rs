//! Compact exact top-k certificates.
//!
//! A certificate contains a pack header, the claimed ranking, the opened
//! entries needed to check it, and a frontier of pruning-index nodes whose
//! authenticated cosine bounds prove that every other entry ranks after the
//! k-th hit. It can be checked with only the certificate, the trusted pack root
//! and the query.

use crate::index::{
    build_index_tree, node_upper_bound_cmp, parent_matches_children, BuiltNode, IndexNode,
    KIND_INTERNAL, KIND_LEAF,
};
use crate::merkle::{hex, parse_hex};
use crate::pack::{
    check_certificate_header, check_entry, hash_entry, vector_sha256, Entry, Pack, PackHeader,
    TrustedRoot,
};
use crate::retrieval::{norm_squared, Claim, ClaimedHit, CosineScore, CLAIM_FORMAT, RANKING};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};

pub const CERTIFICATE_FORMAT: &str = "knowledgeops-top-k-certificate/1";

/// One node in the certificate proof tree. A pruned node carries only its
/// committed record; an opened node carries its children or, at a leaf, the
/// entry itself.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ProofNode {
    pub node: IndexNode,
    pub opened: bool,
    pub left: Option<Box<ProofNode>>,
    pub right: Option<Box<ProofNode>>,
    pub entry: Option<Entry>,
}

/// A compact proof that `claim` is the exact exact-cosine top-k for the header's
/// pack and the query.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TopKCertificate {
    pub format: String,
    pub header: PackHeader,
    pub claim: Claim,
    pub proof: ProofNode,
}

impl TopKCertificate {
    /// Build a certificate for `pack`, `query` and `k`. Does not authenticate
    /// `pack`; use [`crate::pack::verify_pack`] first for a pack from someone
    /// else.
    pub fn prove(pack: &Pack, query: &[i32], k: usize) -> Result<Self, String> {
        if k == 0 {
            return Err("k must be at least 1".into());
        }
        crate::pack::check_consistency(pack).map_err(|errors| errors.join("\n"))?;
        let claim = Claim::exact(pack, query, k)?;
        let kth = claim
            .hits
            .last()
            .ok_or_else(|| "pack has no entries".to_string())?
            .score;
        let tree = build_index_tree(&pack.entries, &pack.model)
            .ok_or_else(|| "pack has no entries".to_string())?;
        let hit_ids: HashSet<String> = claim.hits.iter().map(|hit| hit.id.clone()).collect();
        let proof = prove_node(&tree, &pack.entries, query, &kth, &hit_ids)?;
        Ok(Self {
            format: CERTIFICATE_FORMAT.into(),
            header: pack.header(),
            claim,
            proof,
        })
    }

    /// Read a certificate, refusing other formats.
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|e| format!("parse certificate: {e}"))?;
        let format = value.get("format").and_then(|value| value.as_str());
        if format != Some(CERTIFICATE_FORMAT) {
            return Err(format!(
                "unsupported certificate format: {} (expected {CERTIFICATE_FORMAT})",
                format.unwrap_or("none")
            ));
        }
        serde_json::from_slice(bytes).map_err(|e| format!("parse certificate: {e}"))
    }
}

fn prove_node(
    tree: &BuiltNode,
    entries: &[Entry],
    query: &[i32],
    threshold: &CosineScore,
    hit_ids: &HashSet<String>,
) -> Result<ProofNode, String> {
    let node = tree.node().clone();
    if !tree.contains_hit(entries, hit_ids)
        && node_upper_bound_cmp(&node, threshold, query)? == Ordering::Less
    {
        return Ok(ProofNode {
            node,
            opened: false,
            left: None,
            right: None,
            entry: None,
        });
    }
    match tree {
        BuiltNode::Leaf { entry_index, .. } => Ok(ProofNode {
            node,
            opened: true,
            left: None,
            right: None,
            entry: Some(entries[*entry_index].clone()),
        }),
        BuiltNode::Internal { left, right, .. } => Ok(ProofNode {
            node,
            opened: true,
            left: Some(Box::new(prove_node(
                left, entries, query, threshold, hit_ids,
            )?)),
            right: Some(Box::new(prove_node(
                right, entries, query, threshold, hit_ids,
            )?)),
            entry: None,
        }),
    }
}

struct Walked {
    opened: Vec<(Entry, CosineScore)>,
    pruned: Vec<IndexNode>,
}

fn walk_proof(
    proof: &ProofNode,
    expected_hash: &str,
    header: &PackHeader,
    query: &[i32],
    walked: &mut Walked,
) -> Result<usize, String> {
    let node = &proof.node;
    node.validate(expected_hash, header.model.dimension)?;
    if !proof.opened {
        if proof.left.is_some() || proof.right.is_some() || proof.entry.is_some() {
            return Err("pruned index node has children or an entry".into());
        }
        walked.pruned.push(node.clone());
        return Ok(node.count);
    }
    match node.kind.as_str() {
        KIND_LEAF => {
            if proof.left.is_some() || proof.right.is_some() {
                return Err("opened index leaf has children".into());
            }
            let entry = proof
                .entry
                .as_ref()
                .ok_or_else(|| "opened index leaf has no entry".to_string())?;
            let hashes = hash_entry(entry, &header.model);
            if let Some(error) = check_entry(entry, &header.model, &hashes)
                .into_iter()
                .next()
            {
                return Err(format!("opened entry: {error}"));
            }
            let entry_leaf = node
                .entry_leaf
                .as_deref()
                .ok_or_else(|| "opened leaf has no committed entry_leaf".to_string())?;
            if hex(&hashes.leaf) != entry_leaf {
                return Err(format!(
                    "opened entry {} does not match its index leaf",
                    entry.id
                ));
            }
            if node.min_id != entry.id
                || node.min != entry.vector
                || node.max != entry.vector
                || node.min_norm_squared != norm_squared(&entry.vector)
                || node.max_norm_squared != norm_squared(&entry.vector)
            {
                return Err(format!(
                    "opened entry {} does not match its index bounds",
                    entry.id
                ));
            }
            let score = CosineScore::new(&entry.vector, query)
                .map_err(|error| format!("entry {}: {error}", entry.id))?;
            walked.opened.push((entry.clone(), score));
            Ok(1)
        }
        KIND_INTERNAL => {
            if proof.entry.is_some() {
                return Err("opened index branch has an entry".into());
            }
            let left_proof = proof
                .left
                .as_deref()
                .ok_or_else(|| "opened index branch has no left child".to_string())?;
            let right_proof = proof
                .right
                .as_deref()
                .ok_or_else(|| "opened index branch has no right child".to_string())?;
            let left_hash = node
                .left
                .as_deref()
                .ok_or_else(|| "opened index branch has no left link".to_string())?;
            let right_hash = node
                .right
                .as_deref()
                .ok_or_else(|| "opened index branch has no right link".to_string())?;
            let left_count = walk_proof(left_proof, left_hash, header, query, walked)?;
            let right_count = walk_proof(right_proof, right_hash, header, query, walked)?;
            let total = left_count
                .checked_add(right_count)
                .ok_or_else(|| "index count overflow".to_string())?;
            if total != node.count {
                return Err(format!(
                    "index node count {} does not match children sum {total}",
                    node.count
                ));
            }
            parent_matches_children(node, &left_proof.node, &right_proof.node)?;
            Ok(total)
        }
        other => Err(format!("unknown index node kind: {other:?}")),
    }
}

fn hit_rank_cmp(a: &ClaimedHit, b: &ClaimedHit) -> Ordering {
    b.score
        .cmp_for_same_query(&a.score)
        .then_with(|| a.id.cmp(&b.id))
}

/// Verify a certificate against a trusted pack root, the query and `k`.
///
/// This needs no pack file: the certificate carries the authenticated header,
/// the opened entries and the pruned bounds.
pub fn verify_certificate(
    certificate: &TopKCertificate,
    trusted: &TrustedRoot,
    query: &[i32],
    k: usize,
) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    if certificate.format != CERTIFICATE_FORMAT {
        errors.push(format!(
            "unsupported certificate format: {} (expected {CERTIFICATE_FORMAT})",
            certificate.format
        ));
    }
    if let Err(error) = check_certificate_header(&certificate.header, trusted) {
        errors.push(error);
        return Err(errors);
    }
    let header = &certificate.header;
    let claim = &certificate.claim;
    if claim.format != CLAIM_FORMAT {
        errors.push(format!(
            "unsupported claim format: {} (expected {CLAIM_FORMAT})",
            claim.format
        ));
    }
    let root = trusted.to_hex();
    if claim.pack_root != root {
        errors.push(format!(
            "pack_root: expected {root}, claimed {}",
            claim.pack_root
        ));
    }
    if claim.ranking != RANKING {
        errors.push(format!(
            "ranking: expected {RANKING}, claimed {}",
            claim.ranking
        ));
    }
    let query_hash = vector_sha256(query);
    if claim.query_vector_sha256 != query_hash {
        errors.push(format!(
            "query_vector_sha256: expected {query_hash}, claimed {}",
            claim.query_vector_sha256
        ));
    }
    if claim.k != k {
        errors.push(format!("k: expected {k}, claimed {}", claim.k));
    }
    if k == 0 {
        errors.push("k must be at least 1".into());
    }
    if query.len() != header.model.dimension {
        errors.push(format!(
            "query has {} dimensions, expected {}",
            query.len(),
            header.model.dimension
        ));
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let expected_hits = k.min(header.roots.entry_count);
    if claim.hits.len() != expected_hits {
        return Err(vec![format!(
            "number of hits: expected {expected_hits}, claimed {}",
            claim.hits.len()
        )]);
    }
    let index_root = parse_hex(&header.roots.index_root)
        .map(|_| header.roots.index_root.as_str())
        .ok_or_else(|| vec!["header index_root is not 64 hexadecimal digits".to_string()])?;
    let mut walked = Walked {
        opened: Vec::new(),
        pruned: Vec::new(),
    };
    let covered = match walk_proof(&certificate.proof, index_root, header, query, &mut walked) {
        Ok(covered) => covered,
        Err(error) => return Err(vec![error]),
    };
    if covered != header.roots.entry_count {
        return Err(vec![format!(
            "certificate proof covers {covered} entries, pack has {}",
            header.roots.entry_count
        )]);
    }
    if let Err(error) = check_opened(claim, &walked) {
        return Err(vec![error]);
    }
    let kth = &claim.hits[claim.hits.len() - 1];
    for node in &walked.pruned {
        match node_upper_bound_cmp(node, &kth.score, query) {
            Ok(Ordering::Less) => {}
            Ok(_) => {
                return Err(vec![format!(
                    "pruned index node {} is not strictly below the k-th score",
                    node.hash
                )]);
            }
            Err(error) => return Err(vec![error]),
        }
    }
    Ok(())
}

fn check_opened(claim: &Claim, walked: &Walked) -> Result<(), String> {
    let mut map: BTreeMap<&str, (&Entry, &CosineScore)> = BTreeMap::new();
    for (entry, score) in &walked.opened {
        if map.insert(entry.id.as_str(), (entry, score)).is_some() {
            return Err(format!("opened entry id appears twice: {}", entry.id));
        }
    }
    let mut hit_ids = HashSet::new();
    for (index, hit) in claim.hits.iter().enumerate() {
        if !hit_ids.insert(hit.id.as_str()) {
            return Err(format!("hit {} appears twice: {}", index, hit.id));
        }
        let Some((entry, score)) = map.get(hit.id.as_str()) else {
            return Err(format!(
                "hit {} {} is not opened in the certificate",
                index, hit.id
            ));
        };
        if hit.source != entry.source {
            return Err(format!(
                "hit {index} {}: expected source {:?}, claimed {:?}",
                hit.id, entry.source, hit.source
            ));
        }
        if hit.score != **score {
            return Err(format!(
                "hit {index} {}: score does not match its opened vector",
                hit.id
            ));
        }
    }
    for pair in claim.hits.windows(2) {
        if hit_rank_cmp(&pair[0], &pair[1]) != Ordering::Less {
            return Err(format!(
                "hits are not in exact ranking order: {} comes before {}",
                pair[0].id, pair[1].id
            ));
        }
    }
    let kth = &claim.hits[claim.hits.len() - 1];
    let mut ties = 0usize;
    for (id, (entry, score)) in &map {
        if hit_ids.contains(id) {
            continue;
        }
        match score.cmp_for_same_query(&kth.score) {
            Ordering::Less => {}
            Ordering::Equal => {
                if entry.id <= kth.id {
                    return Err(format!(
                        "entry {} ranks before the claimed k-th hit {}",
                        entry.id, kth.id
                    ));
                }
                ties += 1;
            }
            Ordering::Greater => {
                return Err(format!(
                    "entry {} ranks before the claimed k-th hit {}",
                    entry.id, kth.id
                ));
            }
        }
    }
    if ties != claim.ties_beyond_k {
        return Err(format!(
            "ties_beyond_k: expected {ties}, claimed {}",
            claim.ties_beyond_k
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn certificate_format_is_stable() {
        assert_eq!(CERTIFICATE_FORMAT, "knowledgeops-top-k-certificate/1");
    }
}
