//! Compact exact top-k certificates, pruning bounds and the certificate CLI.

use knowledgeops_pack::certificate::{
    verify_certificate, ProofEntry, ProofHit, ProofNode, PrunedSubtree, TopKCertificate,
    CERTIFICATE_FORMAT,
};
use knowledgeops_pack::index::{INDEX_LEAF_DOMAIN, INDEX_NODE_DOMAIN};
use knowledgeops_pack::merkle::{hash_domain, hex, parse_hex};
use knowledgeops_pack::pack::{
    build_pack, check_consistency, ModelBinding, Pack, RawEntry, TrustedRoot,
};
use knowledgeops_pack::packed::{pack_box, pack_vector, unpack_box, unpack_vector};
use knowledgeops_pack::retrieval::{Claim, ClaimedHit, CosineScore, RANKING};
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

/// Every node of a proof, parents before children.
fn nodes(proof: &ProofNode) -> Vec<&ProofNode> {
    let mut out = vec![proof];
    if let ProofNode::Branch(left, right) = proof {
        out.extend(nodes(left));
        out.extend(nodes(right));
    }
    out
}

/// The first node, children before parents, that `wanted` accepts.
fn find_mut<'a>(
    proof: &'a mut ProofNode,
    wanted: &dyn Fn(&ProofNode) -> bool,
) -> Option<&'a mut ProofNode> {
    let any = |node: &ProofNode| nodes(node).into_iter().any(wanted);
    let side = match proof {
        ProofNode::Branch(left, _) if any(left) => 0,
        ProofNode::Branch(_, right) if any(right) => 1,
        _ => return wanted(proof).then_some(proof),
    };
    match proof {
        ProofNode::Branch(left, right) => find_mut(if side == 0 { left } else { right }, wanted),
        _ => unreachable!(),
    }
}

fn id_of(proof: &ProofNode) -> Option<&str> {
    match proof {
        ProofNode::Hit(hit) => Some(&hit.id),
        ProofNode::Entry(entry) => Some(&entry.id),
        _ => None,
    }
}

