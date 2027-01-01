//! Audits that recompute embeddings.
//!
//! No test here runs the model. Most use a stand-in, `embed`, that maps a text to
//! a fixed vector. Tests of the QuiltMesh pack answer with the vectors stored in
//! that pack, which have the hashes that DotProof printed for them.

use base64::Engine;
use knowledgeops_pack::merkle::{hash_domain, hex, sha256};
use knowledgeops_pack::pack::{build_pack, ModelBinding, Pack, RawEntry, TrustedRoot};
use knowledgeops_pack::recompute::{
    finish, fresh_seed, pick_random, start, Challenge, Query, QueryCheck, RecomputeReport, Search,
    SeedSource, Verdict, DOTPROOF_CONFIG_SHA256, DOTPROOF_MAX_TOKENS, DOTPROOF_TOKENIZER_SHA256,
    DOTPROOF_WEIGHTS_SHA256,
};
use knowledgeops_pack::retrieval::{exact_top_k_with_ties, ClaimedHit};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SEED: [u8; 32] = [7; 32];
const QUILTMESH_ROOT: &str = "5d89a92ab8a142e0ab926fff72c1678ba84f07f50aba8de7e80285b9169633c5";
const QUILTMESH_PACK: &str = "examples/quiltmesh-pack.json";
const QUILTMESH_QUERY: &str = "examples/quiltmesh-query.json";
const QUILTMESH_CLAIMED: &str = "examples/quiltmesh-claimed.json";

/// SHA-256 of each QuiltMesh vector as little-endian int32, printed by
/// `DotProof.Embed` at DotProof commit 6395366 in `.github/workflows/recompute.yml`.
const DOTPROOF_VECTOR_SHA256: [(&str, &str); 4] = [
    (
        "qm-embed-1",
        "4af13d6c36cd916994972473bb6b81a4a74982d31b1b8bb2a21465332dbedc45",
    ),
    (
        "qm-license-1",
        "83494f5c9426f09a749fb5243caa2b540ff873e658a02564fd367a1f5ba9c42c",
    ),
    (
        "qm-readme-1",
        "4d9465dfdb9e858cb216091b23c2dab75f63e33dbba9903559683ef2c23b2ce6",
    ),
    (
        "qm-shared-1",
        "7cee56aaf97fe7e08304fb7b09bb5d73aa23283f6311d1564e5f31232b61dfa4",
    ),
];

/// Stand-in for the model: 1,024 integers that depend on every byte of the text.
fn embed(text: &str) -> Vec<i32> {
    (0..128u32)
        .flat_map(|block| {
            let hash = hash_domain("test-embedding", &[text.as_bytes(), &block.to_le_bytes()]);
            (0..8).map(move |i| i32::from_le_bytes(hash[4 * i..4 * i + 4].try_into().unwrap()) >> 8)
        })
        .collect()
}

fn model() -> ModelBinding {
    ModelBinding {
        name: "Qwen3-Embedding-0.6B".into(),
        weights_sha256: DOTPROOF_WEIGHTS_SHA256.into(),
        config_sha256: DOTPROOF_CONFIG_SHA256.into(),
        tokenizer_sha256: DOTPROOF_TOKENIZER_SHA256.into(),
        arithmetic: "dotproof-int/3".into(),
        activation_bits: 16,
        dimension: 1024,
    }
}

fn honest_entries(n: usize) -> Vec<RawEntry> {
    (0..n)
        .map(|i| {
            let text = format!("passage {i}");
            RawEntry {
                id: format!("e{i:02}"),
                source: "test".into(),
                vector: embed(&text),
                text,
            }
        })
        .collect()
}

/// A pack published with these entries, whatever their vectors are.
fn publish(entries: Vec<RawEntry>) -> (Pack, TrustedRoot) {
    let pack = build_pack(model(), "test".into(), entries).unwrap();
    let root = TrustedRoot::new(pack.header().pack_root());
    (pack, root)
}

