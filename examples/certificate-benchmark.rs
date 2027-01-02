//! Measures compact top-k certificates on packs of real texts.
//! `benchmarks/real-texts/README.md` says where the texts and vectors come from.
//!
//! ```text
//! cargo run --release --locked --example certificate-benchmark -- \
//!   TEXTS.jsonl QUERIES.jsonl VECTORS.jsonl DOTPROOF_COMMIT OUT_DIR
//! ```
//!
//! `sizes.json` depends only on the inputs. `searches.jsonl` has one line for every
//! certificate behind it, and `timings.json` depends on the machine.

use knowledgeops_pack::certificate::{verify_certificate, ProofNode, TopKCertificate};
use knowledgeops_pack::dotproof::{decode_vector_base64, entries_from_dotproof};
use knowledgeops_pack::merkle::{hex, sha256};
use knowledgeops_pack::pack::{
    build_pack, save_pack, ModelBinding, Pack, PackHeader, RawEntry, TrustedRoot,
};
use knowledgeops_pack::packed::{pack_vector, unpack_vector};
use knowledgeops_pack::recompute::{
    DOTPROOF_ACTIVATION_BITS, DOTPROOF_ARITHMETIC, DOTPROOF_CONFIG_SHA256, DOTPROOF_DIMENSION,
    DOTPROOF_TOKENIZER_SHA256, DOTPROOF_WEIGHTS_SHA256,
};
use knowledgeops_pack::retrieval::{verify_claimed_retrieval, Claim};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

/// Each pack's name and the prefixes of the ids in it.
const PACKS: [(&str, &[&str]); 3] = [
    ("rust", &["rust/"]),
    ("health", &["health/"]),
    ("both", &["rust/", "health/"]),
];
/// Entries taken from each subject for the smaller packs.
const SMALLER: [usize; 3] = [50, 125, 250];
const TOP_K: [usize; 3] = [1, 5, 10];
const TIMED_K: usize = 5;
/// Every timing is the fastest of this many runs.
const RUNS: usize = 3;
const CHUNKING: &str = "real-texts-benchmark-v1";

#[derive(Deserialize)]
struct QueryLine {
    id: String,
    /// The entry that the query was written for.
    expected: String,
}

struct Query {
    id: String,
    expected: String,
    vector: Vec<i32>,
}

#[derive(Deserialize)]
struct VectorLine {
    id: String,
    vector: String,
}

/// The pack with its vectors stored as a certificate stores them, and without the
/// hashes that a checker recomputes.
#[derive(Serialize, Deserialize)]
struct PackedPack {
    header: PackHeader,
    entries: Vec<PackedEntry>,
}

#[derive(Serialize, Deserialize)]
struct PackedEntry {
    id: String,
    source: String,
    text: String,
    vector: String,
}

impl PackedPack {
    fn new(pack: &Pack) -> Self {
        let entries = pack.entries.iter().map(|entry| PackedEntry {
            id: entry.id.clone(),
            source: entry.source.clone(),
            text: entry.text.clone(),
            vector: pack_vector(&entry.vector),
        });
        Self {
            header: pack.header(),
            entries: entries.collect(),
        }
    }

    /// Rebuild the pack. Its root shows whether anything was changed.
    fn unpack(self) -> Result<Pack, String> {
        let dimension = self.header.model.dimension;
        let raw = self.entries.into_iter().map(|entry| {
            Ok(RawEntry {
                vector: unpack_vector(&entry.vector, dimension)?,
                id: entry.id,
                source: entry.source,
                text: entry.text,
            })
        });
        let raw = raw.collect::<Result<_, String>>()?;
        build_pack(self.header.model, self.header.chunking, raw)
    }
}

/// What the leaves of a proof tree hold.
#[derive(Default)]
struct Leaves {
    single_entries: usize,
    pruned_subtrees: usize,
    pruned_entries: usize,
}

