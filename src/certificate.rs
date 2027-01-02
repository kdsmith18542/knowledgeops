//! Compact exact top-k certificates.
//!
//! A certificate contains a pack header, the claimed ranking and a proof tree
//! over the pack's pruning index. The tree ends in the returned entries, in
//! single entries that rank after them, and in pruned subtrees whose
//! authenticated cosine bound is below the k-th score. Nothing that the verifier
//! can derive is stored: it recomputes every branch from its children and
//! compares one hash with the trusted index root. It can be checked with only
//! the certificate, the trusted pack root and the query.

use crate::index::{build_index_tree, node_upper_bound_cmp, BuiltNode, IndexNode};
use crate::merkle::{hex, parse_hex};
use crate::pack::{
    check_certificate_header, corpus_leaf, entry_leaf, vector_leaf, vector_sha256, Entry, Pack,
    PackHeader, TrustedRoot, EMPTY_ID,
};
use crate::packed::{pack_box, pack_vector, unpack_box, unpack_vector};
use crate::retrieval::{decimal, Claim, ClaimedHit, CosineScore, CLAIM_FORMAT, RANKING};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};

pub const CERTIFICATE_FORMAT: &str = "knowledgeops-top-k-certificate/2";

/// One node in the certificate proof tree. Vectors and boxes are strings in the
/// encoding of [`crate::packed`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProofNode {
    /// An index branch, given only by its two children.
    Branch(Box<ProofNode>, Box<ProofNode>),
    /// A returned entry with its content.
    Hit(ProofHit),
    /// An entry that ranks after the returned ones, without its source and text.
    Entry(ProofEntry),
    /// A subtree in which every entry ranks after the returned ones.
    Pruned(PrunedSubtree),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ProofHit {
    pub id: String,
    pub source: String,
    pub text: String,
    pub vector: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ProofEntry {
    pub id: String,
    /// The corpus leaf hash, which commits to the id, source and text.
    pub corpus_leaf: String,
    pub vector: String,
}

/// The committed fields of an index branch whose children are left out.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PrunedSubtree {
    pub left: String,
    pub right: String,
    pub count: usize,
    pub min_id: String,
    #[serde(with = "decimal")]
    pub min_norm_squared: u128,
    #[serde(with = "decimal")]
    pub max_norm_squared: u128,
    pub min: String,
    /// `max - min` in every coordinate.
    pub span: String,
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
                "unsupported certificate format: {} (expected {CERTIFICATE_FORMAT}; make it again with certify)",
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
    match tree {
        BuiltNode::Leaf { entry_index, .. } => {
            let entry = &entries[*entry_index];
            let vector = pack_vector(&entry.vector);
            Ok(if hit_ids.contains(&entry.id) {
                ProofNode::Hit(ProofHit {
                    id: entry.id.clone(),
                    source: entry.source.clone(),
                    text: entry.text.clone(),
                    vector,
                })
            } else {
                ProofNode::Entry(ProofEntry {
                    id: entry.id.clone(),
                    corpus_leaf: hex(&corpus_leaf(&entry.id, &entry.source, &entry.text)),
                    vector,
                })
            })
        }
        BuiltNode::Internal { node, left, right } => {
            if !tree.contains_hit(entries, hit_ids)
                && node_upper_bound_cmp(node, threshold, query)? == Ordering::Less
            {
                let (min, span) = pack_box(&node.min, &node.max);
                return Ok(ProofNode::Pruned(PrunedSubtree {
                    left: hex(&left.node().hash),
                    right: hex(&right.node().hash),
                    count: node.count,
                    min_id: node.min_id.clone(),
                    min_norm_squared: node.min_norm_squared,
                    max_norm_squared: node.max_norm_squared,
                    min,
                    span,
                }));
            }
            let prove = |child| prove_node(child, entries, query, threshold, hit_ids);
            Ok(ProofNode::Branch(
                Box::new(prove(left)?),
                Box::new(prove(right)?),
            ))
        }
    }
}

/// What the leaves of a proof tree state. None of it is authenticated until the
/// root that [`walk_proof`] returns equals the trusted index root.
#[derive(Default)]
struct Walked {
    /// Source (for hits only) and score of every single entry, by id.
    entries: BTreeMap<String, (Option<String>, CosineScore)>,
    pruned: Vec<IndexNode>,
}

fn canonical_hash(text: &str, what: &str) -> Result<[u8; 32], String> {
    let hash = parse_hex(text).ok_or_else(|| format!("{what} is not 64 hexadecimal digits"))?;
    if hex(&hash) != text {
        return Err(format!("{what} is not lowercase hexadecimal"));
    }
    Ok(hash)
}