fn line(id: &str, vector: &[i32]) -> String {
    let bytes: Vec<u8> = vector.iter().flat_map(|v| v.to_le_bytes()).collect();
    let vector = base64::engine::general_purpose::STANDARD.encode(bytes);
    serde_json::json!({ "id": id, "tokens": [1, 2], "vector": vector }).to_string() + "\n"
}

/// Run the stand-in model on an exchange file.
fn answer(texts: &str) -> String {
    texts
        .lines()
        .map(|l| {
            let value: serde_json::Value = serde_json::from_str(l).unwrap();
            line(
                value["id"].as_str().unwrap(),
                &embed(value["text"].as_str().unwrap()),
            )
        })
        .collect()
}

fn audit_all(pack: &Pack, root: &TrustedRoot) -> RecomputeReport {
    let challenge = start(pack, root, None, usize::MAX, SEED, SeedSource::System).unwrap();
    let texts = challenge.texts_jsonl(pack, root, None).unwrap();
    finish(pack, root, &challenge, None, None, &answer(&texts)).unwrap()
}

fn query() -> Query {
    let text = "what is in passage 3?";
    Query {
        vector: embed(text),
        text: Some(text.into()),
    }
}

fn claim(pack: &Pack, query: &Query, k: usize) -> Vec<ClaimedHit> {
    exact_top_k_with_ties(pack, &query.vector, k)
        .unwrap()
        .0
        .into_iter()
        .map(|hit| ClaimedHit {
            id: hit.id,
            score: Some(hit.score),
        })
        .collect()
}

fn audit_search(pack: &Pack, root: &TrustedRoot, query: &Query, samples: usize) -> RecomputeReport {
    let search = Search {
        query,
        k: 3,
        boundary: 2,
    };
    let challenge = start(pack, root, Some(search), samples, SEED, SeedSource::System).unwrap();
    let texts = challenge.texts_jsonl(pack, root, Some(query)).unwrap();
    let claimed = claim(pack, query, 3);
    let answers = answer(&texts);
    finish(
        pack,
        root,
        &challenge,
        Some(query),
        Some(&claimed),
        &answers,
    )
    .unwrap()
}

#[test]
fn honest_pack_passes() {
    let (pack, root) = publish(honest_entries(12));
    let report = audit_all(&pack, &root);
    assert_eq!(report.verdict, Verdict::Passed);
    assert_eq!((report.picked, report.equal), (12, 12));
    assert_eq!(report.query, QueryCheck::NoSearch);
    assert_eq!(report.random_part.chance_to_catch_one_bad_entry, Some(1.0));

    let query = query();
    let report = audit_search(&pack, &root, &query, 2);
    assert_eq!(report.verdict, Verdict::Passed, "{:?}", report.errors);
    assert_eq!((report.returned.len(), report.boundary.len()), (3, 2));
    assert_eq!((report.picked, report.equal), (7, 7));
    assert_eq!(report.query, QueryCheck::Equal);
    assert_eq!(report.claimed_matches_exact_top_k, Some(true));
    assert_eq!(report.random_part.population, 7);
    assert_eq!(
        report.random_part.chance_to_catch_one_bad_entry,
        Some(2.0 / 7.0)
    );
}

#[test]
fn wrong_vector_in_a_published_pack_fails() {
    // A vector copied from another entry, and one that is off by a single unit.
    let edits: [fn(&mut [RawEntry]); 2] = [
        |entries| entries[4].vector = entries[9].vector.clone(),
        |entries| entries[4].vector[500] += 1,
    ];
    for edit in edits {
        let mut entries = honest_entries(12);
        edit(&mut entries);
        let (pack, root) = publish(entries);
        let report = audit_all(&pack, &root);
        assert_eq!(report.verdict, Verdict::Failed);
        assert_eq!(report.different, ["e04"]);
        assert_eq!(report.equal, 11);
    }
}

