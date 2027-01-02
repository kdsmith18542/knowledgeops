use crate::index::index_root_over;
use crate::merkle::{hash_domain, hex, merkle_proof, merkle_root, parse_hex, verify_merkle_proof};
use crate::retrieval::RANKING;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

pub const FORMAT: &str = "knowledgeops-exact-pack/0.5";
/// The format that [`upgrade_pack`] accepts. It differs in the index alone.
pub const PREVIOUS_FORMAT: &str = "knowledgeops-exact-pack/0.4";
pub const VECTOR_ENCODING: &str = "int32-q16.16";
/// What a model hash holds when the pack's maker does not state it.
pub const UNSPECIFIED: &str = "unspecified";

const CORPUS_LEAF_DOMAIN: &str = "knowledgeops:corpus-leaf:v1";
const VECTOR_LEAF_DOMAIN: &str = "knowledgeops:vector-leaf:v1";
const ENTRY_LEAF_DOMAIN: &str = "knowledgeops:entry-leaf:v1";
const MODEL_DOMAIN: &str = "knowledgeops:model-binding:v1";
const PACK_ROOT_DOMAIN: &str = "knowledgeops:pack-root:v2";

/// The model that made the vectors. Each hash is 64 lowercase hexadecimal digits
/// or [`UNSPECIFIED`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ModelBinding {
    pub name: String,
    pub weights_sha256: String,
    pub config_sha256: String,
    pub tokenizer_sha256: String,
    pub arithmetic: String,
    pub activation_bits: u16,
    pub dimension: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub id: String,
    pub source: String,
    pub text: String,
    pub text_sha256: String,
    pub vector: Vec<i32>,
    pub vector_sha256: String,
    pub leaf_sha256: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Roots {
    pub corpus_root: String,
    pub vector_root: String,
    pub leaf_root: String,
    /// Root over the rounded vector copies that certificates use; see [`crate::index`].
    pub index_root: String,
    pub entry_count: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    pub format: String,
    pub model: ModelBinding,
    pub vector_encoding: String,
    /// How results are ranked. Absent before format 0.3.
    #[serde(default)]
    pub ranking: String,
    pub chunking: String,
    pub entries: Vec<Entry>,
    pub roots: Roots,
}

/// Everything in a pack except its entries. The pack root is a hash of these
/// fields; the entries are covered through the three Merkle roots.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackHeader {
    pub format: String,
    pub model: ModelBinding,
    pub vector_encoding: String,
    /// How results are ranked. Absent before format 0.3.
    #[serde(default)]
    pub ranking: String,
    pub chunking: String,
    pub roots: Roots,
}

impl PackHeader {
    /// The single hash that commits to the format, model binding, vector
    /// encoding, ranking, chunking, entry count and all entries.
    pub fn pack_root(&self) -> [u8; 32] {
        hash_domain(
            PACK_ROOT_DOMAIN,
            &[
                self.format.as_bytes(),
                &model_digest(&self.model),
                self.vector_encoding.as_bytes(),
                self.ranking.as_bytes(),
                self.chunking.as_bytes(),
                &(self.roots.entry_count as u64).to_le_bytes(),
                self.roots.corpus_root.as_bytes(),
                self.roots.vector_root.as_bytes(),
                self.roots.leaf_root.as_bytes(),
                self.roots.index_root.as_bytes(),
            ],
        )
    }
}

impl Pack {
    /// The entries without their hashes, as [`build_pack`] takes them.
    pub fn raw_entries(&self) -> Vec<RawEntry> {
        let raw = self.entries.iter().map(|entry| RawEntry {
            id: entry.id.clone(),
            source: entry.source.clone(),
            text: entry.text.clone(),
            vector: entry.vector.clone(),
        });
        raw.collect()
    }

    pub fn header(&self) -> PackHeader {
        PackHeader {
            format: self.format.clone(),
            model: self.model.clone(),
            vector_encoding: self.vector_encoding.clone(),
            ranking: self.ranking.clone(),
            chunking: self.chunking.clone(),
            roots: self.roots.clone(),
        }
    }
}

/// A pack root that the checker obtained from a source other than the pack
/// being checked. A root computed from that same pack proves nothing about who
/// made it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrustedRoot([u8; 32]);

impl TrustedRoot {
    pub fn new(root: [u8; 32]) -> Self {
        Self(root)
    }

    /// Parse a root written as 64 hexadecimal digits.
    pub fn parse(s: &str) -> Result<Self, String> {
        parse_hex(s)
            .map(Self)
            .ok_or_else(|| "trusted root must be 64 hexadecimal digits".into())
    }