impl Leaves {
    fn count(&mut self, node: &ProofNode) {
        match node {
            ProofNode::Branch(left, right) => {
                self.count(left);
                self.count(right);
            }
            ProofNode::Hit(_) => {}
            ProofNode::Entry(_) => self.single_entries += 1,
            ProofNode::Pruned(subtree) => {
                self.pruned_subtrees += 1;
                self.pruned_entries += subtree.count;
            }
        }
    }
}

fn model() -> ModelBinding {
    ModelBinding {
        name: "Qwen3-Embedding-0.6B".into(),
        weights_sha256: DOTPROOF_WEIGHTS_SHA256.into(),
        config_sha256: DOTPROOF_CONFIG_SHA256.into(),
        tokenizer_sha256: DOTPROOF_TOKENIZER_SHA256.into(),
        arithmetic: DOTPROOF_ARITHMETIC.into(),
        activation_bits: DOTPROOF_ACTIVATION_BITS,
        dimension: DOTPROOF_DIMENSION,
    }
}

/// The lower median for an even number of values.
fn median<T: PartialOrd + Copy>(values: &[T]) -> T {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).expect("comparable values"));
    sorted[(sorted.len() - 1) / 2]
}

fn spread(values: &[usize]) -> Value {
    json!({"min": values.iter().min(), "median": median(values), "max": values.iter().max()})
}

/// The result of `work` and its time in milliseconds.
fn time<T>(mut work: impl FnMut() -> T) -> (T, f64) {
    let mut best = f64::INFINITY;
    let mut last = None;
    for _ in 0..RUNS {
        let clock = Instant::now();
        let result = black_box(work());
        best = best.min(clock.elapsed().as_secs_f64() * 1000.0);
        last = Some(result);
    }
    (last.expect("at least one run"), best)
}

fn read_lines<T: for<'de> Deserialize<'de>>(text: &str) -> Result<Vec<T>, Box<dyn Error>> {
    let lines = text.lines().map(serde_json::from_str);
    Ok(lines.collect::<Result<_, _>>()?)
}

fn read(path: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?)
}

fn joined(errors: Vec<String>) -> String {
    errors.join("\n")
}

/// One certificate that was made, checked and compared with the full search.
struct Search<'a> {
    query: &'a str,
    bytes: usize,
    hits: usize,
    leaves: Leaves,
    expected_found: bool,
}

fn search<'a>(
    pack: &Pack,
    root: &TrustedRoot,
    query: &'a Query,
    k: usize,
) -> Result<Search<'a>, String> {
    let certificate = TopKCertificate::prove(pack, &query.vector, k)?;
    let written = serde_json::to_vec(&certificate).map_err(|error| error.to_string())?;
    let certificate = TopKCertificate::from_json(&written)?;
    verify_certificate(&certificate, root, &query.vector, k).map_err(joined)?;
    if certificate.claim != Claim::exact(pack, &query.vector, k)? {
        return Err(format!("{}: not the result of the full search", query.id));
    }
    let mut leaves = Leaves::default();
    leaves.count(&certificate.proof);
    let hits = &certificate.claim.hits;
    Ok(Search {
        query: &query.id,
        bytes: written.len(),
        hits: hits.len(),
        leaves,
        expected_found: hits.iter().any(|hit| hit.id == query.expected),
    })
}

/// `search` for every query, shared out over the machine's CPUs, in the queries' order.
fn search_all<'a>(
    pack: &Pack,
    root: &TrustedRoot,
    queries: &[&'a Query],
    k: usize,
) -> Result<Vec<Search<'a>>, String> {
    let threads = std::thread::available_parallelism().map_or(1, |threads| threads.get());
    std::thread::scope(|scope| {
        let workers: Vec<_> = queries
            .chunks(queries.len().div_ceil(threads))
            .map(|share| {
                scope.spawn(move || {
                    let results = share.iter().map(|query| search(pack, root, query, k));
                    results.collect::<Result<Vec<_>, _>>()
                })
            })
            .collect();
        let mut all = Vec::new();
        for worker in workers {
            all.extend(worker.join().expect("a search panicked")?);
        }
        Ok(all)
    })
}

