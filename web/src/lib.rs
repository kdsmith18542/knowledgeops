//! The checks of `kops-pack` for a browser page.
//!
//! The page fills numbered inputs with the bytes of files and fields, runs
//! [`check`] and reads a JSON report. Every decision is made by the functions of
//! `knowledgeops_pack` that the command line uses. This crate only passes their
//! answers on.
//!
//! The exported functions use no unsafe code. The page writes an input through
//! the pointer that [`input`] returns, before it calls any other function.

use knowledgeops_pack::certificate::{verify_certificate, ProofNode, TopKCertificate};
use knowledgeops_pack::pack::{verify_pack, ModelBinding, Pack, TrustedRoot};
use knowledgeops_pack::recompute::Query;
use knowledgeops_pack::retrieval::{verify_claimed_retrieval, Claim};
use knowledgeops_pack::signing::{PackSignature, PublicKey};
use serde::Serialize;
use std::cell::RefCell;
use std::collections::HashMap;

/// How much of a report the page shows. A hostile file must not fill it.
const SHOWN_ERRORS: usize = 20;
const SHOWN_HITS: usize = 50;
const SHOWN_CHARS: usize = 1_000;

/// The inputs, by number. `web/worker.js` has the same order.
#[derive(Default)]
struct Inputs([Option<Vec<u8>>; 8]);

const PACK: usize = 0;
const CERTIFICATE: usize = 1;
const CLAIM: usize = 2;
const QUERY: usize = 3;
const K: usize = 4;
const ROOT: usize = 5;
const SIGNATURE: usize = 6;
const PUBLIC_KEY: usize = 7;

const NAMES: [&str; 8] = [
    "pack",
    "certificate",
    "search result",
    "query",
    "number of results",
    "pack root",
    "signature",
    "public key",
];

impl Inputs {
    /// Take an input, which frees its bytes once they are parsed.
    fn take(&mut self, number: usize) -> Result<Vec<u8>, Vec<String>> {
        self.0[number]
            .take()
            .ok_or_else(|| vec![format!("missing {}", NAMES[number])])
    }

    fn text(&mut self, number: usize) -> Result<String, Vec<String>> {
        String::from_utf8(self.take(number)?)
            .map_err(|_| vec![format!("{} is not valid text", NAMES[number])])
    }
}

/// What the page shows. `ok` is true only if the whole check passed.
#[derive(Serialize, Debug, PartialEq)]
struct Report {
    ok: bool,
    errors: Vec<String>,
    errors_left_out: usize,
    facts: Option<Facts>,
}

/// Facts under the trusted root, given only when the check passed.
#[derive(Serialize, Debug, PartialEq)]
struct Facts {
    pack_root: String,
    key_id: Option<String>,
    entries: usize,
    model: String,
    model_weights_sha256: String,
    search: Option<SearchFacts>,
}

#[derive(Serialize, Debug, PartialEq)]
struct SearchFacts {
    hits: Vec<Hit>,
    hits_left_out: usize,
    ties_beyond_k: usize,
}

#[derive(Serialize, Debug, PartialEq)]
struct Hit {
    id: String,
    source: String,
    text: String,
}

struct Trust {
    root: TrustedRoot,
    key_id: Option<String>,
}

/// The trusted root, entered or taken from a signature that the public key
/// accepts. There is no check without one of the two.
fn trust(inputs: &mut Inputs) -> Result<Trust, Vec<String>> {
    let given = [ROOT, SIGNATURE, PUBLIC_KEY].map(|number| inputs.0[number].is_some());
    match given {
        [true, false, false] => Ok(Trust {
            root: TrustedRoot::parse(&inputs.text(ROOT)?).map_err(|e| vec![e])?,
            key_id: None,
        }),
        [false, true, true] => {
            let key = PublicKey::from_json(&inputs.take(PUBLIC_KEY)?)
                .map_err(|e| vec![format!("public key: {e}")])?;
            let root = PackSignature::from_json(&inputs.take(SIGNATURE)?)
                .and_then(|signature| signature.verify(&key))
                .map_err(|e| vec![format!("signature: {e}")])?;
            Ok(Trust {
                root,
                key_id: Some(key.id_hex()),
            })
        }
        _ => Err(vec![
            "give either the pack root, or the signature and the public key".into(),
        ]),
    }
}

fn clip(text: &str) -> String {
    let more = text.chars().count().saturating_sub(SHOWN_CHARS);
    if more == 0 {
        return text.to_owned();
    }
    let start: String = text.chars().take(SHOWN_CHARS).collect();
    format!("{start}… [{more} more characters]")
}

