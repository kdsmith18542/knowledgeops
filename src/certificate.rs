//! Compact exact top-k certificates.
//!
//! A certificate contains a pack header, the claimed ranking and one proof node for
//! every entry of the pack, in pack order: a returned entry, an entry that ranks
//! after them, or the rounded copy of an entry whose exact upper bound is below the
//! k-th score. Nothing that the verifier can derive is stored: it recomputes the
//! index root from the nodes and compares it with the trusted one. It can be
//! checked with only the certificate, the trusted pack root and the query.

use crate::index::RoundedCopy;
use crate::merkle::{hex, merkle_root, parse_hex};
use crate::pack::{
    check_certificate_header, corpus_leaf, entry_leaf, entry_leaf_hash, vector_leaf, vector_sha256,
    Pack, PackHeader, TrustedRoot, EMPTY_ID,
};
use crate::packed::{pack_code, pack_vector, unpack_code, unpack_vector};
use crate::retrieval::{Claim, ClaimedHit, CosineScore, CLAIM_FORMAT, RANKING};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};

pub const CERTIFICATE_FORMAT: &str = "knowledgeops-top-k-certificate/3";

/// What a certificate shows of one entry. Vectors and codes are strings in the
/// encoding of [`crate::packed`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProofNode {
    /// A returned entry with its content.
    Hit(ProofHit),
    /// An entry that ranks after the returned ones, without its source and text.
    Entry(ProofEntry),
    /// The rounded copy of an entry that ranks after the returned ones.
    Rounded(ProofCopy),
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

/// A rounded copy (see [`crate::index`]) and the hash of the entry it stands for.
/// In JSON it is an array of four strings, in the order of these fields.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(try_from = "[String; 4]", into = "[String; 4]")]
pub struct ProofCopy {
    /// The entry leaf hash, which commits to the id, source, text and vector.
    pub entry_leaf: String,
    pub norm_squared: u128,
    /// The dot product of the vector and the code.
    pub dot: i128,
    pub code: String,
}

impl From<ProofCopy> for [String; 4] {
    fn from(copy: ProofCopy) -> Self {
        let (norm_squared, dot) = (copy.norm_squared.to_string(), copy.dot.to_string());
        [copy.entry_leaf, norm_squared, dot, copy.code]
    }
}

impl TryFrom<[String; 4]> for ProofCopy {
    type Error = String;

    fn try_from([entry_leaf, norm_squared, dot, code]: [String; 4]) -> Result<Self, String> {
        fn number<T: std::str::FromStr + ToString>(text: &str) -> Result<T, String> {
            let number = text.parse().ok();
            number
                .filter(|number: &T| number.to_string() == text)
                .ok_or_else(|| "rounded copy has a malformed number".into())
        }
        Ok(Self {
            entry_leaf,
            norm_squared: number(&norm_squared)?,
            dot: number(&dot)?,
            code,
        })
    }
}

/// A compact proof that `claim` is the exact exact-cosine top-k for the header's
/// pack and the query.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TopKCertificate {
    pub format: String,
    pub header: PackHeader,
    pub claim: Claim,
    /// One node for every entry, in pack order.
    pub proof: Vec<ProofNode>,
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
        let hit_ids: HashSet<&str> = claim.hits.iter().map(|hit| hit.id.as_str()).collect();
        let nodes = pack.entries.iter().map(|entry| {
            if hit_ids.contains(entry.id.as_str()) {
                return ProofNode::Hit(ProofHit {
                    id: entry.id.clone(),
                    source: entry.source.clone(),
                    text: entry.text.clone(),
                    vector: pack_vector(&entry.vector),
                });
            }
            let copy = RoundedCopy::of(&entry.vector);
            // A copy whose numbers are too large rules nothing out.
            if copy.is_below(query, &kth) == Ok(true) {
                return ProofNode::Rounded(ProofCopy {
                    entry_leaf: hex(&entry_leaf_hash(entry, &pack.model)),
                    norm_squared: copy.norm_squared,
                    dot: copy.dot,
                    code: pack_code(&copy.code),
                });
            }
            ProofNode::Entry(ProofEntry {
                id: entry.id.clone(),
                corpus_leaf: hex(&corpus_leaf(&entry.id, &entry.source, &entry.text)),
                vector: pack_vector(&entry.vector),
            })
        });
        let proof = nodes.collect();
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

