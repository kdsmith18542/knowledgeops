use crate::pack::RawEntry;
use base64::Engine;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Deserialize)]
struct DotProofVectorLine {
    id: String,
    #[serde(default)]
    #[allow(dead_code)]
    tokens: Option<Vec<i32>>,
    vector: String,
}

#[derive(Deserialize)]
struct TextLine {
    id: String,
    #[serde(default)]
    source: String,
    text: String,
}

/// DotProof's `DotProof.Embed` writes the vector as base64 of little-endian int32
/// Q16.16 values. Decode exactly those integers; no float conversion.
pub fn decode_vector_base64(encoded: &str) -> Result<Vec<i32>, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|e| format!("base64: {e}"))?;
    if bytes.len() % 4 != 0 {
        return Err(format!(
            "vector byte length {} is not a multiple of 4",
            bytes.len()
        ));
    }
    Ok(bytes
        .chunks_exact(4)
        .map(|chunk| i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect())
}

/// Join DotProof vector JSONL with a text JSONL by id to produce pack entries.
/// Every text must have exactly one vector and every vector must have a text.
pub fn entries_from_dotproof(
    vectors_jsonl: &str,
    texts_jsonl: &str,
) -> Result<Vec<RawEntry>, String> {
    let mut vectors: BTreeMap<String, Vec<i32>> = BTreeMap::new();
    for (line_no, line) in vectors_jsonl.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let row: DotProofVectorLine =
            serde_json::from_str(line).map_err(|e| format!("vectors line {}: {e}", line_no + 1))?;
        if row.id.is_empty() {
            return Err(format!("vectors line {}: empty id", line_no + 1));
        }
        let vector = decode_vector_base64(&row.vector)?;
        if vectors.insert(row.id.clone(), vector).is_some() {
            return Err(format!("duplicate vector id: {}", row.id));
        }
    }
    let mut texts: BTreeMap<String, (String, String)> = BTreeMap::new();
    for (line_no, line) in texts_jsonl.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let row: TextLine =
            serde_json::from_str(line).map_err(|e| format!("texts line {}: {e}", line_no + 1))?;
        if row.id.is_empty() {
            return Err(format!("texts line {}: empty id", line_no + 1));
        }
        if texts
            .insert(row.id.clone(), (row.source, row.text))
            .is_some()
        {
            return Err(format!("duplicate text id: {}", row.id));
        }
    }
    let mut entries = Vec::with_capacity(texts.len());
    for (id, (source, text)) in &texts {
        let vector = vectors
            .get(id)
            .ok_or_else(|| format!("no DotProof vector for text id: {id}"))?;
        entries.push(RawEntry {
            id: id.clone(),
            source: source.clone(),
            text: text.clone(),
            vector: vector.clone(),
        });
    }
    for id in vectors.keys() {
        if !texts.contains_key(id) {
            return Err(format!("no text for DotProof vector id: {id}"));
        }
    }
    Ok(entries)
}

pub fn read_texts_jsonl(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))
}