/// Make and check a certificate for every query and `k`, and add a line for each.
fn measure_sizes(
    name: &str,
    pack: &Pack,
    queries: &[&Query],
    json_bytes: usize,
    lines: &mut String,
) -> Result<Value, Box<dyn Error>> {
    let root = TrustedRoot::new(pack.header().pack_root());
    let packed_bytes = serde_json::to_vec(&PackedPack::new(pack))?.len();
    let mut by_k = Vec::new();
    for k in TOP_K {
        let searches = search_all(pack, &root, queries, k)?;
        for search in &searches {
            let line = json!({
                "pack": name, "entries": pack.entries.len(), "query": search.query, "k": k,
                "certificate_bytes": search.bytes,
                "single_entries": search.leaves.single_entries,
                "pruned_subtrees": search.leaves.pruned_subtrees,
                "pruned_entries": search.leaves.pruned_entries,
                "expected_found": search.expected_found,
            });
            lines.push_str(&format!("{line}\n"));
        }
        let of =
            |value: fn(&Search) -> usize| spread(&searches.iter().map(value).collect::<Vec<_>>());
        by_k.push(json!({
            "k": k,
            "certificate_bytes": of(|s| s.bytes),
            "pruned_entries": of(|s| s.leaves.pruned_entries),
            "vectors_held": of(|s| s.hits + s.leaves.single_entries + 2 * s.leaves.pruned_subtrees),
            "queries_that_found_their_entry": searches.iter().filter(|s| s.expected_found).count(),
        }));
    }
    Ok(json!({
        "pack": name,
        "entries": pack.entries.len(),
        "queries": queries.len(),
        "pack_root": root.to_hex(),
        "pack_file_bytes": json_bytes,
        "packed_form_bytes": packed_bytes,
        "results": by_k,
    }))
}

/// Times for one pack in milliseconds, medians over the queries where there are any.
fn measure_times(
    name: &str,
    raw: &[RawEntry],
    pack: &Pack,
    pack_file: &[u8],
    queries: &[&Query],
) -> Result<Value, Box<dyn Error>> {
    let root = TrustedRoot::new(pack.header().pack_root());
    let packed_file = serde_json::to_vec(&PackedPack::new(pack))?;
    let (built, build) = time(|| build_pack(model(), CHUNKING.into(), raw.to_vec()));
    built?;
    let mut times: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for query in queries {
        let query = query.vector.as_slice();
        let (certificate, certify) = time(|| {
            let certificate = TopKCertificate::prove(pack, query, TIMED_K)?;
            serde_json::to_vec(&certificate).map_err(|error| error.to_string())
        });
        let certificate = certificate?;
        let (checked, verify) = time(|| {
            let certificate = TopKCertificate::from_json(&certificate).map_err(|e| vec![e])?;
            verify_certificate(&certificate, &root, query, TIMED_K)
        });
        checked.map_err(joined)?;
        let (claim, search) = time(|| Claim::exact(pack, query, TIMED_K));
        let claim = claim?;
        let (checked, full) = time(|| {
            let pack: Pack =
                serde_json::from_slice(pack_file).map_err(|error| vec![error.to_string()])?;
            verify_claimed_retrieval(&pack, &root, query, TIMED_K, &claim)
        });
        checked.map_err(joined)?;
        let (same, packed) = time(|| -> Result<bool, String> {
            let packed: PackedPack =
                serde_json::from_slice(&packed_file).map_err(|error| error.to_string())?;
            let pack = packed.unpack()?;
            Ok(pack.header().pack_root() == *root.as_bytes()
                && Claim::exact(&pack, query, TIMED_K)? == claim)
        });
        if !same? {
            return Err("the packed form gives another result".into());
        }
        for (what, milliseconds) in [
            ("certify", certify),
            ("verify_certificate", verify),
            ("check_with_pack_file", full),
            ("check_with_packed_form", packed),
            ("search_in_a_checked_pack", search),
        ] {
            times.entry(what).or_default().push(milliseconds);
        }
    }
    let rounded = |value: f64| (value * 10.0).round() / 10.0;
    let times: BTreeMap<_, _> = times
        .iter()
        .map(|(what, values)| (*what, rounded(median(values))))
        .collect();
    Ok(json!({
        "pack": name, "entries": pack.entries.len(), "k": TIMED_K,
        "build": rounded(build), "per_query": times,
    }))
}