#[test]
fn text_changed_after_embedding_fails() {
    let mut entries = honest_entries(12);
    entries[4].text.push('!');
    let (pack, root) = publish(entries);
    let report = audit_all(&pack, &root);
    assert_eq!(report.verdict, Verdict::Failed);
    assert_eq!(report.different, ["e04"]);
}

#[test]
fn hijacked_result_fails_without_random_picks() {
    let query = query();
    let mut entries = honest_entries(40);
    entries[20].vector = query.vector.clone();
    let (pack, root) = publish(entries);
    let report = audit_search(&pack, &root, &query, 0);
    assert_eq!(report.returned[0], "e20");
    assert_eq!(report.claimed_matches_exact_top_k, Some(true));
    assert_eq!(report.verdict, Verdict::Failed);
    assert_eq!(report.different, ["e20"]);
}

#[test]
fn buried_entry_is_found_only_by_a_random_pick() {
    // e20 should rank first, but its stored vector points the other way.
    let query = query();
    let mut entries = honest_entries(40);
    entries[20].text = query.text.clone().unwrap();
    entries[20].vector = query.vector.iter().map(|x| -x).collect();
    let (pack, root) = publish(entries);
    let report = audit_search(&pack, &root, &query, 0);
    assert_eq!(report.verdict, Verdict::Passed);
    assert_eq!(report.random_part.chance_to_catch_one_bad_entry, Some(0.0));
    let report = audit_search(&pack, &root, &query, 35);
    assert_eq!(report.verdict, Verdict::Failed);
    assert_eq!(report.different, ["e20"]);
}

#[test]
fn query_vector_is_checked_when_its_text_is_known() {
    let (pack, root) = publish(honest_entries(12));
    let mut wrong = query();
    wrong.vector[0] += 1;
    let report = audit_search(&pack, &root, &wrong, 1);
    assert_eq!(report.query, QueryCheck::Different);
    assert_eq!(report.verdict, Verdict::Failed);

    wrong.text = None;
    let report = audit_search(&pack, &root, &wrong, 1);
    assert_eq!(report.query, QueryCheck::NotRecomputed);
    assert_eq!(report.verdict, Verdict::Passed);
}

#[test]
fn wrong_search_result_fails() {
    let (pack, root) = publish(honest_entries(12));
    let query = query();
    let search = Search {
        query: &query,
        k: 3,
        boundary: 2,
    };
    let challenge = start(&pack, &root, Some(search), 1, SEED, SeedSource::System).unwrap();
    let texts = challenge.texts_jsonl(&pack, &root, Some(&query)).unwrap();
    let mut claimed = claim(&pack, &query, 3);
    claimed.swap(0, 2);
    let report = finish(
        &pack,
        &root,
        &challenge,
        Some(&query),
        Some(&claimed),
        &answer(&texts),
    )
    .unwrap();
    assert_eq!(report.claimed_matches_exact_top_k, Some(false));
    assert_eq!(report.verdict, Verdict::Failed);

    for (q, c) in [(Some(&query), None), (None, Some(claimed.as_slice()))] {
        finish(&pack, &root, &challenge, q, c, &answer(&texts)).unwrap_err();
    }
    let mut other = query.clone();
    other.vector[1] += 1;
    let error = finish(&pack, &root, &challenge, Some(&other), Some(&claimed), "").unwrap_err();
    assert!(error.contains("another query"), "{error}");
}

#[test]
fn packs_that_name_another_model_are_refused() {
    let changes: [fn(&mut ModelBinding); 5] = [
        |m| m.weights_sha256 = "0".repeat(64),
        |m| m.config_sha256 = "unspecified".into(),
        |m| m.tokenizer_sha256 = "1".repeat(64),
        |m| m.arithmetic = "dotproof-int/2".into(),
        |m| m.activation_bits = 8,
    ];
    let (honest, honest_root) = publish(honest_entries(3));
    let challenge = start(&honest, &honest_root, None, 3, SEED, SeedSource::System).unwrap();
    for change in changes {
        let mut model = model();
        change(&mut model);
        let pack = build_pack(model, "test".into(), honest_entries(3)).unwrap();
        let root = TrustedRoot::new(pack.header().pack_root());
        let error = start(&pack, &root, None, 3, SEED, SeedSource::System).unwrap_err();
        assert!(error.contains("cannot be recomputed"), "{error}");
        finish(&pack, &root, &challenge, None, None, "").unwrap_err();
    }
}