fn canonical_hash(text: &str, what: &str) -> Result<[u8; 32], String> {
    let hash = parse_hex(text).ok_or_else(|| format!("{what} is not 64 hexadecimal digits"))?;
    if hex(&hash) != text {
        return Err(format!("{what} is not lowercase hexadecimal"));
    }
    Ok(hash)
}

/// What a proof states. None of it is authenticated until `root` equals the
/// trusted index root.
struct Walked {
    root: [u8; 32],
    /// Source (for hits only) and score of every entry with a vector, by id.
    entries: BTreeMap<String, (Option<String>, CosineScore)>,
    /// The rounded copies and their positions in the pack.
    copies: Vec<(usize, RoundedCopy)>,
}

fn walk_proof(proof: &[ProofNode], header: &PackHeader, query: &[i32]) -> Result<Walked, String> {
    let dimension = header.model.dimension;
    let mut leaves = Vec::with_capacity(proof.len());
    let mut entries = BTreeMap::new();
    let mut copies = Vec::new();
    for (position, node) in proof.iter().enumerate() {
        let (id, source, corpus, vector) = match node {
            ProofNode::Rounded(stated) => {
                let wrong = |error| format!("rounded copy {position}: {error}");
                let copy = RoundedCopy {
                    code: unpack_code(&stated.code, dimension).map_err(wrong)?,
                    norm_squared: stated.norm_squared,
                    dot: stated.dot,
                };
                let entry_leaf = canonical_hash(&stated.entry_leaf, "entry_leaf").map_err(wrong)?;
                leaves.push(copy.leaf(&entry_leaf));
                copies.push((position, copy));
                continue;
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
        // Pack order is id order, so this also finds an id that appears twice.
        if let Some((last, _)) = entries.last_key_value().filter(|(last, _)| *last >= id) {
            return Err(format!("entry {id} comes after {last} in the proof"));
        }
        let vector =
            unpack_vector(vector, dimension).map_err(|error| format!("entry {id}: {error}"))?;
        let score =
            CosineScore::new(&vector, query).map_err(|error| format!("entry {id}: {error}"))?;
        let leaf = entry_leaf(corpus, vector_leaf(id, &header.model, &vector));
        leaves.push(RoundedCopy::of(&vector).leaf(&leaf));
        entries.insert(id.clone(), (source, score));
    }
    Ok(Walked {
        root: merkle_root(&leaves),
        entries,
        copies,
    })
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
    // The index root does not fix the number of entries, but the header does.
    if certificate.proof.len() != header.roots.entry_count {
        return Err(vec![format!(
            "certificate proof covers {} entries, pack has {}",
            certificate.proof.len(),
            header.roots.entry_count
        )]);
    }
    let walked = walk_proof(&certificate.proof, header, query).map_err(|error| vec![error])?;
    if hex(&walked.root) != header.roots.index_root {
        return Err(vec![format!(
            "certificate proof does not match the pack's index root: expected {}, proof gives {}",
            header.roots.index_root,
            hex(&walked.root)
        )]);
    }
    check_entries(claim, &walked.entries).map_err(|error| vec![error])?;
    let kth = &claim.hits[claim.hits.len() - 1].score;
    for (position, copy) in &walked.copies {
        match copy.is_below(query, kth) {
            Ok(true) => {}
            Ok(false) => {
                return Err(vec![format!(
                    "rounded copy {position} is not strictly below the k-th score"
                )]);
            }
            Err(error) => return Err(vec![format!("rounded copy {position}: {error}")]),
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
