//! Compact exact top-k certificates, rounded copies and the certificate CLI.

use knowledgeops_pack::certificate::{
    verify_certificate, ProofCopy, ProofEntry, ProofHit, ProofNode, TopKCertificate,
    CERTIFICATE_FORMAT,
};
use knowledgeops_pack::merkle::{hash_domain, hex, merkle_root, parse_hex};
use knowledgeops_pack::pack::{
    build_pack, check_consistency, verify_pack, ModelBinding, Pack, RawEntry, TrustedRoot,
};
use knowledgeops_pack::packed::{pack_code, pack_vector, unpack_code, unpack_vector};
use knowledgeops_pack::retrieval::{Claim, ClaimedHit, CosineScore, RANKING};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const QUILTMESH_ROOT: &str = "e832253460673c880d4105faf96a86a4bd1d4f0eb99480a9584fa47ac17760da";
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

fn id_of(node: &ProofNode) -> Option<&str> {
    match node {
        ProofNode::Hit(hit) => Some(&hit.id),
        ProofNode::Entry(entry) => Some(&entry.id),
        ProofNode::Rounded(_) => None,
    }
}

/// Numbers of entries with a vector and of rounded copies.
fn proof_counts(proof: &[ProofNode]) -> (usize, usize) {
    let full = proof.iter().filter(|node| id_of(node).is_some()).count();
    (full, proof.len() - full)
}