    pub fn to_hex(&self) -> String {
        hex(&self.0)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RawEntry {
    pub id: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub text: String,
    pub vector: Vec<i32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct LeafProof {
    pub id: String,
    pub index: usize,
    pub corpus_siblings: Vec<String>,
    pub vector_siblings: Vec<String>,
    pub leaf_siblings: Vec<String>,
}

fn model_bytes(model: &ModelBinding) -> Vec<u8> {
    let mut out = Vec::new();
    for s in [
        &model.name,
        &model.weights_sha256,
        &model.config_sha256,
        &model.tokenizer_sha256,
        &model.arithmetic,
    ] {
        out.extend_from_slice(&(s.len() as u64).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    }
    out.extend_from_slice(&model.activation_bits.to_le_bytes());
    out.extend_from_slice(&(model.dimension as u64).to_le_bytes());
    out
}

pub fn model_digest(model: &ModelBinding) -> [u8; 32] {
    let bytes = model_bytes(model);
    hash_domain(MODEL_DOMAIN, &[&bytes])
}

pub(crate) fn vector_bytes(vector: &[i32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vector.len() * 4);
    for value in vector {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

/// The hash in an entry's `vector_sha256` and a claim's `query_vector_sha256`.
pub(crate) fn vector_sha256(vector: &[i32]) -> String {
    hex(&hash_domain(
        "knowledgeops:vector-bytes:v1",
        &[&vector_bytes(vector)],
    ))
}

pub(crate) fn corpus_leaf(id: &str, source: &str, text: &str) -> [u8; 32] {
    hash_domain(
        CORPUS_LEAF_DOMAIN,
        &[id.as_bytes(), source.as_bytes(), text.as_bytes()],
    )
}

pub(crate) fn vector_leaf(id: &str, model: &ModelBinding, vector: &[i32]) -> [u8; 32] {
    let md = model_digest(model);
    let vb = vector_bytes(vector);
    hash_domain(VECTOR_LEAF_DOMAIN, &[id.as_bytes(), &md, &vb])
}

pub(crate) fn entry_leaf(corpus: [u8; 32], vector: [u8; 32]) -> [u8; 32] {
    hash_domain(ENTRY_LEAF_DOMAIN, &[&corpus, &vector])
}

/// The entry leaf hash under the leaf root, which the index also commits to.
pub(crate) fn entry_leaf_hash(entry: &Entry, model: &ModelBinding) -> [u8; 32] {
    let corpus = corpus_leaf(&entry.id, &entry.source, &entry.text);
    let vector = vector_leaf(&entry.id, model, &entry.vector);
    entry_leaf(corpus, vector)
}

fn compute_roots(entries: &[Entry], hashes: &[EntryHashes]) -> Roots {
    let root = |of: fn(&EntryHashes) -> [u8; 32]| {
        let leaves: Vec<[u8; 32]> = hashes.iter().map(of).collect();
        hex(&merkle_root(&leaves))
    };
    let leaves = hashes.iter().map(|hashes| hashes.leaf);
    Roots {
        corpus_root: root(|hashes| hashes.corpus),
        vector_root: root(|hashes| hashes.vector),
        leaf_root: root(|hashes| hashes.leaf),
        index_root: hex(&index_root_over(entries.iter().zip(leaves))),
        entry_count: entries.len(),
    }
}

pub fn build_pack(
    model: ModelBinding,
    chunking: String,
    raw: Vec<RawEntry>,
) -> Result<Pack, String> {
    if let Some(error) = check_model(&model).into_iter().next() {
        return Err(error);
    }
    if raw.is_empty() {
        return Err(NO_ENTRIES.into());
    }
    let mut by_id = std::collections::BTreeMap::new();
    for entry in raw {
        if entry.id.is_empty() {
            return Err(EMPTY_ID.into());
        }
        if entry.vector.len() != model.dimension {
            return Err(format!(
                "entry {} has {} dimensions, expected {}",
                entry.id,
                entry.vector.len(),
                model.dimension
            ));
        }
        if is_zero(&entry.vector) {
            return Err(zero_vector(&entry.id));
        }
        let id = entry.id.clone();
        if by_id.insert(id.clone(), entry).is_some() {
            return Err(format!("duplicate entry id: {id}"));
        }
    }
    let mut entries = Vec::with_capacity(by_id.len());
    for (_, raw) in by_id {
        entries.push(seal_entry(raw, &model));
    }
    let hashes: Vec<_> = entries.iter().map(|e| hash_entry(e, &model)).collect();
    let roots = compute_roots(&entries, &hashes);
    Ok(Pack {
        format: FORMAT.to_string(),
        model,
        vector_encoding: VECTOR_ENCODING.to_string(),
        ranking: RANKING.to_string(),
        chunking,
        entries,
        roots,
    })
}

/// An entry with the hashes that follow from its content.
pub(crate) fn seal_entry(raw: RawEntry, model: &ModelBinding) -> Entry {
    let corpus = corpus_leaf(&raw.id, &raw.source, &raw.text);
    let vector = vector_leaf(&raw.id, model, &raw.vector);
    Entry {
        id: raw.id,
        source: raw.source,
        text_sha256: hex(&crate::merkle::sha256(raw.text.as_bytes())),
        text: raw.text,
        vector_sha256: vector_sha256(&raw.vector),
        vector: raw.vector,
        leaf_sha256: hex(&entry_leaf(corpus, vector)),
    }
}

const NO_ENTRIES: &str = "pack has no entries";
pub(crate) const EMPTY_ID: &str = "entry id is empty";

fn check_model(model: &ModelBinding) -> Vec<String> {
    let mut errors = Vec::new();
    if model.dimension == 0 {
        errors.push("model dimension is zero".into());
    }
    if model.activation_bits == 0 {
        errors.push("model activation_bits is zero".into());
    }
    for (field, value) in [
        ("weights_sha256", &model.weights_sha256),
        ("config_sha256", &model.config_sha256),
        ("tokenizer_sha256", &model.tokenizer_sha256),
    ] {
        let canonical = parse_hex(value).is_some_and(|hash| hex(&hash) == *value);
        if !canonical && value != UNSPECIFIED {
            errors.push(format!(
                "model {field} is {value:?}, not 64 lowercase hexadecimal digits or {UNSPECIFIED:?}"
            ));
        }
    }
    errors
}

/// A zero vector has no direction, so it has no cosine and cannot be ranked.
fn is_zero(vector: &[i32]) -> bool {
    vector.iter().all(|x| *x == 0)
}

fn zero_vector(id: &str) -> String {
    format!("entry {id}: vector is all zeros and has no cosine")
}

pub(crate) struct EntryHashes {
    pub(crate) corpus: [u8; 32],
    pub(crate) vector: [u8; 32],
    pub(crate) leaf: [u8; 32],
}

pub(crate) fn hash_entry(entry: &Entry, model: &ModelBinding) -> EntryHashes {
    let corpus = corpus_leaf(&entry.id, &entry.source, &entry.text);
    let vector = vector_leaf(&entry.id, model, &entry.vector);
    EntryHashes {
        corpus,
        vector,
        leaf: entry_leaf(corpus, vector),
    }
}

/// Check an entry's id, its vector and the hashes stored beside its content.
pub(crate) fn check_entry(
    entry: &Entry,
    model: &ModelBinding,
    hashes: &EntryHashes,
) -> Vec<String> {
    let mut errors = Vec::new();
    if entry.id.is_empty() {
        errors.push(EMPTY_ID.into());
    }
    if entry.vector.len() != model.dimension {
        errors.push(format!(
            "entry {}: vector length {} != model dimension {}",
            entry.id,
            entry.vector.len(),
            model.dimension
        ));
    }
    if is_zero(&entry.vector) {
        errors.push(zero_vector(&entry.id));
    }
    if hex(&crate::merkle::sha256(entry.text.as_bytes())) != entry.text_sha256 {
        errors.push(format!("entry {}: text_sha256 mismatch", entry.id));
    }
    if vector_sha256(&entry.vector) != entry.vector_sha256 {
        errors.push(format!("entry {}: vector_sha256 mismatch", entry.id));
    }
    if hex(&hashes.leaf) != entry.leaf_sha256 {
        errors.push(format!("entry {}: leaf_sha256 mismatch", entry.id));
    }
    errors
}

fn unsupported_format(format: &str) -> String {
    let remedy = if format == PREVIOUS_FORMAT {
        "upgrade the pack with convert, which gives it a new root"
    } else {
        "rebuild the pack from its entries"
    };
    format!("unsupported format: {format} (expected {FORMAT}; {remedy})")
}

fn unsupported_ranking(ranking: &str) -> String {
    format!("unsupported ranking: {ranking:?} (expected {RANKING})")
}

fn check_header_root(header: &PackHeader, trusted: &TrustedRoot) -> Result<(), String> {
    let root = header.pack_root();
    if root == trusted.0 {
        Ok(())
    } else {
        Err(format!(
            "pack root mismatch: trusted {}, pack has {}",
            trusted.to_hex(),
            hex(&root)
        ))
    }
}

/// Check the small pack header carried by a compact certificate. Unlike
/// [`verify_pack`], this does not inspect any entries.
pub(crate) fn check_certificate_header(
    header: &PackHeader,
    trusted: &TrustedRoot,
) -> Result<(), String> {
    check_header_root(header, trusted)?;
    if header.format != FORMAT {
        return Err(unsupported_format(&header.format));
    }
    if header.ranking != RANKING {
        return Err(unsupported_ranking(&header.ranking));
    }
    if header.vector_encoding != VECTOR_ENCODING {
        return Err(format!(
            "unsupported vector encoding: {}",
            header.vector_encoding
        ));
    }
    if let Some(error) = check_model(&header.model).into_iter().next() {
        return Err(error);
    }
    if header.roots.entry_count == 0 {
        return Err(NO_ENTRIES.into());
    }
    for (name, value) in [
        ("corpus_root", &header.roots.corpus_root),
        ("vector_root", &header.roots.vector_root),
        ("leaf_root", &header.roots.leaf_root),
        ("index_root", &header.roots.index_root),
    ] {
        let hash =
            parse_hex(value).ok_or_else(|| format!("{name} is not 64 hexadecimal digits"))?;
        if hex(&hash) != *value {
            return Err(format!("{name} is not lowercase hexadecimal"));
        }
    }
    Ok(())
}

/// Verify that `pack` is internally consistent and is the pack that `trusted`
/// commits to.
pub fn verify_pack(pack: &Pack, trusted: &TrustedRoot) -> Result<(), Vec<String>> {
    let mut errors = check_consistency(pack).err().unwrap_or_default();
    if let Err(error) = check_header_root(&pack.header(), trusted) {
        errors.push(error);
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Check a pack against the hashes stored inside it and the rules that
/// [`build_pack`] follows, including the order of the entries.
///
/// This finds damage and incomplete edits. It is not evidence of authenticity,
/// because anyone can change a pack and recompute its hashes. Use
/// [`verify_pack`] to check a pack received from someone else.
pub fn check_consistency(pack: &Pack) -> Result<(), Vec<String>> {
    let (mut errors, roots) = check_contents(pack, FORMAT);
    // Another format has another index.
    if pack.format == FORMAT && pack.roots.index_root != roots.index_root {
        errors.push("index_root mismatch".into());
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Everything that [`check_consistency`] checks except the index root, for a pack
/// in `format`, and the roots that follow from the entries.
fn check_contents(pack: &Pack, format: &str) -> (Vec<String>, Roots) {
    let mut errors = Vec::new();
    if pack.format != format {
        errors.push(unsupported_format(&pack.format));
    } else if pack.ranking != RANKING {
        errors.push(unsupported_ranking(&pack.ranking));
    }
    if pack.vector_encoding != VECTOR_ENCODING {
        errors.push(format!(
            "unsupported vector encoding: {}",
            pack.vector_encoding
        ));
    }
    errors.extend(check_model(&pack.model));
    if pack.entries.is_empty() {
        errors.push(NO_ENTRIES.into());
    }
    let mut seen = HashSet::new();
    let mut hashes = Vec::with_capacity(pack.entries.len());
    for entry in &pack.entries {
        if !seen.insert(entry.id.as_str()) {
            errors.push(format!("duplicate entry id: {}", entry.id));
        }
        let entry_hashes = hash_entry(entry, &pack.model);
        errors.extend(check_entry(entry, &pack.model, &entry_hashes));
        hashes.push(entry_hashes);
    }
    for pair in pack.entries.windows(2) {
        if pair[0].id > pair[1].id {
            errors.push(format!(
                "entries are not in id order: {} comes before {}",
                pair[0].id, pair[1].id
            ));
        }
    }
    let roots = compute_roots(&pack.entries, &hashes);
    if pack.roots.entry_count != roots.entry_count {
        errors.push(format!(
            "root entry_count {} != entries {}",
            pack.roots.entry_count, roots.entry_count
        ));
    }
    for (name, stated, computed) in [
        ("corpus_root", &pack.roots.corpus_root, &roots.corpus_root),
        ("vector_root", &pack.roots.vector_root, &roots.vector_root),
        ("leaf_root", &pack.roots.leaf_root, &roots.leaf_root),
    ] {
        if stated != computed {
            errors.push(format!("{name} mismatch"));
        }
    }
    (errors, roots)
}

/// Make a pack in the current format from one in [`PREVIOUS_FORMAT`], with the
/// same model, chunking and entries.
///
/// The new pack has another root, so a root or signature for the old one does not
/// cover it. With `trusted`, the old pack must be the one that it commits to, and
/// then the new root is as trustworthy as the old one. The old index is dropped
/// without being recomputed; the other roots cover all entries.
pub fn upgrade_pack(pack: &Pack, trusted: Option<&TrustedRoot>) -> Result<Pack, Vec<String>> {
    let (mut errors, _) = check_contents(pack, PREVIOUS_FORMAT);
    if let Some(Err(error)) = trusted.map(|root| check_header_root(&pack.header(), root)) {
        errors.push(error);
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    build_pack(
        pack.model.clone(),
        pack.chunking.clone(),
        pack.raw_entries(),
    )
    .map_err(|error| vec![error])
}

pub fn leaf_proof(pack: &Pack, id: &str) -> Result<LeafProof, String> {
    let index = pack
        .entries
        .iter()
        .position(|e| e.id == id)
        .ok_or_else(|| format!("entry not found: {id}"))?;
    let corpus: Vec<[u8; 32]> = pack
        .entries
        .iter()
        .map(|e| corpus_leaf(&e.id, &e.source, &e.text))
        .collect();
    let vectors: Vec<[u8; 32]> = pack
        .entries
        .iter()
        .map(|e| vector_leaf(&e.id, &pack.model, &e.vector))
        .collect();
    let leaves: Vec<[u8; 32]> = corpus
        .iter()
        .zip(vectors.iter())
        .map(|(c, v)| entry_leaf(*c, *v))
        .collect();
    let hexes = |p: Option<Vec<[u8; 32]>>| -> Result<Vec<String>, String> {
        p.ok_or_else(|| "no proof".to_string())
            .map(|v| v.into_iter().map(|h| hex(&h)).collect())
    };
    Ok(LeafProof {
        id: id.to_string(),
        index,
        corpus_siblings: hexes(merkle_proof(&corpus, index))?,
        vector_siblings: hexes(merkle_proof(&vectors, index))?,
        leaf_siblings: hexes(merkle_proof(&leaves, index))?,
    })
}

/// Verify that `entry` is at `proof.index` in the pack that `trusted` commits to.
///
/// Only the header, the entry and its proof are needed, not the whole pack. The
/// header is checked against `trusted` before its roots and entry count are used.
pub fn verify_leaf_proof(
    header: &PackHeader,
    trusted: &TrustedRoot,
    entry: &Entry,
    proof: &LeafProof,
) -> Result<(), String> {
    check_header_root(header, trusted)?;
    if header.format != FORMAT {
        return Err(unsupported_format(&header.format));
    }
    if header.ranking != RANKING {
        return Err(unsupported_ranking(&header.ranking));
    }
    if let Some(error) = check_model(&header.model).into_iter().next() {
        return Err(error);
    }
    if proof.id != entry.id {
        return Err("proof id does not match entry".into());
    }
    let hashes = hash_entry(entry, &header.model);
    if let Some(error) = check_entry(entry, &header.model, &hashes)
        .into_iter()
        .next()
    {
        return Err(error);
    }
    let count = header.roots.entry_count;
    for (name, leaf, siblings, root) in [
        (
            "corpus",
            hashes.corpus,
            &proof.corpus_siblings,
            &header.roots.corpus_root,
        ),
        (
            "vector",
            hashes.vector,
            &proof.vector_siblings,
            &header.roots.vector_root,
        ),
        (
            "leaf",
            hashes.leaf,
            &proof.leaf_siblings,
            &header.roots.leaf_root,
        ),
    ] {
        let root = parse_hex(root).ok_or_else(|| format!("bad {name} root"))?;
        let siblings = siblings
            .iter()
            .map(|s| parse_hex(s).ok_or_else(|| "bad proof hash".to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        if !verify_merkle_proof(leaf, proof.index, count, &siblings, root) {
            return Err(format!("{name} proof failed"));
        }
    }
    Ok(())
}

/// Read a pack file in either layout of [`crate::pack_file`]. This does not
/// verify the pack.
pub fn load_pack(path: &Path) -> Result<Pack, String> {
    let bytes = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    Pack::from_json(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Write a pack file in the packed layout.
pub fn save_pack(pack: &Pack, path: &Path) -> Result<(), String> {
    fs::write(path, pack.to_json()?).map_err(|e| format!("write {}: {e}", path.display()))
}

pub fn read_entries(path: &Path) -> Result<Vec<RawEntry>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let mut out = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let entry: RawEntry = serde_json::from_str(line)
            .map_err(|e| format!("{}:{}: {e}", path.display(), line_no + 1))?;
        out.push(entry);
    }
    Ok(out)
}
