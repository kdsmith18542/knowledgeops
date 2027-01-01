use crate::merkle::{hash_domain, hex, merkle_proof, merkle_root, parse_hex, verify_merkle_proof};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

pub const FORMAT: &str = "knowledgeops-exact-pack/0.1";
pub const VECTOR_ENCODING: &str = "int32-q16.16";

const CORPUS_LEAF_DOMAIN: &str = "knowledgeops:corpus-leaf:v1";
const VECTOR_LEAF_DOMAIN: &str = "knowledgeops:vector-leaf:v1";
const ENTRY_LEAF_DOMAIN: &str = "knowledgeops:entry-leaf:v1";
const MODEL_DOMAIN: &str = "knowledgeops:model-binding:v1";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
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
pub struct Roots {
    pub corpus_root: String,
    pub vector_root: String,
    pub leaf_root: String,
    pub entry_count: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Pack {
    pub format: String,
    pub model: ModelBinding,
    pub vector_encoding: String,
    pub chunking: String,
    pub entries: Vec<Entry>,
    pub roots: Roots,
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

fn vector_bytes(vector: &[i32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vector.len() * 4);
    for value in vector {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

fn corpus_leaf(id: &str, source: &str, text: &str) -> [u8; 32] {
    hash_domain(
        CORPUS_LEAF_DOMAIN,
        &[id.as_bytes(), source.as_bytes(), text.as_bytes()],
    )
}

fn vector_leaf(id: &str, model: &ModelBinding, vector: &[i32]) -> [u8; 32] {
    let md = model_digest(model);
    let vb = vector_bytes(vector);
    hash_domain(VECTOR_LEAF_DOMAIN, &[id.as_bytes(), &md, &vb])
}

fn entry_leaf(corpus: [u8; 32], vector: [u8; 32]) -> [u8; 32] {
    hash_domain(ENTRY_LEAF_DOMAIN, &[&corpus, &vector])
}

fn compute_roots(entries: &[Entry], model: &ModelBinding) -> Roots {
    let corpus: Vec<[u8; 32]> = entries
        .iter()
        .map(|e| corpus_leaf(&e.id, &e.source, &e.text))
        .collect();
    let vectors: Vec<[u8; 32]> = entries
        .iter()
        .map(|e| vector_leaf(&e.id, model, &e.vector))
        .collect();
    let leaves: Vec<[u8; 32]> = corpus
        .iter()
        .zip(vectors.iter())
        .map(|(c, v)| entry_leaf(*c, *v))
        .collect();
    Roots {
        corpus_root: hex(&merkle_root(&corpus)),
        vector_root: hex(&merkle_root(&vectors)),
        leaf_root: hex(&merkle_root(&leaves)),
        entry_count: entries.len(),
    }
}

pub fn build_pack(
    model: ModelBinding,
    chunking: String,
    raw: Vec<RawEntry>,
) -> Result<Pack, String> {
    if model.dimension == 0 {
        return Err("model dimension must be positive".into());
    }
    if model.activation_bits == 0 {
        return Err("activation bits must be positive".into());
    }
    let mut by_id = std::collections::BTreeMap::new();
    for entry in raw {
        if entry.id.is_empty() {
            return Err("entry id must not be empty".into());
        }
        if entry.vector.len() != model.dimension {
            return Err(format!(
                "entry {} has {} dimensions, expected {}",
                entry.id,
                entry.vector.len(),
                model.dimension
            ));
        }
        let id = entry.id.clone();
        if by_id.insert(id.clone(), entry).is_some() {
            return Err(format!("duplicate entry id: {id}"));
        }
    }
    let mut entries = Vec::with_capacity(by_id.len());
    for (_, raw) in by_id {
        let corpus = corpus_leaf(&raw.id, &raw.source, &raw.text);
        let vector = vector_leaf(&raw.id, &model, &raw.vector);
        let leaf = entry_leaf(corpus, vector);
        let vb = vector_bytes(&raw.vector);
        entries.push(Entry {
            id: raw.id,
            source: raw.source,
            text_sha256: hex(&crate::merkle::sha256(raw.text.as_bytes())),
            text: raw.text,
            vector: raw.vector,
            vector_sha256: hex(&hash_domain("knowledgeops:vector-bytes:v1", &[&vb])),
            leaf_sha256: hex(&leaf),
        });
    }
    let roots = compute_roots(&entries, &model);
    Ok(Pack {
        format: FORMAT.to_string(),
        model,
        vector_encoding: VECTOR_ENCODING.to_string(),
        chunking,
        entries,
        roots,
    })
}

pub fn verify_pack(pack: &Pack) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    if pack.format != FORMAT {
        errors.push(format!("unsupported format: {}", pack.format));
    }
    if pack.vector_encoding != VECTOR_ENCODING {
        errors.push(format!(
            "unsupported vector encoding: {}",
            pack.vector_encoding
        ));
    }
    if pack.model.dimension == 0 {
        errors.push("model dimension is zero".into());
    }
    if pack.model.activation_bits == 0 {
        errors.push("model activation_bits is zero".into());
    }
    let mut seen = HashSet::new();
    let mut corpus_leaves = Vec::with_capacity(pack.entries.len());
    let mut vector_leaves = Vec::with_capacity(pack.entries.len());
    let mut entry_leaves = Vec::with_capacity(pack.entries.len());
    for entry in &pack.entries {
        if !seen.insert(entry.id.clone()) {
            errors.push(format!("duplicate entry id: {}", entry.id));
        }
        if entry.vector.len() != pack.model.dimension {
            errors.push(format!(
                "entry {}: vector length {} != model dimension {}",
                entry.id,
                entry.vector.len(),
                pack.model.dimension
            ));
        }
        let text_hash = hex(&crate::merkle::sha256(entry.text.as_bytes()));
        if text_hash != entry.text_sha256 {
            errors.push(format!("entry {}: text_sha256 mismatch", entry.id));
        }
        let vb = vector_bytes(&entry.vector);
        let vhash = hex(&hash_domain("knowledgeops:vector-bytes:v1", &[&vb]));
        if vhash != entry.vector_sha256 {
            errors.push(format!("entry {}: vector_sha256 mismatch", entry.id));
        }
        let corpus = corpus_leaf(&entry.id, &entry.source, &entry.text);
        let vector = vector_leaf(&entry.id, &pack.model, &entry.vector);
        let leaf = entry_leaf(corpus, vector);
        if hex(&leaf) != entry.leaf_sha256 {
            errors.push(format!("entry {}: leaf_sha256 mismatch", entry.id));
        }
        corpus_leaves.push(corpus);
        vector_leaves.push(vector);
        entry_leaves.push(leaf);
    }
    let expected = compute_roots(&pack.entries, &pack.model);
    if pack.roots.entry_count != pack.entries.len() {
        errors.push(format!(
            "root entry_count {} != entries {}",
            pack.roots.entry_count,
            pack.entries.len()
        ));
    }
    if pack.roots.corpus_root != hex(&merkle_root(&corpus_leaves)) {
        errors.push("corpus_root mismatch".into());
    }
    if pack.roots.vector_root != hex(&merkle_root(&vector_leaves)) {
        errors.push("vector_root mismatch".into());
    }
    if pack.roots.leaf_root != hex(&merkle_root(&entry_leaves)) {
        errors.push("leaf_root mismatch".into());
    }
    if errors.is_empty() && pack.roots != expected {
        errors.push("roots do not match recomputed roots".into());
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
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

pub fn verify_leaf_proof(pack: &Pack, id: &str, proof: &LeafProof) -> Result<(), String> {
    if proof.id != id {
        return Err("proof id does not match entry".into());
    }
    let index = pack
        .entries
        .iter()
        .position(|e| e.id == id)
        .ok_or_else(|| format!("entry not found: {id}"))?;
    if proof.index != index {
        return Err("proof index does not match entry position".into());
    }
    let entry = &pack.entries[index];
    let corpus = corpus_leaf(&entry.id, &entry.source, &entry.text);
    let vector = vector_leaf(&entry.id, &pack.model, &entry.vector);
    let leaf = entry_leaf(corpus, vector);
    let parse = |items: &[String]| -> Result<Vec<[u8; 32]>, String> {
        items
            .iter()
            .map(|s| parse_hex(s).ok_or_else(|| "bad proof hash".to_string()))
            .collect()
    };
    let corpus_root =
        parse_hex(&pack.roots.corpus_root).ok_or_else(|| "bad corpus root".to_string())?;
    let vector_root =
        parse_hex(&pack.roots.vector_root).ok_or_else(|| "bad vector root".to_string())?;
    let leaf_root = parse_hex(&pack.roots.leaf_root).ok_or_else(|| "bad leaf root".to_string())?;
    if !verify_merkle_proof(
        corpus,
        index,
        pack.entries.len(),
        &parse(&proof.corpus_siblings)?,
        corpus_root,
    ) {
        return Err("corpus proof failed".into());
    }
    if !verify_merkle_proof(
        vector,
        index,
        pack.entries.len(),
        &parse(&proof.vector_siblings)?,
        vector_root,
    ) {
        return Err("vector proof failed".into());
    }
    if !verify_merkle_proof(
        leaf,
        index,
        pack.entries.len(),
        &parse(&proof.leaf_siblings)?,
        leaf_root,
    ) {
        return Err("leaf proof failed".into());
    }
    Ok(())
}

pub fn load_pack(path: &Path) -> Result<Pack, String> {
    let bytes = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("parse {}: {e}", path.display()))
}

pub fn save_pack(pack: &Pack, path: &Path) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(pack).map_err(|e| format!("serialize pack: {e}"))?;
    fs::write(path, bytes).map_err(|e| format!("write {}: {e}", path.display()))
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
