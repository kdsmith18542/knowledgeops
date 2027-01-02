//! The layouts of a pack file.
//!
//! The packed layout, [`PACK_FILE_FORMAT`], is what this crate writes. It holds
//! the pack header and each entry's id, source, text and vector, with the vector
//! in the encoding of [`crate::packed`]. The hashes of an entry are left out,
//! because they follow from its content, and are computed on reading.
//!
//! The indented layout is the serialized [`Pack`] itself. Earlier versions wrote
//! it, and it can still be read.
//!
//! The layout is not part of the pack: both give the same [`Pack`] and the same
//! pack root. Reading a file checks its form only. The pack is not authenticated
//! until [`crate::pack::verify_pack`] accepts it.

use crate::pack::{check_entry, hash_entry, seal_entry, Entry, Pack, PackHeader, RawEntry};
use crate::packed::{pack_vector, unpack_vector};
use serde::{Deserialize, Serialize};

pub const PACK_FILE_FORMAT: &str = "knowledgeops-pack-file/1";
const PACK_FILE_FAMILY: &str = "knowledgeops-pack-file/";

/// The encoding of a vector of zeros, which has the same size for any dimension.
const ZEROS: &str = "AA==";

#[derive(Deserialize)]
struct Layout {
    format: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PackFile {
    format: String,
    header: PackHeader,
    entries: Vec<PackedEntry>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PackedEntry {
    id: String,
    source: String,
    text: String,
    vector: String,
}

impl Pack {
    /// Write the pack in the packed layout, as one line of JSON.
    ///
    /// Refuses a pack with an entry that does not match its own hashes or the
    /// model's dimension, because the file would not show the difference.
    pub fn to_json(&self) -> Result<Vec<u8>, String> {
        let entries = self.entries.iter().map(|entry| {
            let hashes = hash_entry(entry, &self.model);
            match check_entry(entry, &self.model, &hashes).into_iter().next() {
                Some(error) => Err(error),
                None => Ok(PackedEntry {
                    id: entry.id.clone(),
                    source: entry.source.clone(),
                    text: entry.text.clone(),
                    vector: pack_vector(&entry.vector),
                }),
            }
        });
        let file = PackFile {
            format: PACK_FILE_FORMAT.into(),
            header: self.header(),
            entries: entries.collect::<Result<_, _>>()?,
        };
        let mut bytes = serde_json::to_vec(&file).map_err(|e| format!("serialize pack: {e}"))?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    /// Read a pack in either layout. This does not verify it.
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        // Each layout has a field near its start that the other refuses, so trying
        // both reads a large file only once.
        let packed = serde_json::from_slice::<PackFile>(bytes);
        let packed = match packed {
            Ok(file) if file.format == PACK_FILE_FORMAT => return file.unpack(),
            other => other,
        };
        let indented = serde_json::from_slice::<Pack>(bytes);
        let indented = match indented {
            Ok(pack) if !pack.format.starts_with(PACK_FILE_FAMILY) => return Ok(pack),
            other => other,
        };
        let parse = |e: serde_json::Error| format!("parse pack: {e}");
        let Layout { format } = serde_json::from_slice(bytes).map_err(parse)?;
        let error = if format == PACK_FILE_FORMAT {
            packed.err()
        } else if format.starts_with(PACK_FILE_FAMILY) {
            None
        } else {
            indented.err()
        };
        Err(error.map_or_else(
            || format!("unsupported pack file format: {format} (expected {PACK_FILE_FORMAT})"),
            parse,
        ))
    }
}

impl PackFile {
    fn unpack(self) -> Result<Pack, String> {
        let Self {
            header, entries, ..
        } = self;
        let entries = entries
            .into_iter()
            .map(|entry| unpack_entry(entry, &header))
            .collect::<Result<_, _>>()?;
        Ok(Pack {
            format: header.format,
            model: header.model,
            vector_encoding: header.vector_encoding,
            ranking: header.ranking,
            chunking: header.chunking,
            entries,
            roots: header.roots,
        })
    }
}

fn unpack_entry(entry: PackedEntry, header: &PackHeader) -> Result<Entry, String> {
    let PackedEntry {
        id,
        source,
        text,
        vector,
    } = entry;
    // The dimension is not trusted yet. Every other encoding takes at least one
    // bit per number, so this also keeps a false dimension from reserving memory.
    if vector == ZEROS {
        return Err(format!("entry {id}: vector is all zeros"));
    }
    let vector =
        unpack_vector(&vector, header.model.dimension).map_err(|e| format!("entry {id}: {e}"))?;
    let raw = RawEntry {
        id,
        source,
        text,
        vector,
    };
    Ok(seal_entry(raw, &header.model))
}