fn facts(trust: Trust, entries: usize, model: &ModelBinding) -> Facts {
    Facts {
        pack_root: trust.root.to_hex(),
        key_id: trust.key_id,
        entries,
        model: clip(&model.name),
        model_weights_sha256: model.weights_sha256.clone(),
        search: None,
    }
}

/// The hits of a claim that passed, with their texts.
fn search_facts(claim: &Claim, texts: &HashMap<&str, &str>) -> SearchFacts {
    let hits = claim.hits.iter().take(SHOWN_HITS).map(|hit| Hit {
        id: clip(&hit.id),
        source: clip(&hit.source),
        text: clip(texts.get(hit.id.as_str()).copied().unwrap_or_default()),
    });
    SearchFacts {
        hits: hits.collect(),
        hits_left_out: claim.hits.len().saturating_sub(SHOWN_HITS),
        ties_beyond_k: claim.ties_beyond_k,
    }
}

fn read_pack(inputs: &mut Inputs) -> Result<Pack, Vec<String>> {
    Pack::from_json(&inputs.take(PACK)?).map_err(|e| vec![e])
}

fn read_search(inputs: &mut Inputs) -> Result<(Vec<i32>, usize), Vec<String>> {
    let query = Query::from_json(&inputs.take(QUERY)?).map_err(|e| vec![e])?;
    let k = inputs.text(K)?.parse().map_err(|_| {
        vec!["the number of results must be a whole number in the usual range".to_string()]
    })?;
    Ok((query.vector, k))
}

/// `kops-pack verify`.
fn check_pack(inputs: &mut Inputs) -> Result<Facts, Vec<String>> {
    let trust = trust(inputs)?;
    let pack = read_pack(inputs)?;
    verify_pack(&pack, &trust.root)?;
    Ok(facts(trust, pack.entries.len(), &pack.model))
}

/// `kops-pack verify-certificate`.
fn check_certificate(inputs: &mut Inputs) -> Result<Facts, Vec<String>> {
    fn texts<'a>(node: &'a ProofNode, found: &mut HashMap<&'a str, &'a str>) {
        match node {
            ProofNode::Branch(left, right) => {
                texts(left, found);
                texts(right, found);
            }
            ProofNode::Hit(hit) => {
                found.insert(&hit.id, &hit.text);
            }
            ProofNode::Entry(_) | ProofNode::Pruned(_) => {}
        }
    }
    let trust = trust(inputs)?;
    let certificate =
        TopKCertificate::from_json(&inputs.take(CERTIFICATE)?).map_err(|e| vec![e])?;
    let (query, k) = read_search(inputs)?;
    verify_certificate(&certificate, &trust.root, &query, k)?;
    let mut found = HashMap::new();
    texts(&certificate.proof, &mut found);
    let header = &certificate.header;
    let mut facts = facts(trust, header.roots.entry_count, &header.model);
    facts.search = Some(search_facts(&certificate.claim, &found));
    Ok(facts)
}

/// `kops-pack verify-retrieval`.
fn check_result(inputs: &mut Inputs) -> Result<Facts, Vec<String>> {
    let trust = trust(inputs)?;
    let pack = read_pack(inputs)?;
    let (query, k) = read_search(inputs)?;
    let claim = Claim::from_json(&inputs.take(CLAIM)?).map_err(|e| vec![e])?;
    verify_claimed_retrieval(&pack, &trust.root, &query, k, &claim)?;
    let texts = pack
        .entries
        .iter()
        .map(|entry| (entry.id.as_str(), entry.text.as_str()))
        .collect();
    let mut facts = facts(trust, pack.entries.len(), &pack.model);
    facts.search = Some(search_facts(&claim, &texts));
    Ok(facts)
}

fn run(kind: usize, mut inputs: Inputs) -> Report {
    let result = match kind {
        0 => check_pack(&mut inputs),
        1 => check_certificate(&mut inputs),
        2 => check_result(&mut inputs),
        _ => Err(vec!["unknown check".into()]),
    };
    match result {
        Ok(facts) => Report {
            ok: true,
            errors: Vec::new(),
            errors_left_out: 0,
            facts: Some(facts),
        },
        Err(errors) => Report {
            ok: false,
            errors: errors.iter().take(SHOWN_ERRORS).map(|e| clip(e)).collect(),
            errors_left_out: errors.len().saturating_sub(SHOWN_ERRORS),
            facts: None,
        },
    }
}