/// Numbers of single entries and pruned subtrees.
fn proof_counts(proof: &ProofNode) -> (usize, usize) {
    let nodes = nodes(proof);
    let pruned = |node: &&&ProofNode| matches!(node, ProofNode::Pruned(_));
    (
        nodes.iter().filter(|node| id_of(node).is_some()).count(),
        nodes.iter().filter(pruned).count(),
    )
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
    value["format"] = "knowledgeops-top-k-certificate/1".into();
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

    for bad in [
        r#"{"other":{}}"#,
        r#"{"branch":[]}"#,
        r#"{"branch":[{"entry":{"id":"a","corpus_leaf":"","vector":""}}]}"#,
        r#"{"entry":{"id":"a","corpus_leaf":"","vector":"","text":""}}"#,
    ] {
        let mut value = serde_json::to_value(&certificate).unwrap();
        value["proof"] = serde_json::from_str(bad).unwrap();
        let bytes = serde_json::to_vec(&value).unwrap();
        assert!(TopKCertificate::from_json(&bytes).is_err(), "{bad}");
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
    let (opened, pruned) = proof_counts(&certificate.proof);
    assert_eq!(opened, 4, "all tied entries must be checked one by one");
    assert_eq!(pruned, 0, "a single entry is never written as a subtree");
    assert!(certificate.claim.hits.iter().all(|hit| hit.id != "d"));

    // Folding a tied entry into a pruned subtree must fail the bound check.
    let mut broken = certificate.clone();
    let pair = find_mut(&mut broken.proof, &|node| {
        matches!(node, ProofNode::Branch(..))
            && nodes(node).into_iter().all(|n| id_of(n) != Some("a"))
    })
    .unwrap();
    *pair = prune(pair, &tied.model);
    broken.claim.ties_beyond_k = 0;
    refused(&broken, &root, &query, "strictly below");

    // Claiming "b" first breaks the tie the wrong way, even with everything shown.
    let all = TopKCertificate::prove(&tied, &query, 4).unwrap();
    let mut wrong = all.clone();
    while let Some(node) = find_mut(&mut wrong.proof, &|node| {
        matches!(node, ProofNode::Hit(_)) && id_of(node) != Some("b")
    }) {
        *node = without_content(node);
    }
    wrong.claim.k = 1;
    wrong.claim.hits = vec![all.claim.hits[1].clone()];
    wrong.claim.ties_beyond_k = 2;
    refused(&wrong, &root, &query, "entry a ranks before");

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
    let full = pack.to_json().unwrap().len();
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

fn refused(certificate: &TopKCertificate, root: &TrustedRoot, query: &[i32], reason: &str) {
    let k = certificate.claim.k;
    let errors = verify_certificate(certificate, root, query, k).unwrap_err();
    assert!(errors.join("\n").contains(reason), "{reason}: {errors:?}");
}

/// The subtree that `proof` stands for, written as pruned. The fields and hashes are
/// true, computed here without the library's index code, so a certificate that
/// contains it matches the index root and only the ranking checks can refuse it.
fn prune(proof: &ProofNode, model: &ModelBinding) -> ProofNode {
    ProofNode::Pruned(seal(proof, model).1)
}

fn norm_squared(vector: &[i32]) -> u128 {
    vector
        .iter()
        .map(|x| u128::from(x.unsigned_abs()).pow(2))
        .sum()
}

fn seal(proof: &ProofNode, model: &ModelBinding) -> ([u8; 32], PrunedSubtree) {
    let bytes = |v: &[i32]| -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() };
    let (domain, committed, subtree, min, max) = match proof {
        ProofNode::Branch(left, right) => {
            let (left_hash, left) = seal(left, model);
            let (right_hash, right) = seal(right, model);
            let (a, b) = unpack_box(&left.min, &left.span, model.dimension).unwrap();
            let (c, d) = unpack_box(&right.min, &right.span, model.dimension).unwrap();
            let min: Vec<i32> = a.iter().zip(&c).map(|(x, y)| *x.min(y)).collect();
            let max: Vec<i32> = b.iter().zip(&d).map(|(x, y)| *x.max(y)).collect();
            let (packed_min, span) = pack_box(&min, &max);
            let subtree = PrunedSubtree {
                left: hex(&left_hash),
                right: hex(&right_hash),
                count: left.count + right.count,
                min_id: left.min_id.min(right.min_id),
                min_norm_squared: left.min_norm_squared.min(right.min_norm_squared),
                max_norm_squared: left.max_norm_squared.max(right.max_norm_squared),
                min: packed_min,
                span,
            };
            (
                INDEX_NODE_DOMAIN,
                vec![left_hash, right_hash],
                subtree,
                min,
                max,
            )
        }
        ProofNode::Pruned(subtree) => {
            let (min, max) = unpack_box(&subtree.min, &subtree.span, model.dimension).unwrap();
            let children = [&subtree.left, &subtree.right].map(|hash| parse_hex(hash).unwrap());
            (
                INDEX_NODE_DOMAIN,
                children.to_vec(),
                subtree.clone(),
                min,
                max,
            )
        }
        ProofNode::Hit(ProofHit { id, vector, .. })
        | ProofNode::Entry(ProofEntry { id, vector, .. }) => {
            let corpus = match proof {
                ProofNode::Hit(hit) => hash_domain(
                    "knowledgeops:corpus-leaf:v1",
                    &[id.as_bytes(), hit.source.as_bytes(), hit.text.as_bytes()],
                ),
                ProofNode::Entry(entry) => parse_hex(&entry.corpus_leaf).unwrap(),
                _ => unreachable!(),
            };
            let vector = unpack_vector(vector, model.dimension).unwrap();
            let vector_leaf = hash_domain(
                "knowledgeops:vector-leaf:v1",
                &[
                    id.as_bytes(),
                    &knowledgeops_pack::pack::model_digest(model),
                    &bytes(&vector),
                ],
            );
            let leaf = hash_domain("knowledgeops:entry-leaf:v1", &[&corpus, &vector_leaf]);
            let (min, span) = pack_box(&vector, &vector);
            let subtree = PrunedSubtree {
                left: String::new(),
                right: String::new(),
                count: 1,
                min_id: id.clone(),
                min_norm_squared: norm_squared(&vector),
                max_norm_squared: norm_squared(&vector),
                min,
                span,
            };
            (
                INDEX_LEAF_DOMAIN,
                vec![leaf],
                subtree,
                vector.clone(),
                vector,
            )
        }
    };
    let mut parts: Vec<Vec<u8>> = committed.iter().map(|hash| hash.to_vec()).collect();
    parts.extend([
        (subtree.count as u64).to_le_bytes().to_vec(),
        subtree.min_id.clone().into_bytes(),
        subtree.min_norm_squared.to_le_bytes().to_vec(),
        subtree.max_norm_squared.to_le_bytes().to_vec(),
        bytes(&min),
        bytes(&max),
    ]);
    let parts: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    (hash_domain(domain, &parts), subtree)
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
    let (entries, pruned) = proof_counts(&good.proof);
    assert!(entries > k && pruned > 0, "{entries} {pruned}");
    assert_eq!(
        hex(&seal(&good.proof, &pack.model).0),
        pack.roots.index_root
    );

    let forge = |reason: &str, change: &dyn Fn(&mut TopKCertificate)| {
        let mut forged = good.clone();
        change(&mut forged);
        assert_ne!(forged, good, "{reason}: nothing changed");
        refused(&forged, &root, &query, reason);
    };
    let is_pruned = |node: &ProofNode| matches!(node, ProofNode::Pruned(_));
    let is_hit = |node: &ProofNode| matches!(node, ProofNode::Hit(_));
    let is_entry = |node: &ProofNode| matches!(node, ProofNode::Entry(_));
    fn subtree(node: &mut ProofNode) -> &mut PrunedSubtree {
        match node {
            ProofNode::Pruned(subtree) => subtree,
            _ => panic!("not pruned"),
        }
    }

    // A better entry left out of the claim: shown as an ordinary entry, still shown as
    // a hit, or hidden in a true subtree.
    let best = good.claim.hits[0].id.clone();
    let next = TopKCertificate::prove(&pack, &query, k + 1).unwrap();
    let mut worse = next.clone();
    worse.claim.k = k;
    worse.claim.hits.remove(0);
    refused(&worse, &root, &query, "not claimed");
    let hidden = find_mut(&mut worse.proof, &|node| id_of(node) == Some(&best)).unwrap();
    *hidden = without_content(hidden);
    assert_eq!(
        hex(&seal(&worse.proof, &pack.model).0),
        pack.roots.index_root
    );
    refused(&worse, &root, &query, "ranks before the claimed k-th hit");

    // Show one half of the index in full and claim its best entry. The other half has
    // a better one, but only its true box is shown.
    let all = TopKCertificate::prove(&pack, &query, pack.entries.len()).unwrap();
    let mut hiding = all.clone();
    let ProofNode::Branch(left, right) = &mut hiding.proof else {
        panic!("root is not a branch")
    };
    let best_is_left = nodes(left).into_iter().any(|n| id_of(n) == Some(&best));
    let (hidden, shown) = if best_is_left {
        (left, right)
    } else {
        (right, left)
    };
    **hidden = prune(hidden, &pack.model);
    let claimed = all.claim.hits.iter().find(|hit| {
        let id = Some(hit.id.as_str());
        nodes(shown).into_iter().any(|node| id_of(node) == id)
    });
    let claimed = claimed.unwrap().clone();
    let other_hit = |node: &ProofNode| {
        matches!(node, ProofNode::Hit(_)) && id_of(node) != Some(claimed.id.as_str())
    };
    while let Some(node) = find_mut(shown, &other_hit) {
        *node = without_content(node);
    }
    hiding.claim.k = 1;
    hiding.claim.hits = vec![claimed];
    assert_eq!(
        hex(&seal(&hiding.proof, &pack.model).0),
        pack.roots.index_root
    );
    refused(&hiding, &root, &query, "strictly below");

    // A changed box, norm, count, id or child hash in a pruned subtree.
    for upper in [false, true] {
        forge(ROOT, &|c| {
            let node = subtree(find_mut(&mut c.proof, &is_pruned).unwrap());
            let (mut min, mut max) = unpack_box(&node.min, &node.span, 8).unwrap();
            if upper {
                max[0] -= 1;
            } else {
                min[0] += 1;
            }
            (node.min, node.span) = pack_box(&min, &max);
        });
    }
    forge(ROOT, &|c| {
        subtree(find_mut(&mut c.proof, &is_pruned).unwrap()).min_norm_squared += 1;
    });
    forge(ROOT, &|c| {
        subtree(find_mut(&mut c.proof, &is_pruned).unwrap()).max_norm_squared += 1;
    });
    forge(ROOT, &|c| {
        subtree(find_mut(&mut c.proof, &is_pruned).unwrap()).count += 1;
    });
    forge(ROOT, &|c| {
        subtree(find_mut(&mut c.proof, &is_pruned).unwrap()).min_id = "a".into();
    });
    forge(ROOT, &|c| {
        let node = subtree(find_mut(&mut c.proof, &is_pruned).unwrap());
        std::mem::swap(&mut node.left, &mut node.right);
    });
    forge("count is less than 2", &|c| {
        subtree(find_mut(&mut c.proof, &is_pruned).unwrap()).count = 1;
    });
    forge("min_id is empty", &|c| {
        subtree(find_mut(&mut c.proof, &is_pruned).unwrap())
            .min_id
            .clear();
    });
    forge("min_norm_squared is zero", &|c| {
        subtree(find_mut(&mut c.proof, &is_pruned).unwrap()).min_norm_squared = 0;
    });
    forge("exceeds max_norm_squared", &|c| {
        subtree(find_mut(&mut c.proof, &is_pruned).unwrap()).max_norm_squared = 1;
    });
    forge("not lowercase hexadecimal", &|c| {
        let node = subtree(find_mut(&mut c.proof, &is_pruned).unwrap());
        node.left = node.left.to_uppercase();
    });
    forge("count overflow", &|c| {
        let half = ProofNode::Pruned(PrunedSubtree {
            count: usize::MAX,
            ..subtree(&mut find_mut(&mut c.proof, &is_pruned).unwrap().clone()).clone()
        });
        c.proof = ProofNode::Branch(Box::new(half.clone()), Box::new(half));
    });

    // A subtree that is missing, moved, repeated or replaced.
    forge(ROOT, &|c| {
        let ProofNode::Branch(left, _) = c.proof.clone() else {
            panic!("root is not a branch")
        };
        c.proof = *left;
    });
    forge(ROOT, &|c| {
        let ProofNode::Branch(left, right) = &mut c.proof else {
            panic!("root is not a branch")
        };
        std::mem::swap(left, right);
    });
    forge("appears twice", &|c| {
        let proof = Box::new(c.proof.clone());
        c.proof = ProofNode::Branch(proof.clone(), proof);
    });
    forge(ROOT, &|c| {
        let pair = find_mut(&mut c.proof, &|node| {
            matches!(node, ProofNode::Branch(..)) && nodes(node).into_iter().any(is_pruned)
        })
        .unwrap();
        let ProofNode::Branch(left, right) = pair.clone() else {
            unreachable!()
        };
        *pair = if is_pruned(&left) { *right } else { *left };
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

#[test]
fn certificates_with_long_vectors_are_small() {
    let (pack, query) = clustered(1024, 32);
    let root = root_of(&pack);
    let pack_bytes = pack.to_json().unwrap().len();

    // One group is pruned as a whole, so about half of the vectors are left.
    let certificate = TopKCertificate::prove(&pack, &query, 3).unwrap();
    verify_certificate(&certificate, &root, &query, 3).unwrap();
    let (entries, pruned) = proof_counts(&certificate.proof);
    assert!(pruned > 0, "{entries} entries, {pruned} pruned");
    let bytes = serde_json::to_vec(&certificate).unwrap().len();
    assert!(bytes * 3 < pack_bytes * 2, "{bytes} of {pack_bytes}");

    // With every entry returned, nothing is pruned. Each vector appears once.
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
    // It returns three of the four entries, so it holds every vector and a claim.
    assert!(
        certify.stdout.len() < pack.len() + 1000,
        "{} of {}",
        certify.stdout.len(),
        pack.len()
    );
}