/// One hash of every vector, which differs if any number in any of them does.
fn vectors_sha256(vectors: &BTreeMap<String, Vec<i32>>) -> String {
    let mut bytes = Vec::new();
    for (id, vector) in vectors {
        bytes.extend_from_slice(format!("{id}\n").as_bytes());
        bytes.extend(vector.iter().flat_map(|number| number.to_le_bytes()));
    }
    hex(&sha256(&bytes))
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [texts, queries, vectors, dotproof, out] = args.as_slice() else {
        return Err("expected TEXTS QUERIES VECTORS DOTPROOF_COMMIT OUT_DIR".into());
    };
    let out = Path::new(out);
    fs::create_dir_all(out)?;
    let (texts, query_lines, vector_lines) = (read(texts)?, read(queries)?, read(vectors)?);

    let mut vectors = BTreeMap::new();
    for line in read_lines::<VectorLine>(&vector_lines)? {
        vectors.insert(line.id, decode_vector_base64(&line.vector)?);
    }
    let mut queries = Vec::new();
    for line in read_lines::<QueryLine>(&query_lines)? {
        let vector = vectors
            .get(&line.id)
            .ok_or_else(|| format!("no vector for {}", line.id))?;
        queries.push(Query {
            vector: vector.clone(),
            id: line.id,
            expected: line.expected,
        });
    }
    let entry_vectors: String = vector_lines
        .lines()
        .filter(|line| !line.contains("\"id\":\"query/"))
        .flat_map(|line| [line, "\n"])
        .collect();
    let mut entries = entries_from_dotproof(&entry_vectors, &texts)?;
    // The smaller packs take entries in an order that has nothing to do with their contents.
    entries.sort_by_key(|entry| sha256(entry.id.as_bytes()));

    let (mut sizes, mut timings, mut searches) = (Vec::new(), Vec::new(), String::new());
    for (name, subjects) in PACKS {
        let queries: Vec<&Query> = queries
            .iter()
            .filter(|query| subjects.iter().any(|s| query.expected.starts_with(s)))
            .collect();
        for per_subject in SMALLER.into_iter().chain([usize::MAX]) {
            let of_subject = |subject: &&str| {
                let subject = subject.to_string();
                let matching = entries.iter().filter(move |e| e.id.starts_with(&subject));
                matching.take(per_subject).cloned()
            };
            let raw: Vec<RawEntry> = subjects.iter().flat_map(of_subject).collect();
            let pack = build_pack(model(), CHUNKING.into(), raw.clone())?;
            let path = out.join("pack.json");
            save_pack(&pack, &path)?;
            let file = fs::read(&path)?;
            fs::remove_file(&path)?;
            sizes.push(measure_sizes(
                name,
                &pack,
                &queries,
                file.len(),
                &mut searches,
            )?);
            if per_subject == usize::MAX {
                timings.push(measure_times(name, &raw, &pack, &file, &queries)?);
            }
            println!("{name}: {} entries done", pack.entries.len());
        }
    }
    let sizes = json!({
        "dotproof_commit": dotproof,
        "texts_sha256": hex(&sha256(texts.as_bytes())),
        "queries_sha256": hex(&sha256(query_lines.as_bytes())),
        "vectors_sha256": vectors_sha256(&vectors),
        "packs": sizes,
    });
    fs::write(
        out.join("sizes.json"),
        serde_json::to_string_pretty(&sizes)? + "\n",
    )?;
    fs::write(
        out.join("timings.json"),
        serde_json::to_string_pretty(&timings)? + "\n",
    )?;
    fs::write(out.join("searches.jsonl"), searches)?;
    Ok(())
}