fn position(pack: &Pack, id: &str) -> usize {
    pack.entries.iter().position(|e| e.id == id).unwrap()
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

    let copy = |parts: &str| format!(r#"[{{"rounded":{parts}}}]"#);
    let hash = "0".repeat(64);
    for bad in [
        r#"[{"other":{}}]"#.to_string(),
        r#"{"hit":{}}"#.into(),
        r#"[{"branch":[]}]"#.into(),
        r#"[{"entry":{"id":"a","corpus_leaf":"","vector":"","text":""}}]"#.into(),
        copy(&format!(r#"["{hash}","5","3"]"#)),
        copy(&format!(r#"["{hash}","5","3","/w==","/w=="]"#)),
        copy(&format!(r#"["{hash}",5,3,"/w=="]"#)),
        copy(&format!(r#"["{hash}","05","3","/w=="]"#)),
        copy(&format!(r#"["{hash}","+5","3","/w=="]"#)),
        copy(&format!(r#"["{hash}","-5","3","/w=="]"#)),
        copy(&format!(r#"["{hash}","5","-0","/w=="]"#)),
        copy(&format!(r#"["{hash}","5","3.0","/w=="]"#)),
        copy(&format!(r#"["{hash}","1{}","3","/w=="]"#, "0".repeat(40))),
    ] {
        let mut value = serde_json::to_value(&certificate).unwrap();
        value["proof"] = serde_json::from_str(&bad).unwrap();
        let bytes = serde_json::to_vec(&value).unwrap();
        assert!(TopKCertificate::from_json(&bytes).is_err(), "{bad}");
    }
    let good = copy(&format!(r#"["{hash}","5","-3","/w=="]"#));
    let good: Vec<ProofNode> = serde_json::from_str(&good).unwrap();
    assert!(matches!(&good[0], ProofNode::Rounded(c) if c.norm_squared == 5 && c.dot == -3));

    // Certificates of earlier versions say what to do.
    for version in ["1", "2"] {
        let old =
            format!(r#"{{"format":"knowledgeops-top-k-certificate/{version}","proof":{{}}}}"#);
        let error = TopKCertificate::from_json(old.as_bytes()).unwrap_err();
        assert!(error.contains("make it again with certify"), "{error}");
    }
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
    let (full, _) = proof_counts(&certificate.proof);
    assert!(full >= 3, "every tied entry is shown with its vector");

    // A true copy of a tied entry does not rule it out.
    for tie in [1, 2] {
        let mut broken = certificate.clone();
        broken.proof[tie] = rounded(&tied, tie);
        broken.claim.ties_beyond_k = 1;
        refused(&broken, &root, &query, "strictly below");
    }

    // Claiming "b" first breaks the tie the wrong way, even with everything shown.
    let all = TopKCertificate::prove(&tied, &query, 4).unwrap();
    let mut wrong = all.clone();
    for node in &mut wrong.proof {
        if id_of(node) != Some("b") {
            *node = without_content(node);
        }
    }
    wrong.claim.k = 1;
    wrong.claim.hits = vec![all.claim.hits[1].clone()];
    wrong.claim.ties_beyond_k = 2;
    refused(&wrong, &root, &query, "entry a ranks before");

    // A k larger than the pack shows every entry and returns all of them.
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

#[test]
fn distant_entries_are_ruled_out_by_their_copies() {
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
    let (full, rounded) = proof_counts(&certificate.proof);
    assert!((3..=64).contains(&full), "{full} full, {rounded} rounded");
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

fn refused(certificate: &TopKCertificate, root: &TrustedRoot, query: &[i32], reason: &str) {
    let k = certificate.claim.k;
    let errors = verify_certificate(certificate, root, query, k).unwrap_err();
    assert!(errors.join("\n").contains(reason), "{reason}: {errors:?}");
}

/// The rounded copy of `vector`, computed here from the documented rule and without
/// the library's index code.
fn copy_of(vector: &[i32]) -> (Vec<i8>, u128, i128) {
    let size = |x: &i32| u128::from(x.unsigned_abs());
    let largest = vector.iter().map(size).max().unwrap();
    let dot = |code: &[i8]| -> i128 {
        let products = code.iter().zip(vector);
        products.map(|(c, x)| i128::from(*c) * i128::from(*x)).sum()
    };
    let mut best: Option<(Vec<i8>, f64)> = None;
    for range in 1..=32 {
        let code: Vec<i8> = vector
            .iter()
            .map(|x| {
                let code = 2 * (256 * size(x) / largest / range).min(7) as i8 + 1;
                if *x < 0 {
                    -code
                } else {
                    code
                }
            })
            .collect();
        let length: f64 = code.iter().map(|c| f64::from(*c).powi(2)).sum();
        let cosine = dot(&code) as f64 / length.sqrt();
        // The vectors in these tests have no two codes this close but equal.
        if best
            .as_ref()
            .is_none_or(|(_, old)| cosine > old * (1.0 + 1e-12))
        {
            best = Some((code, cosine));
        }
    }
    let code = best.unwrap().0;
    let norm_squared = vector.iter().map(|x| size(x).pow(2)).sum();
    let dot = dot(&code);
    (code, norm_squared, dot)
}

/// A true rounded copy of the entry at `index`.
fn rounded(pack: &Pack, index: usize) -> ProofNode {
    let entry = &pack.entries[index];
    let (code, norm_squared, dot) = copy_of(&entry.vector);
    ProofNode::Rounded(ProofCopy {
        entry_leaf: entry.leaf_sha256.clone(),
        norm_squared,
        dot,
        code: pack_code(&code),
    })
}

/// The index root that the nodes lead to, computed without the library's index code.
fn index_root_of(proof: &[ProofNode], model: &ModelBinding) -> String {
    let leaf = |entry_leaf: &[u8; 32], code: &[i8], norm_squared: u128, dot: i128| {
        let mut bytes = vec![0u8; code.len().div_ceil(2)];
        for (i, c) in code.iter().enumerate() {
            bytes[i / 2] += ((*c + 15) / 2) as u8 * if i % 2 == 0 { 1 } else { 16 };
        }
        let (norm_squared, dot) = (norm_squared.to_le_bytes(), dot.to_le_bytes());
        let parts = [entry_leaf.as_slice(), &norm_squared, &dot, &bytes];
        hash_domain("knowledgeops:rounded-leaf:v1", &parts)
    };
    let leaves = proof.iter().map(|node| {
        let (id, vector, corpus) = match node {
            ProofNode::Rounded(copy) => {
                let code = unpack_code(&copy.code, model.dimension).unwrap();
                let entry_leaf = parse_hex(&copy.entry_leaf).unwrap();
                return leaf(&entry_leaf, &code, copy.norm_squared, copy.dot);
            }
            ProofNode::Hit(hit) => {
                let content = [&hit.id, &hit.source, &hit.text].map(|part| part.as_bytes());
                let corpus = hash_domain("knowledgeops:corpus-leaf:v1", &content);
                (&hit.id, &hit.vector, corpus)
            }
            ProofNode::Entry(e) => (&e.id, &e.vector, parse_hex(&e.corpus_leaf).unwrap()),
        };
        let vector = unpack_vector(vector, model.dimension).unwrap();
        let bytes: Vec<u8> = vector.iter().flat_map(|x| x.to_le_bytes()).collect();
        let digest = knowledgeops_pack::pack::model_digest(model);
        let parts = [id.as_bytes(), &digest, &bytes];
        let vector_leaf = hash_domain("knowledgeops:vector-leaf:v1", &parts);
        let entry_leaf = hash_domain("knowledgeops:entry-leaf:v1", &[&corpus, &vector_leaf]);
        let (code, norm_squared, dot) = copy_of(&vector);
        leaf(&entry_leaf, &code, norm_squared, dot)
    });
    hex(&merkle_root(&leaves.collect::<Vec<_>>()))
}

/// A returned entry written as an ordinary one.
fn without_content(hit: &ProofNode) -> ProofNode {
    let ProofNode::Hit(hit) = hit else {
        panic!("not a hit")
    };
    let content = [&hit.id, &hit.source, &hit.text].map(|part| part.as_bytes());
    ProofNode::Entry(ProofEntry {
        id: hit.id.clone(),
        corpus_leaf: hex(&hash_domain("knowledgeops:corpus-leaf:v1", &content)),
        vector: hit.vector.clone(),
    })
}

/// Two groups of entries around opposite directions, and a query near the first.
fn clustered(dimension: usize, per_group: usize) -> (Pack, Vec<i32>) {
    let mut state = 7u64;
    let mut next = |range: i32| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((state >> 33) as i32) % (2 * range + 1) - range
    };
    let centers: Vec<Vec<i32>> = (0..2)
        .map(|_| (0..dimension).map(|_| next(200_000)).collect())
        .collect();
    let mut raw = Vec::new();
    for (group, center) in centers.iter().enumerate() {
        for i in 0..per_group {
            let vector: Vec<i32> = center.iter().map(|c| c + next(40_000)).collect();
            raw.push(entry(&format!("g{group}-{i:03}"), &vector));
        }
    }
    let query = centers[0].iter().map(|c| c + next(40_000)).collect();
    let pack = build_pack(model(dimension), "test-chunks".into(), raw).unwrap();
    (pack, query)
}

#[test]
fn forged_certificates_are_refused() {
    const ROOT: &str = "does not match the pack's index root";
    let (pack, query) = clustered(8, 40);
    let root = root_of(&pack);
    let k = 3;
    let good = TopKCertificate::prove(&pack, &query, k).unwrap();
    verify_certificate(&good, &root, &query, k).unwrap();
    let (full, copies) = proof_counts(&good.proof);
    assert!(full > k && copies > k, "{full} {copies}");
    assert_eq!(
        index_root_of(&good.proof, &pack.model),
        pack.roots.index_root
    );

    let forge = |reason: &str, change: &dyn Fn(&mut TopKCertificate)| {
        let mut forged = good.clone();
        change(&mut forged);
        assert_ne!(forged, good, "{reason}: nothing changed");
        refused(&forged, &root, &query, reason);
    };
    let is_rounded = |node: &ProofNode| matches!(node, ProofNode::Rounded(_));
    let is_hit = |node: &ProofNode| matches!(node, ProofNode::Hit(_));
    let is_entry = |node: &ProofNode| matches!(node, ProofNode::Entry(_));
    fn find_mut<'a>(
        proof: &'a mut [ProofNode],
        wanted: &dyn Fn(&ProofNode) -> bool,
    ) -> Option<&'a mut ProofNode> {
        proof.iter_mut().find(|node| wanted(node))
    }

    // The best entry left out of the claim: still shown as a hit, shown as an ordinary
    // entry, or given only as its true copy. All of these match the index root.
    let best = good.claim.hits[0].id.clone();
    let best_at = position(&pack, &best);
    let mut worse = TopKCertificate::prove(&pack, &query, k + 1).unwrap();
    worse.claim.k = k;
    worse.claim.hits.remove(0);
    refused(&worse, &root, &query, "not claimed");
    worse.proof[best_at] = without_content(&worse.proof[best_at]);
    refused(&worse, &root, &query, "ranks before the claimed k-th hit");
    worse.proof[best_at] = rounded(&pack, best_at);
    assert_eq!(
        index_root_of(&worse.proof, &pack.model),
        pack.roots.index_root
    );
    refused(&worse, &root, &query, "strictly below");

    // The best entry hidden behind the copy of an entry that is ruled out, with that
    // entry's hash or its own.
    let low = good.proof.iter().position(is_rounded).unwrap();
    for own_hash in [false, true] {
        let mut hiding = worse.clone();
        hiding.proof[best_at] = hiding.proof[low].clone();
        if own_hash {
            as_copy(&mut hiding.proof[best_at]).entry_leaf =
                pack.entries[best_at].leaf_sha256.clone();
        }
        refused(&hiding, &root, &query, ROOT);
    }
    // The same for its own copy with changed numbers.
    for change in [
        |copy: &mut ProofCopy| copy.dot = -copy.dot,
        |copy: &mut ProofCopy| copy.norm_squared *= 100,
        |copy: &mut ProofCopy| {
            let code = unpack_code(&copy.code, 8).unwrap();
            copy.code = pack_code(&code.iter().map(|c| -c).collect::<Vec<_>>());
        },
    ] {
        let mut hiding = worse.clone();
        change(as_copy(&mut hiding.proof[best_at]));
        refused(&hiding, &root, &query, ROOT);
    }

    // Any change of a copy.
    fn as_copy(node: &mut ProofNode) -> &mut ProofCopy {
        match node {
            ProofNode::Rounded(copy) => copy,
            _ => panic!("not a rounded copy"),
        }
    }
    type Change = fn(&mut ProofCopy);
    let changes: [(&str, Change); 10] = [
        (ROOT, |c| c.norm_squared += 1),
        (ROOT, |c| c.norm_squared = 0),
        (ROOT, |c| c.dot -= 1),
        (ROOT, |c| c.dot = i128::MIN),
        (ROOT, |c| c.entry_leaf = "0".repeat(64)),
        (ROOT, |c| {
            let mut code = unpack_code(&c.code, 8).unwrap();
            code[3] = if code[3] == 15 { 13 } else { code[3] + 2 };
            c.code = pack_code(&code);
        }),
        ("not lowercase hexadecimal", |c| {
            c.entry_leaf = format!("A{}", &c.entry_leaf[1..]);
        }),
        ("not 64 hexadecimal digits", |c| c.entry_leaf.clear()),
        ("not valid base64", |c| c.code.push(' ')),
        ("not 8 numbers", |c| c.code = pack_code(&[1; 10])),
    ];
    for (reason, change) in changes {
        forge(reason, &|c| {
            change(as_copy(find_mut(&mut c.proof, &is_rounded).unwrap()));
        });
    }

    // A node that is missing, moved, repeated or added.
    const COVERS: &str = "certificate proof covers";
    forge(COVERS, &|c| drop(c.proof.remove(low)));
    forge(COVERS, &|c| drop(c.proof.pop()));
    forge(COVERS, &|c| c.proof.clear());
    forge(COVERS, &|c| c.proof.push(c.proof[low].clone()));
    forge(ROOT, &|c| {
        let other = c.proof.iter().rposition(is_rounded).unwrap();
        c.proof.swap(low, other);
    });
    forge(ROOT, &|c| {
        let other = c.proof.iter().rposition(is_rounded).unwrap();
        c.proof[other] = c.proof[low].clone();
    });
    forge("comes after", &|c| {
        let other = c.proof.iter().rposition(is_entry).unwrap();
        c.proof[other] = c.proof[best_at].clone();
    });
    forge("comes after", &|c| {
        let other = c.proof.iter().rposition(is_entry).unwrap();
        c.proof.swap(best_at, other);
    });

    // A count that the header or the claim gets wrong.
    forge("pack root mismatch", &|c| c.header.roots.entry_count -= 1);
    forge("number of hits", &|c| {
        c.claim.hits.pop();
    });
    forge("appears twice", &|c| {
        c.claim.hits[1] = c.claim.hits[0].clone();
    });

    // A false score that keeps the claimed order.
    forge("score does not match", &|c| {
        let mut score = serde_json::to_value(c.claim.hits[2].score).unwrap();
        let dot: i128 = score["dot"].as_str().unwrap().parse().unwrap();
        score["dot"] = (dot - 1).to_string().into();
        c.claim.hits[2].score = serde_json::from_value(score).unwrap();
    });
    forge("ties_beyond_k", &|c| c.claim.ties_beyond_k = 1);

    // Changed content of a returned entry, and of another one.
    fn as_hit(node: &mut ProofNode) -> &mut ProofHit {
        match node {
            ProofNode::Hit(hit) => hit,
            _ => panic!("not a hit"),
        }
    }
    forge(ROOT, &|c| {
        as_hit(find_mut(&mut c.proof, &is_hit).unwrap())
            .text
            .push('.');
    });
    forge(ROOT, &|c| {
        let hit = as_hit(find_mut(&mut c.proof, &is_hit).unwrap());
        hit.source = "evil.md".into();
        let id = hit.id.clone();
        let claimed: &mut ClaimedHit = c.claim.hits.iter_mut().find(|h| h.id == id).unwrap();
        claimed.source = "evil.md".into();
    });
    forge(ROOT, &|c| {
        let hit = as_hit(find_mut(&mut c.proof, &is_hit).unwrap());
        hit.id.push('x');
    });
    forge(ROOT, &|c| {
        let hit = as_hit(find_mut(&mut c.proof, &is_hit).unwrap());
        let mut vector = unpack_vector(&hit.vector, 8).unwrap();
        vector[7] += 1;
        hit.vector = pack_vector(&vector);
        let score = CosineScore::new(&vector, &query).unwrap();
        let id = hit.id.clone();
        c.claim.hits.iter_mut().find(|h| h.id == id).unwrap().score = score;
    });
    fn as_entry(node: &mut ProofNode) -> &mut ProofEntry {
        match node {
            ProofNode::Entry(entry) => entry,
            _ => panic!("not an entry"),
        }
    }
    forge(ROOT, &|c| {
        let entry = as_entry(find_mut(&mut c.proof, &is_entry).unwrap());
        entry.corpus_leaf = "0".repeat(64);
    });
    forge(ROOT, &|c| {
        let entry = as_entry(find_mut(&mut c.proof, &is_entry).unwrap());
        let vector: Vec<i32> = query.iter().map(|q| -q).collect();
        entry.vector = pack_vector(&vector);
    });
    forge("entry id is empty", &|c| {
        as_entry(find_mut(&mut c.proof, &is_entry).unwrap())
            .id
            .clear();
    });
    forge("all zeros", &|c| {
        as_entry(find_mut(&mut c.proof, &is_entry).unwrap()).vector = pack_vector(&[0; 8]);
    });
    for dimension in [7, 9] {
        forge("not 8 values", &|c| {
            as_entry(find_mut(&mut c.proof, &is_entry).unwrap()).vector =
                pack_vector(&vec![i32::MIN; dimension]);
        });
    }

    // A returned entry without its content cannot back a claim.
    forge("not a returned entry", &|c| {
        let node = find_mut(&mut c.proof, &is_hit).unwrap();
        *node = without_content(node);
    });
    forge("exact ranking order", &|c| c.claim.hits.swap(0, 1));
}

/// A publisher can commit to a false copy, which hides an entry from whoever checks
/// only a certificate. Checking the pack finds it.
#[test]
fn a_false_copy_is_found_by_checking_the_pack() {
    let (mut pack, query) = clustered(8, 40);
    let honest = TopKCertificate::prove(&pack, &query, 3).unwrap();
    let best = position(&pack, &honest.claim.hits[0].id);

    let mut forged = TopKCertificate::prove(&pack, &query, 4).unwrap();
    forged.claim.k = 3;
    forged.claim.hits.remove(0);
    let mut copy = rounded(&pack, best);
    let ProofNode::Rounded(stated) = &mut copy else {
        unreachable!()
    };
    stated.dot = -stated.dot;
    forged.proof[best] = copy;
    pack.roots.index_root = index_root_of(&forged.proof, &pack.model);
    let root = root_of(&pack);
    forged.header = pack.header();
    forged.claim.pack_root = root.to_hex();

    verify_certificate(&forged, &root, &query, 3).unwrap();
    assert_eq!(
        verify_pack(&pack, &root).unwrap_err(),
        ["index_root mismatch"]
    );
    // An honest certificate shows the entry itself, whose copy is then recomputed.
    let mut honest = honest;
    honest.header = pack.header();
    honest.claim.pack_root = root.to_hex();
    refused(&honest, &root, &query, "index root");
}

#[test]
fn contradictory_committed_copies_are_refused() {
    let (pack, query) = clustered(8, 40);
    let good = TopKCertificate::prove(&pack, &query, 3).unwrap();
    let low = |node: &ProofNode| matches!(node, ProofNode::Rounded(_));
    let low = good.proof.iter().position(low).unwrap();
    type Change = fn(&mut ProofCopy);
    let changes: [(&str, Change); 4] = [
        ("length of zero", |c| c.norm_squared = 0),
        ("above its lengths", |c| c.norm_squared = 1),
        ("too large", |c| c.norm_squared = u128::MAX),
        ("too large", |c| c.dot = i128::MIN),
    ];
    for (reason, change) in changes {
        let (mut pack, mut bad) = (pack.clone(), good.clone());
        let ProofNode::Rounded(copy) = &mut bad.proof[low] else {
            unreachable!()
        };
        change(copy);
        pack.roots.index_root = index_root_of(&bad.proof, &pack.model);
        bad.header = pack.header();
        bad.claim.pack_root = root_of(&pack).to_hex();
        refused(&bad, &root_of(&pack), &query, reason);
    }
}

#[test]
fn certificates_with_long_vectors_are_small() {
    let (pack, query) = clustered(1024, 32);
    let root = root_of(&pack);
    let pack_bytes = pack.to_json().unwrap().len();

    // The far group is ruled out, so about half of the vectors are left.
    let certificate = TopKCertificate::prove(&pack, &query, 3).unwrap();
    verify_certificate(&certificate, &root, &query, 3).unwrap();
    let (full, copies) = proof_counts(&certificate.proof);
    assert!(copies >= 32, "{full} full, {copies} rounded");
    let bytes = serde_json::to_vec(&certificate).unwrap().len();
    assert!(bytes * 3 < pack_bytes * 2, "{bytes} of {pack_bytes}");
    for node in &certificate.proof {
        if matches!(node, ProofNode::Rounded(_)) {
            assert!(serde_json::to_vec(node).unwrap().len() < 820);
        }
    }

    // With every entry returned, no copy is needed. Each vector appears once.
    let all = pack.entries.len();
    let certificate = TopKCertificate::prove(&pack, &query, all).unwrap();
    verify_certificate(&certificate, &root, &query, all).unwrap();
    assert_eq!(proof_counts(&certificate.proof), (all, 0));
    let bytes = serde_json::to_vec(&certificate).unwrap().len();
    assert!(
        bytes < pack_bytes + pack_bytes / 10,
        "{bytes} of {pack_bytes}"
    );
}

#[test]
fn the_quiltmesh_certificate_repeats_nothing() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let pack = std::fs::read(repo.join(PACK)).unwrap();
    let certify = run(
        &[
            "certify",
            "--pack",
            PACK,
            "--root",
            QUILTMESH_ROOT,
            "--query",
            QUERY,
            "--k",
            "3",
        ],
        repo,
    );
    assert!(certify.status.success(), "{certify:?}");
    // It returns three of the four entries and rules the fourth out.
    assert!(
        certify.stdout.len() < pack.len(),
        "{} of {}",
        certify.stdout.len(),
        pack.len()
    );
}