thread_local! {
    static INPUTS: RefCell<Inputs> = RefCell::default();
    static REPORT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Make room for `length` bytes of an input and return where to write them.
#[no_mangle]
pub extern "C" fn input(number: usize, length: usize) -> *mut u8 {
    INPUTS.with_borrow_mut(|inputs| inputs.0[number].insert(vec![0; length]).as_mut_ptr())
}

/// Check a pack (0), a certificate (1) or a search result with its pack (2), and
/// return the length of the report. The inputs are used up.
#[no_mangle]
pub extern "C" fn check(kind: usize) -> usize {
    let report = run(kind, INPUTS.take());
    let report = serde_json::to_vec(&report).expect("a report is plain data");
    let length = report.len();
    REPORT.set(report);
    length
}

/// Where the report of the last [`check`] starts, as UTF-8 JSON.
#[no_mangle]
pub extern "C" fn report() -> *const u8 {
    REPORT.with_borrow(|report| report.as_ptr())
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE_ROOT: &[u8] = b"08918b652c9f1d5f7b858264c51d7f5900a663a4c388bf72c9e366210f4f577d";
    const EXAMPLE_PACK: &[u8] = include_bytes!("../../examples/quiltmesh-pack.json");
    const EXAMPLE_QUERY: &[u8] = include_bytes!("../../examples/quiltmesh-query.json");
    const EXAMPLE_CLAIM: &[u8] = include_bytes!("../../examples/quiltmesh-claimed.json");
    const EXAMPLE_SIGNATURE: &[u8] =
        include_bytes!("../../tests/fixtures/test-only-signature.json");
    const EXAMPLE_KEY: &[u8] = include_bytes!("../../tests/fixtures/test-only-public-key.json");

    fn report(kind: usize, given: &[(usize, &[u8])]) -> Report {
        let mut inputs = Inputs::default();
        for (number, bytes) in given {
            inputs.0[*number] = Some(bytes.to_vec());
        }
        run(kind, inputs)
    }

    #[test]
    fn nothing_passes_without_a_root_or_a_signature_with_its_key() {
        let pack = (PACK, EXAMPLE_PACK);
        let root = (ROOT, EXAMPLE_ROOT);
        let signature = (SIGNATURE, EXAMPLE_SIGNATURE);
        let key = (PUBLIC_KEY, EXAMPLE_KEY);
        assert!(report(0, &[pack, root]).ok);
        assert!(report(0, &[pack, signature, key]).ok);
        for given in [
            &[pack][..],
            &[pack, signature],
            &[pack, key],
            &[pack, root, signature],
            &[pack, (ROOT, b"")],
            &[root],
        ] {
            let report = report(0, given);
            assert!(!report.ok && report.facts.is_none() && !report.errors.is_empty());
        }
        assert!(!report(3, &[pack, root]).ok);
    }

    #[test]
    fn a_search_result_is_shown_with_the_texts_of_its_pack() {
        let given = [
            (PACK, EXAMPLE_PACK),
            (ROOT, EXAMPLE_ROOT),
            (QUERY, EXAMPLE_QUERY),
            (CLAIM, EXAMPLE_CLAIM),
        ];
        let passed = report(2, &[&given[..], &[(K, b"3")]].concat());
        let pack = Pack::from_json(EXAMPLE_PACK).unwrap();
        let hits = passed.facts.unwrap().search.unwrap().hits;
        assert_eq!(hits.len(), 3);
        for hit in hits {
            let entry = pack.entries.iter().find(|e| e.id == hit.id).unwrap();
            assert_eq!(
                (entry.source.as_str(), entry.text.as_str()),
                (&*hit.source, &*hit.text)
            );
        }
        for k in [&b"2"[..], b"", b"-3", b"3.0", b"\xff"] {
            assert!(!report(2, &[&given[..], &[(K, k)]].concat()).ok);
        }
    }

    #[test]
    fn a_report_is_bounded() {
        let long = "é".repeat(SHOWN_CHARS + 7);
        assert!(clip(&long).ends_with("é… [7 more characters]"));
        assert_eq!(clip(&long[14..]), long[14..]);
        let mut pack = Pack::from_json(EXAMPLE_PACK).unwrap();
        let entry = pack.entries[0].clone();
        pack.entries = vec![entry; 60];
        let report = report(
            0,
            &[
                (PACK, &serde_json::to_vec(&pack).unwrap()),
                (ROOT, EXAMPLE_ROOT),
            ],
        );
        assert_eq!(report.errors.len(), SHOWN_ERRORS);
        assert!(report.errors_left_out > 30);
    }
}
