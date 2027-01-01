//! Compact exact top-k certificates, pruning bounds and the certificate CLI.

use knowledgeops_pack::certificate::{
    verify_certificate, ProofNode, TopKCertificate, CERTIFICATE_FORMAT,
};
use knowledgeops_pack::pack::{
    build_pack, check_consistency, ModelBinding, Pack, RawEntry, TrustedRoot,
};
use knowledgeops_pack::retrieval::{Claim, RANKING};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const QUILTMESH_ROOT: &str = "08918b652c9f1d5f7b858264c51d7f5900a663a4c388bf72c9e366210f4f577d";
const PACK: &str = "examples/quiltmesh-pack.json";
const QUERY: &str = "examples/quiltmesh-query.json";

fn model(dim: usize) -> ModelBinding {
    ModelBinding {
        name: "test-model".into(),
        weights_sha256: "11".repeat(32),
        config_sha256: "22".repeat(32),
        tokenizer_sha256: "33".repeat(32),
        arithmetic: "test-arith".into(),
        activation_bits: 16,
        dimension: dim,
    }
}

fn entry(id: &str, vector: &[i32]) -> RawEntry {
    RawEntry {
        id: id.into(),
        source: format!("docs/{id}.md"),
        text: format!("text for {id}"),
        vector: vector.to_vec(),
    }
}

fn pack_of(vectors: &[(&str, Vec<i32>)]) -> Pack {
    let dimension = vectors[0].1.len();
    let raw = vectors
        .iter()
        .map(|(id, vector)| entry(id, vector))
        .collect();
    build_pack(model(dimension), "test-chunks".into(), raw).unwrap()
}

fn root_of(pack: &Pack) -> TrustedRoot {
    TrustedRoot::new(pack.header().pack_root())
}

fn proof_counts(proof: &ProofNode) -> (usize, usize) {
    if !proof.opened {
        return (0, 1);
    }
    if proof.entry.is_some() {
        return (1, 0);
    }
    let (mut opened, mut pruned) = (0, 0);
    for child in [proof.left.as_deref(), proof.right.as_deref()]
        .into_iter()
        .flatten()
    {
        let (o, p) = proof_counts(child);
        opened += o;
        pruned += p;
    }
    (opened, pruned)
}

fn run(args: &[&str], dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kops-pack"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn fresh_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn certificate_round_trips_and_matches_the_exact_claim() {
    let pack = pack_of(&[
        ("a", vec![3, 1, 0]),
        ("b", vec![6, 2, 0]),
        ("c", vec![-1, 2, 1]),
        ("d", vec![0, -4, 1]),
        ("e", vec![1, 1, 9]),
    ]);
    let query = [5, 2, -1];
    let root = root_of(&pack);
    let certificate = TopKCertificate::prove(&pack, &query, 2).unwrap();
    assert_eq!(certificate.format, CERTIFICATE_FORMAT);
    assert_eq!(certificate.claim, Claim::exact(&pack, &query, 2).unwrap());
    verify_certificate(&certificate, &root, &query, 2).unwrap();

    let json = serde_json::to_vec(&certificate).unwrap();
    let parsed = TopKCertificate::from_json(&json).unwrap();
    assert_eq!(parsed, certificate);
    verify_certificate(&parsed, &root, &query, 2).unwrap();

    // The claim, query, k and root are all bound into the certificate.
    assert!(verify_certificate(&certificate, &root, &[5, 2, 0], 2).is_err());
    assert!(verify_certificate(&certificate, &root, &query, 3).is_err());
    let other = pack_of(&[("only", vec![1, 0, 0])]);
    assert!(verify_certificate(&certificate, &root_of(&other), &query, 2).is_err());

    let mut edited = certificate.clone();
    edited.claim.hits[0].source = "evil.md".into();
    assert!(verify_certificate(&edited, &root, &query, 2).is_err());
    let mut edited = certificate.clone();
    edited.claim.hits[0].score =
        knowledgeops_pack::retrieval::CosineScore::new(&[1, 0, 0], &query).unwrap();
    assert!(verify_certificate(&edited, &root, &query, 2).is_err());
    let mut edited = certificate.clone();
    edited.claim.ties_beyond_k += 1;
    assert!(verify_certificate(&edited, &root, &query, 2).is_err());
    let mut edited = certificate.clone();
    edited.claim.ranking = "dot-product".into();
    assert!(verify_certificate(&edited, &root, &query, 2).is_err());
    let mut edited = certificate.clone();
    edited.claim.pack_root = "0".repeat(64);
    assert!(verify_certificate(&edited, &root, &query, 2).is_err());
}