#[test]
fn anything_but_one_answer_per_pick_is_not_a_pass() {
    let (pack, root) = publish(honest_entries(12));
    let challenge = start(&pack, &root, None, 4, SEED, SeedSource::System).unwrap();
    let texts = challenge.texts_jsonl(&pack, &root, None).unwrap();
    let answers = answer(&texts);
    let check = |answers: &str| finish(&pack, &root, &challenge, None, None, answers);
    assert_eq!(check(&answers).unwrap().verdict, Verdict::Passed);

    let lines: Vec<&str> = answers.lines().collect();
    let empty = check("").unwrap();
    assert_eq!(empty.verdict, Verdict::Incomplete);
    assert_eq!((empty.equal, empty.unanswered.len()), (0, 4));
    assert_eq!(empty.random_part.chance_to_catch_one_bad_entry, None);
    let missing = check(&lines[1..].join("\n")).unwrap();
    assert_eq!(missing.verdict, Verdict::Incomplete);
    assert_eq!((missing.equal, missing.unanswered.len()), (3, 1));
    let repeated = check(&format!("{answers}{}", lines[0])).unwrap();
    assert_eq!(repeated.verdict, Verdict::Incomplete);
    let extra = check(&(answers.clone() + &line("other", &embed("x")))).unwrap();
    assert_eq!(extra.verdict, Verdict::Incomplete);

    // A difference counts even if the rest is missing, and an earlier wrong
    // answer is not replaced by a later right one.
    let id = |l: &str| {
        serde_json::from_str::<serde_json::Value>(l).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let wrong = line(&id(lines[0]), &embed("x"));
    assert_eq!(check(&wrong).unwrap().verdict, Verdict::Failed);
    let replaced = check(&(wrong + &answers)).unwrap();
    assert_eq!(replaced.verdict, Verdict::Failed);
    // Two right vectors under each other's ids.
    let swapped = answers
        .replace(&id(lines[0]), "A")
        .replace(&id(lines[1]), &id(lines[0]))
        .replace("\"A\"", &format!("\"{}\"", id(lines[1])));
    assert_eq!(check(&swapped).unwrap().different.len(), 2);

    for broken in [
        line(&id(lines[0]), &[]),
        "{}".into(),
        "{\"id\":".into(),
        answers.replacen("\"vector\":\"", "\"vector\":\"?", 1),
    ] {
        check(&broken).unwrap_err();
    }

    // The same picks under another challenge have other ids.
    let other = start(&pack, &root, None, 12, SEED, SeedSource::System).unwrap();
    let other = answer(&other.texts_jsonl(&pack, &root, None).unwrap());
    assert_eq!(check(&other).unwrap().verdict, Verdict::Incomplete);
}

#[test]
fn challenge_is_bound_to_the_pack_and_picks_something() {
    let (pack, root) = publish(honest_entries(12));
    let (other, other_root) = publish(honest_entries(11));
    let challenge = start(&pack, &root, None, 4, SEED, SeedSource::System).unwrap();
    let error = finish(&other, &other_root, &challenge, None, None, "").unwrap_err();
    assert!(error.contains("pack root"), "{error}");
    start(&pack, &other_root, None, 4, SEED, SeedSource::System).unwrap_err();
    start(&pack, &root, None, 0, SEED, SeedSource::System).unwrap_err();

    let mut none = challenge.clone();
    none.samples = 0;
    finish(&pack, &root, &none, None, None, "").unwrap_err();

    let json = challenge.to_json();
    assert_eq!(Challenge::from_json(json.as_bytes()).unwrap(), challenge);
    for (from, to) in [
        ("challenge/1", "challenge/2"),
        ("\"samples\"", "\"sample\""),
        ("0707", "07"),
    ] {
        Challenge::from_json(json.replacen(from, to, 1).as_bytes()).unwrap_err();
    }
}

#[test]
fn texts_at_the_token_limit_are_listed() {
    let (pack, root) = publish(honest_entries(1));
    let challenge = start(&pack, &root, None, 1, SEED, SeedSource::System).unwrap();
    let answers = answer(&challenge.texts_jsonl(&pack, &root, None).unwrap());
    let tokens = format!("{:?}", vec![1; DOTPROOF_MAX_TOKENS]);
    let answers = answers.replace("[1,2]", &tokens);
    let report = finish(&pack, &root, &challenge, None, None, &answers).unwrap();
    assert_eq!(report.texts_at_token_limit, ["e00"]);
}

#[test]
fn picks_can_be_replayed_and_differ_between_seeds_and_packs() {
    let root = TrustedRoot::new([1; 32]);
    let all: Vec<usize> = (0..1000).collect();
    let picks = pick_random(&root, &SEED, &all, 20);
    // Computed separately with Python's hashlib from the definition in the design.
    assert_eq!(picks[..5], PICKS_FROM_PYTHON);
    assert_eq!(picks, pick_random(&root, &SEED, &all, 20));
    assert_ne!(picks, pick_random(&root, &[8; 32], &all, 20));
    let other = TrustedRoot::new([2; 32]);
    assert_ne!(picks, pick_random(&other, &SEED, &all, 20));
    assert_ne!(fresh_seed().unwrap(), fresh_seed().unwrap());
    assert_eq!(pick_random(&root, &SEED, &[3, 5], 9).len(), 2);
}

const PICKS_FROM_PYTHON: [usize; 5] = [743, 495, 823, 249, 246];

#[test]
fn reported_chance_matches_a_simulation() {
    // 25 candidates and 4 picks: each candidate is picked with chance 4/25.
    let root = TrustedRoot::new([1; 32]);
    let candidates: Vec<usize> = (5..30).collect();
    let rounds = 20_000u64;
    let mut counts = [0u32; 30];
    for round in 0..rounds {
        let mut seed = [0; 32];
        seed[..8].copy_from_slice(&round.to_le_bytes());
        for index in pick_random(&root, &seed, &candidates, 4) {
            counts[index] += 1;
        }
    }
    assert_eq!(counts[..5], [0; 5]);
    for count in &counts[5..] {
        let rate = f64::from(*count) / rounds as f64;
        // More than four standard deviations.
        assert!((rate - 0.16).abs() < 0.011, "rate={rate}");
    }
}

#[test]
fn supplied_seed_gives_no_chance() {
    let (pack, root) = publish(honest_entries(12));
    let challenge = start(&pack, &root, None, 4, SEED, SeedSource::Supplied).unwrap();
    let answers = answer(&challenge.texts_jsonl(&pack, &root, None).unwrap());
    let report = finish(&pack, &root, &challenge, None, None, &answers).unwrap();
    assert_eq!(report.verdict, Verdict::Passed);
    assert_eq!(report.random_part.chance_to_catch_one_bad_entry, None);
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kops-pack"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .args(["--root", QUILTMESH_ROOT, "--pack", QUILTMESH_PACK])
        .output()
        .unwrap()
}

fn fresh_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn quiltmesh_pack() -> Pack {
    serde_json::from_str(include_str!("../examples/quiltmesh-pack.json")).unwrap()
}

/// Answer with the vectors stored in the QuiltMesh pack.
fn answer_from_pack(texts: &str) -> String {
    let pack = quiltmesh_pack();
    texts
        .lines()
        .map(|l| {
            let value: serde_json::Value = serde_json::from_str(l).unwrap();
            let entry = pack.entries.iter().find(|e| value["text"] == e.text);
            line(value["id"].as_str().unwrap(), &entry.unwrap().vector)
        })
        .collect()
}

#[test]
fn quiltmesh_vectors_are_the_ones_dotproof_computed() {
    for (entry, (id, hash)) in quiltmesh_pack().entries.iter().zip(DOTPROOF_VECTOR_SHA256) {
        let bytes: Vec<u8> = entry.vector.iter().flat_map(|v| v.to_le_bytes()).collect();
        assert_eq!(
            (entry.id.as_str(), hex(&sha256(&bytes)).as_str()),
            (id, hash)
        );
    }
    assert_eq!(quiltmesh_pack().entries.len(), 4);
}

#[test]
fn swapped_quiltmesh_vector_fails() {
    let mut entries: Vec<RawEntry> = quiltmesh_pack()
        .entries
        .into_iter()
        .map(|e| RawEntry {
            id: e.id,
            source: e.source,
            text: e.text,
            vector: e.vector,
        })
        .collect();
    entries[1].vector = entries[2].vector.clone();
    let (pack, root) = publish(entries);
    let challenge = start(&pack, &root, None, 4, SEED, SeedSource::System).unwrap();
    let answers = answer_from_pack(&challenge.texts_jsonl(&pack, &root, None).unwrap());
    let report = finish(&pack, &root, &challenge, None, None, &answers).unwrap();
    assert_eq!(report.verdict, Verdict::Failed);
    assert_eq!(report.different, ["qm-license-1"]);
}

#[test]
fn commands_audit_a_search() {
    let dir = fresh_dir("audit-search");
    let out = dir.to_str().unwrap();
    let start = [
        "audit-start",
        "--samples",
        "1",
        "--out",
        out,
        "--query",
        QUILTMESH_QUERY,
        "--k",
        "2",
        "--boundary",
        "1",
    ];
    let output = run(&start);
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("not recomputed"));
    assert!(!run(&start).status.success(), "existing files are kept");

    let claimed = dir.join("claimed.json");
    let hits: serde_json::Value =
        serde_json::from_str(include_str!("../examples/quiltmesh-claimed.json")).unwrap();
    let top_two = serde_json::to_vec(&hits["hits"].as_array().unwrap()[..2]).unwrap();
    std::fs::write(&claimed, top_two).unwrap();
    let vectors = dir.join("vectors.jsonl");
    let answers = answer_from_pack(&std::fs::read_to_string(dir.join("texts.jsonl")).unwrap());
    let challenge = dir.join("challenge.json");
    let finish = |answers: &str, claimed: &str| {
        std::fs::write(&vectors, answers).unwrap();
        run(&[
            "audit-finish",
            "--challenge",
            challenge.to_str().unwrap(),
            "--vectors",
            vectors.to_str().unwrap(),
            "--query",
            QUILTMESH_QUERY,
            "--claimed",
            claimed,
        ])
    };
    let output = finish(&answers, claimed.to_str().unwrap());
    assert!(output.status.success(), "{output:?}");
    let report: RecomputeReport = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report.verdict, Verdict::Passed);
    assert_eq!((report.picked, report.random_part.population), (4, 1));

    let output = finish(&answers, QUILTMESH_CLAIMED);
    assert_eq!(output.status.code(), Some(1), "top 3 claimed for top 2");
    let first = answers.lines().next().unwrap();
    let output = finish(first, claimed.to_str().unwrap());
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("incomplete"));
}

#[test]
fn audit_commands_refuse_mistaken_options() {
    let dir = fresh_dir("audit-options");
    let out = dir.to_str().unwrap();
    let base = ["audit-start", "--samples", "1", "--out", out];
    for extra in [
        &["--qurey", QUILTMESH_QUERY][..],
        &["--samples", "2"],
        &["--query", QUILTMESH_QUERY],
        &["--k", "2"],
        &["--boundary", "2"],
        &["--seed", "7"],
    ] {
        let output = run(&[&base[..], extra].concat());
        assert!(!output.status.success(), "{extra:?}");
        assert!(!dir.exists(), "{extra:?}");
    }
}