/// Rebuild the index node that `proof` stands for, from the leaves up.
fn walk_proof(
    proof: &ProofNode,
    header: &PackHeader,
    query: &[i32],
    walked: &mut Walked,
) -> Result<IndexNode, String> {
    let dimension = header.model.dimension;
    let (id, source, corpus, vector) = match proof {
        ProofNode::Branch(left, right) => {
            let left = walk_proof(left, header, query, walked)?;
            let right = walk_proof(right, header, query, walked)?;
            return IndexNode::internal(&left, &right);
        }
        ProofNode::Pruned(subtree) => {
            let (min, max) = unpack_box(&subtree.min, &subtree.span, dimension)
                .map_err(|error| format!("pruned subtree: {error}"))?;
            let node = IndexNode {
                hash: [0; 32],
                count: subtree.count,
                min_id: subtree.min_id.clone(),
                min_norm_squared: subtree.min_norm_squared,
                max_norm_squared: subtree.max_norm_squared,
                min,
                max,
            }
            .stated(
                &canonical_hash(&subtree.left, "pruned subtree left hash")?,
                &canonical_hash(&subtree.right, "pruned subtree right hash")?,
            )?;
            walked.pruned.push(node.clone());
            return Ok(node);
        }
        ProofNode::Hit(hit) => (
            &hit.id,
            Some(hit.source.clone()),
            corpus_leaf(&hit.id, &hit.source, &hit.text),
            &hit.vector,
        ),
        ProofNode::Entry(entry) => (
            &entry.id,
            None,
            canonical_hash(&entry.corpus_leaf, "entry corpus_leaf")?,
            &entry.vector,
        ),
    };
    if id.is_empty() {
        return Err(EMPTY_ID.into());
    }
    let vector =
        unpack_vector(vector, dimension).map_err(|error| format!("entry {id}: {error}"))?;
    let score = CosineScore::new(&vector, query).map_err(|error| format!("entry {id}: {error}"))?;
    let leaf = entry_leaf(corpus, vector_leaf(id, &header.model, &vector));
    if walked.entries.insert(id.clone(), (source, score)).is_some() {
        return Err(format!("entry id appears twice: {id}"));
    }
    Ok(IndexNode::leaf(id, &vector, &leaf))
}

fn hit_rank_cmp(a: &ClaimedHit, b: &ClaimedHit) -> Ordering {
    b.score
        .cmp_for_same_query(&a.score)
        .then_with(|| a.id.cmp(&b.id))
}

/// Verify a certificate against a trusted pack root, the query and `k`.
///
/// This needs no pack file: the certificate carries the authenticated header,
/// the returned entries and everything needed to rule out the others.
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
    let mut walked = Walked::default();
    let root = match walk_proof(&certificate.proof, header, query, &mut walked) {
        Ok(root) => root,
        Err(error) => return Err(vec![error]),
    };
    if hex(&root.hash) != header.roots.index_root {
        return Err(vec![format!(
            "certificate proof does not match the pack's index root: expected {}, proof gives {}",
            header.roots.index_root,
            hex(&root.hash)
        )]);
    }
    if root.count != header.roots.entry_count {
        return Err(vec![format!(
            "certificate proof covers {} entries, pack has {}",
            root.count, header.roots.entry_count
        )]);
    }
    if let Err(error) = check_entries(claim, &walked.entries) {
        return Err(vec![error]);
    }
    let kth = &claim.hits[claim.hits.len() - 1];
    for node in &walked.pruned {
        match node_upper_bound_cmp(node, &kth.score, query) {
            Ok(Ordering::Less) => {}
            Ok(_) => {
                return Err(vec![format!(
                    "pruned subtree {} is not strictly below the k-th score",
                    hex(&node.hash)
                )]);
            }
            Err(error) => return Err(vec![error]),
        }
    }
    Ok(())
}

/// Check every field of the hits against the entries in the proof, and that every
/// other entry ranks after the last hit.
fn check_entries(
    claim: &Claim,
    entries: &BTreeMap<String, (Option<String>, CosineScore)>,
) -> Result<(), String> {
    let mut hit_ids = HashSet::new();
    for (index, hit) in claim.hits.iter().enumerate() {
        if !hit_ids.insert(hit.id.as_str()) {
            return Err(format!("hit {index} appears twice: {}", hit.id));
        }
        let Some((Some(source), score)) = entries.get(&hit.id) else {
            return Err(format!(
                "hit {index} {} is not a returned entry in the certificate proof",
                hit.id
            ));
        };
        if hit.source != *source {
            return Err(format!(
                "hit {index} {}: expected source {source:?}, claimed {:?}",
                hit.id, hit.source
            ));
        }
        if hit.score != *score {
            return Err(format!(
                "hit {index} {}: score does not match its vector",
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
    for (id, (source, score)) in entries {
        if hit_ids.contains(id.as_str()) {
            continue;
        }
        if source.is_some() {
            return Err(format!(
                "entry {id} is in the proof as a hit but not claimed"
            ));
        }
        let order = score.cmp_for_same_query(&kth.score);
        if order == Ordering::Greater || (order == Ordering::Equal && *id <= kth.id) {
            return Err(format!(
                "entry {id} ranks before the claimed k-th hit {}",
                kth.id
            ));
        }
        ties += usize::from(order == Ordering::Equal);
    }
    if ties != claim.ties_beyond_k {
        return Err(format!(
            "ties_beyond_k: expected {ties}, claimed {}",
            claim.ties_beyond_k
        ));
    }
    Ok(())
}