#[test]
fn wrong_formats_and_broken_proofs_are_refused() {
    let pack = pack_of(&[
        ("a", vec![5, 1]),
        ("b", vec![4, 1]),
        ("c", vec![-5, 1]),
        ("d", vec![-6, 1]),
    ]);
    let query = [1, 0];
    let root = root_of(&pack);
    let certificate = TopKCertificate::prove(&pack, &query, 2).unwrap();
    verify_certificate(&certificate, &root, &query, 2).unwrap();

    let mut value = serde_json::to_value(&certificate).unwrap();
    value["format"] = "knowledgeops-top-k-certificate/2".into();
    let bad: TopKCertificate = serde_json::from_value(value).unwrap();
    assert!(verify_certificate(&bad, &root, &query, 2).is_err());
    assert!(
        TopKCertificate::from_json(&serde_json::to_vec(&bad).unwrap())
            .unwrap_err()
            .contains("unsupported certificate format")
    );

    let mut value = serde_json::to_value(&certificate).unwrap();
    value["unknown"] = Value::Bool(true);
    assert!(serde_json::from_value::<TopKCertificate>(value).is_err());

    let mut broken = certificate.clone();
    broken.proof.opened = false;
    assert!(verify_certificate(&broken, &root, &query, 2).is_err());

    let mut broken = certificate.clone();
    let leaf = first_opened_leaf_mut(&mut broken.proof);
    leaf.node.min[0] += 1;
    assert!(verify_certificate(&broken, &root, &query, 2).is_err());
}

fn first_opened_leaf_mut(proof: &mut ProofNode) -> &mut ProofNode {
    if proof.entry.is_some() {
        return proof;
    }
    if let Some(left) = proof.left.as_deref_mut() {
        if left.opened {
            return first_opened_leaf_mut(left);
        }
    }
    if let Some(right) = proof.right.as_deref_mut() {
        if right.opened {
            return first_opened_leaf_mut(right);
        }
    }
    panic!("no opened leaf in proof");
}

#[test]
fn ties_negative_scores_large_k_and_missing_pruning_are_checked() {
    let tied = pack_of(&[
        ("a", vec![1, 2]),
        ("b", vec![2, 4]),
        ("c", vec![3, 6]),
        ("d", vec![-1, -2]),
    ]);
    let query = [1, 2];
    let root = root_of(&tied);
    let certificate = TopKCertificate::prove(&tied, &query, 1).unwrap();
    assert_eq!(certificate.claim.hits[0].id, "a");
    assert_eq!(certificate.claim.ties_beyond_k, 2);
    verify_certificate(&certificate, &root, &query, 1).unwrap();
    let (opened, pruned) = proof_counts(&certificate.proof);
    assert_eq!(opened, 3, "all tied entries must be opened");
    assert_eq!(pruned, 1);
    assert!(certificate.claim.hits.iter().all(|hit| hit.id != "d"));

    // Marking an opened tied entry as pruned must fail the bound check.
    let mut broken = certificate.clone();
    let leaf = find_leaf_by_entry(&mut broken.proof, "b").unwrap();
    leaf.opened = false;
    leaf.entry = None;
    broken.claim.ties_beyond_k = 1;
    let error = verify_certificate(&broken, &root, &query, 1).unwrap_err();
    assert!(error.join("\n").contains("strictly below"), "{error:?}");

    // A k larger than the pack opens every entry and returns all of them.
    for k in [2, 4, 9] {
        let certificate = TopKCertificate::prove(&tied, &query, k).unwrap();
        assert_eq!(certificate.claim.hits.len(), k.min(4));
        verify_certificate(&certificate, &root, &query, k).unwrap();
    }
    assert!(TopKCertificate::prove(&tied, &query, 0).is_err());

    let negative = pack_of(&[("a", vec![-3, 0]), ("b", vec![-1, 0]), ("c", vec![0, 1])]);
    let negative_root = root_of(&negative);
    for query in [[1, 0], [-1, 0], [0, 1]] {
        for k in 1..=4 {
            let cert = TopKCertificate::prove(&negative, &query, k).unwrap();
            verify_certificate(&cert, &negative_root, &query, k).unwrap();
        }
    }
    let zero_query = TopKCertificate::prove(&negative, &[0, 0], 1);
    assert!(zero_query.is_err());
}

fn find_leaf_by_entry<'a>(proof: &'a mut ProofNode, id: &str) -> Option<&'a mut ProofNode> {
    if proof.entry.as_ref().is_some_and(|entry| entry.id == id) {
        return Some(proof);
    }
    if let Some(left) = proof.left.as_deref_mut() {
        if let Some(found) = find_leaf_by_entry(left, id) {
            return Some(found);
        }
    }
    if let Some(right) = proof.right.as_deref_mut() {
        if let Some(found) = find_leaf_by_entry(right, id) {
            return Some(found);
        }
    }
    None
}

#[test]
fn distant_clusters_are_pruned_but_still_verified() {
    let mut raw = Vec::new();
    for i in 0..64 {
        let id = format!("a{i:02}");
        let jitter = i % 5;
        raw.push(entry(&id, &[1000 + jitter, 1000 - jitter, 0, 0]));
    }
    for i in 0..64 {
        let id = format!("b{i:02}");
        let jitter = i % 7;
        raw.push(entry(&id, &[-1000 + jitter, 0, -1000 - jitter, 0]));
    }
    let pack = build_pack(model(4), "test-chunks".into(), raw).unwrap();
    check_consistency(&pack).unwrap();
    let root = root_of(&pack);
    let query = [1, 1, 0, 0];
    let certificate = TopKCertificate::prove(&pack, &query, 3).unwrap();
    verify_certificate(&certificate, &root, &query, 3).unwrap();
    let (opened, pruned) = proof_counts(&certificate.proof);
    assert!(pruned > 0, "expected at least one pruned subtree");
    assert!(
        (3..128).contains(&opened),
        "opened {opened}, pruned {pruned}"
    );
    let full = serde_json::to_vec(&pack).unwrap().len();
    let compact = serde_json::to_vec(&certificate).unwrap().len();
    assert!(compact < full, "certificate {compact} >= pack {full}");
}

#[test]
fn random_packs_always_verify_for_every_k() {
    let mut state = 0x1234_5678_9abc_def0u64;
    let mut next = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 32) as u32
    };
    for case in 0..150 {
        let dimension = 1 + (next() % 5) as usize;
        let count = 1 + (next() % 10) as usize;
        let mut vectors: Vec<(String, Vec<i32>)> = Vec::new();
        for i in 0..count {
            let vector: Vec<i32> = (0..dimension)
                .map(|_| match case % 4 {
                    0 => (next() % 7) as i32 - 3,
                    1 => next() as i32,
                    2 => i32::MAX - (next() % 2) as i32,
                    _ => i32::MIN + (next() % 2) as i32,
                })
                .collect();
            if vector.iter().any(|v| *v != 0) {
                vectors.push((format!("e{i:02}"), vector));
            }
        }
        if vectors.is_empty() {
            vectors.push(("e00".into(), vec![1; dimension]));
        }
        let pack = build_pack(
            model(dimension),
            "test".into(),
            vectors
                .iter()
                .map(|(id, vector)| entry(id, vector))
                .collect(),
        )
        .unwrap();
        let root = root_of(&pack);
        let query: Vec<i32> = (0..dimension).map(|_| (next() % 9) as i32 - 4).collect();
        if query.iter().all(|v| *v == 0) {
            continue;
        }
        for k in 1..=pack.entries.len() + 2 {
            let certificate = TopKCertificate::prove(&pack, &query, k).unwrap();
            verify_certificate(&certificate, &root, &query, k)
                .unwrap_or_else(|e| panic!("case {case} k {k}: {e:?}"));
        }
    }
}

#[test]
fn cli_certify_and_verify_without_the_pack() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = fresh_dir("certificate-cli");
    let pack = repo.join(PACK);
    let query = repo.join(QUERY);
    let certify = run(
        &[
            "certify",
            "--pack",
            pack.to_str().unwrap(),
            "--root",
            QUILTMESH_ROOT,
            "--query",
            query.to_str().unwrap(),
            "--k",
            "3",
        ],
        repo,
    );
    assert!(certify.status.success(), "{certify:?}");
    let certificate = dir.join("certificate.json");
    std::fs::write(&certificate, &certify.stdout).unwrap();
    let parsed = TopKCertificate::from_json(&certify.stdout).unwrap();
    assert_eq!(parsed.claim.ranking, RANKING);

    // Verification runs from an empty directory and does not need the pack.
    let verify = run(
        &[
            "verify-certificate",
            "--certificate",
            certificate.to_str().unwrap(),
            "--root",
            QUILTMESH_ROOT,
            "--query",
            query.to_str().unwrap(),
            "--k",
            "3",
        ],
        &dir,
    );
    assert!(verify.status.success(), "{verify:?}");

    let verify = run(
        &[
            "verify-certificate",
            "--certificate",
            certificate.to_str().unwrap(),
            "--root",
            QUILTMESH_ROOT,
            "--query",
            query.to_str().unwrap(),
            "--k",
            "2",
        ],
        &dir,
    );
    assert_eq!(verify.status.code(), Some(1));

    let key = repo.join("tests/fixtures/test-only-public-key.json");
    let signature = repo.join("tests/fixtures/test-only-signature.json");
    let verify = run(
        &[
            "verify-certificate",
            "--certificate",
            certificate.to_str().unwrap(),
            "--signature",
            signature.to_str().unwrap(),
            "--trust",
            key.to_str().unwrap(),
            "--query",
            query.to_str().unwrap(),
            "--k",
            "3",
        ],
        &dir,
    );
    assert!(verify.status.success(), "{verify:?}");
}
