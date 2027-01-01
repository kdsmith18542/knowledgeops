use base64::Engine;
use knowledgeops_pack::audit::{audit_leaf_sample, audit_retrieval};
use knowledgeops_pack::dotproof::{decode_vector_base64, entries_from_dotproof};
use knowledgeops_pack::pack::{
    build_pack, check_consistency, leaf_proof, verify_leaf_proof, verify_pack, ModelBinding, Pack,
    RawEntry, TrustedRoot,
};
use knowledgeops_pack::policy::{plan_retrieval_audit, retrieval_margin};
use knowledgeops_pack::retrieval::{
    exact_dot, exact_top_k_with_ties, verify_claimed_retrieval, ClaimedHit, RANKING,
};

/// Published root of `examples/quiltmesh-pack.json`.
const QUILTMESH_ROOT: &str = "5d89a92ab8a142e0ab926fff72c1678ba84f07f50aba8de7e80285b9169633c5";

fn model(dim: usize) -> ModelBinding {
    ModelBinding {
        name: "test-model".into(),
        weights_sha256: "model-hash".into(),
        config_sha256: "config-hash".into(),
        tokenizer_sha256: "tokenizer-hash".into(),
        arithmetic: "test-arith".into(),
        activation_bits: 16,
        dimension: dim,
    }
}

fn entry(id: &str, text: &str, vector: &[i32]) -> RawEntry {
    RawEntry {
        id: id.into(),
        source: format!("docs/{id}.md"),
        text: text.into(),
        vector: vector.to_vec(),
    }
}

/// The root a publisher would distribute separately from `pack`.
fn published_root(pack: &Pack) -> TrustedRoot {
    TrustedRoot::new(pack.header().pack_root())
}

fn sample_pack() -> Pack {
    build_pack(
        model(3),
        "test-chunks-v1".into(),
        vec![
            entry("b", "beta", &[1, 0, 0]),
            entry("a", "alpha", &[2, 0, 0]),
            entry("c", "gamma", &[2, 1, 0]),
            entry("d", "delta", &[2, -1, 0]),
        ],
    )
    .unwrap()
}

#[test]
fn build_is_deterministic_and_verify_round_trips() {
    let pack = sample_pack();
    assert_eq!(
        pack.entries
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>(),
        vec!["a", "b", "c", "d"]
    );
    assert!(verify_pack(&pack, &published_root(&pack)).is_ok());
    let json = serde_json::to_string(&pack).unwrap();
    let round: Pack = serde_json::from_str(&json).unwrap();
    assert_eq!(pack, round);
    assert!(verify_pack(&round, &published_root(&pack)).is_ok());
}

#[test]
fn verify_detects_text_and_vector_tampering() {
    let root = published_root(&sample_pack());
    let mut pack = sample_pack();
    pack.entries[0].text = "tampered".into();
    assert!(check_consistency(&pack).is_err());
    assert!(verify_pack(&pack, &root).is_err());
    let mut pack = sample_pack();
    pack.entries[0].vector[0] = 99;
    assert!(check_consistency(&pack).is_err());
    assert!(verify_pack(&pack, &root).is_err());
    let mut pack = sample_pack();
    pack.entries[0].id = "z".into();
    assert!(check_consistency(&pack).is_err());
    assert!(verify_pack(&pack, &root).is_err());
}

#[test]
fn exact_dot_and_ranking_are_exact_with_tie_break() {
    assert_eq!(exact_dot(&[2, 3], &[4, -1]).unwrap(), 5);
    let pack = sample_pack();
    // a and b have the same direction; c and d are equally far from the query.
    let (hits, ties) = exact_top_k_with_ties(&pack, &[10, 0, 0], 3).unwrap();
    assert_eq!(
        hits.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(),
        vec!["a", "b", "c"]
    );
    assert_eq!(ties, 1);
}

#[test]
fn claimed_retrieval_catches_hijack_and_accepts_truth() {
    let pack = sample_pack();
    let query = [10, 0, 0];
    let (hits, _) = exact_top_k_with_ties(&pack, &query, 2).unwrap();
    let ok = hits
        .iter()
        .map(|h| ClaimedHit {
            id: h.id.clone(),
            score: Some(h.score),
        })
        .collect::<Vec<_>>();
    assert!(verify_claimed_retrieval(&pack, &published_root(&pack), &query, 2, &ok).is_ok());
    let mut bad = ok.clone();
    bad.swap(0, 1);
    assert!(verify_claimed_retrieval(&pack, &published_root(&pack), &query, 2, &bad).is_err());
}

#[test]
fn leaf_proofs_and_audit_detect_tamper() {
    let pack = sample_pack();
    let proof = leaf_proof(&pack, "a").unwrap();
    let root = published_root(&pack);
    assert!(verify_leaf_proof(&pack.header(), &root, &pack.entries[0], &proof).is_ok());
    let mut bad = pack.clone();
    bad.entries[0].text = "tampered".into();
    let report = audit_leaf_sample(&bad, &root, 4, 7).unwrap();
    assert!(!report.pack_valid);
    assert!(!report.all_proofs_ok);
    let report = audit_leaf_sample(&pack, &root, 4, 7).unwrap();
    assert!(report.pack_valid);
    assert!(report.all_proofs_ok);
    assert_eq!(report.sampled_ids.len(), 4);
}

fn b64_ints(values: &[i32]) -> String {
    let mut bytes = Vec::with_capacity(values.len() * 4);
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[test]
fn dotproof_import_decodes_little_endian_int32_and_joins_texts() {
    assert_eq!(
        decode_vector_base64(&b64_ints(&[2, 0, 0])).unwrap(),
        vec![2, 0, 0]
    );
    let vectors = format!(
        "{}\n{}\n",
        serde_json::json!({"id":"a","tokens":[1,2],"vector":b64_ints(&[2,0,0])}),
        serde_json::json!({"id":"b","tokens":[1,2],"vector":b64_ints(&[1,0,0])})
    );
    let texts = "{\"id\":\"a\",\"source\":\"docs/a.md\",\"text\":\"alpha\"}\n{\"id\":\"b\",\"source\":\"docs/b.md\",\"text\":\"beta\"}\n";
    let entries = entries_from_dotproof(&vectors, texts).unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].vector, vec![2, 0, 0]);
    assert_eq!(entries[1].text, "beta");
    assert!(entries_from_dotproof(&vectors, "{\"id\":\"a\",\"text\":\"only one\"}").is_err());
    assert!(decode_vector_base64("not base64!!!").is_err());
}

#[test]
fn retrieval_audit_checks_returned_proofs_and_exact_ranking() {
    let pack = sample_pack();
    let query = [10, 0, 0];
    let (hits, _) = exact_top_k_with_ties(&pack, &query, 2).unwrap();
    let good = hits
        .iter()
        .map(|h| ClaimedHit {
            id: h.id.clone(),
            score: Some(h.score),
        })
        .collect::<Vec<_>>();
    let report = audit_retrieval(&pack, &published_root(&pack), &query, 2, &good, 3, 9).unwrap();
    assert!(report.claimed_matches_exact_top_k);
    assert!(report.returned_proofs_ok);
    assert!(report.all_proofs_ok);
    let mut bad = good.clone();
    bad[0].id = "b".into();
    let report = audit_retrieval(&pack, &published_root(&pack), &query, 2, &bad, 3, 9).unwrap();
    assert!(!report.claimed_matches_exact_top_k);
    assert!(!report.all_proofs_ok);
}

#[test]
fn real_dotproof_pack_fixture_verifies_and_audits() {
    let pack: Pack = serde_json::from_str(include_str!("../examples/quiltmesh-pack.json")).unwrap();
    let root = TrustedRoot::parse(QUILTMESH_ROOT).unwrap();
    verify_pack(&pack, &root).unwrap();
    assert_eq!(pack.model.name, "Qwen3-Embedding-0.6B");
    let query: Vec<i32> =
        serde_json::from_str(include_str!("../examples/quiltmesh-query.json")).unwrap();
    let claimed_value: serde_json::Value =
        serde_json::from_str(include_str!("../examples/quiltmesh-claimed.json")).unwrap();
    let claimed: Vec<ClaimedHit> =
        serde_json::from_value(claimed_value.get("hits").unwrap().clone()).unwrap();
    let report = audit_retrieval(&pack, &root, &query, 3, &claimed, 3, 11).unwrap();
    assert!(report.pack_valid);
    assert!(report.claimed_matches_exact_top_k);
    assert!(report.returned_proofs_ok);
    assert!(report.all_proofs_ok);
}

#[test]
fn margin_and_audit_plan_expose_boundary_risk() {
    let pack = sample_pack();
    let query = [10, 1, 0];
    let margin = retrieval_margin(&pack, &query, 2).unwrap();
    // Cosines: a = b = 20 / sqrt(4 * 101), c = 21 / sqrt(5 * 101), d = 19 / sqrt(5 * 101)
    assert_eq!(margin.ranking, RANKING);
    assert_eq!(margin.kth_score.unwrap().dot(), 10);
    assert_eq!(margin.best_excluded_score.unwrap().dot(), 21);
    assert_eq!(margin.margin_at_least.as_deref(), Some("0.060549455280"));
    assert_eq!(margin.ties_beyond_k, 0);
    let plan = plan_retrieval_audit(&pack, &query, 2, 1, 1, 7).unwrap();
    assert_eq!(plan.ranking, RANKING);
    assert_eq!(plan.returned, vec!["a", "b"]);
    assert_eq!(plan.boundary, vec!["c"]);
    assert_eq!(plan.all_targets.len(), 4);
    assert_eq!(plan.margin_at_least, margin.margin_at_least);
    assert_eq!(plan.random_population, 1);
    assert_eq!(plan.chance_samples_include_one_bad_entry, Some(1.0));
    let plan = plan_retrieval_audit(&pack, &query, 1, 1, 1, 7).unwrap();
    assert_eq!(plan.chance_samples_include_one_bad_entry, Some(0.5));
    let plan = plan_retrieval_audit(&pack, &query, 4, 1, 1, 7).unwrap();
    assert_eq!(plan.chance_samples_include_one_bad_entry, None);

    let tied = retrieval_margin(&pack, &query, 1).unwrap();
    assert_eq!(tied.margin_at_least.as_deref(), Some("0.000000000000"));
    assert_eq!(tied.ties_beyond_k, 1);
    let all = retrieval_margin(&pack, &query, 4).unwrap();
    assert_eq!(all.best_excluded_score, None);
    assert_eq!(all.margin_at_least, None);
}

fn claims(hits: &[knowledgeops_pack::retrieval::ScoredEntry]) -> Vec<ClaimedHit> {
    hits.iter()
        .map(|h| ClaimedHit {
            id: h.id.clone(),
            score: Some(h.score),
        })
        .collect()
}

fn rebuild(pack: &Pack, edit: impl Fn(&mut RawEntry)) -> Pack {
    let raw = pack
        .entries
        .iter()
        .map(|e| {
            let mut entry = RawEntry {
                id: e.id.clone(),
                source: e.source.clone(),
                text: e.text.clone(),
                vector: e.vector.clone(),
            };
            edit(&mut entry);
            entry
        })
        .collect();
    build_pack(pack.model.clone(), pack.chunking.clone(), raw).unwrap()
}

#[test]
fn rebuilt_forgery_is_refused_by_trusted_root() {
    let pack: Pack = serde_json::from_str(include_str!("../examples/quiltmesh-pack.json")).unwrap();
    let query: Vec<i32> =
        serde_json::from_str(include_str!("../examples/quiltmesh-query.json")).unwrap();
    let root = TrustedRoot::parse(QUILTMESH_ROOT).unwrap();
    let forged = rebuild(&pack, |e| {
        if e.id == "qm-shared-1" {
            e.vector = query.iter().map(|v| v * 2).collect();
        }
    });

    // The forgery is self-consistent and puts the chosen entry first.
    assert!(check_consistency(&forged).is_ok());
    let (hits, _) = exact_top_k_with_ties(&forged, &query, 3).unwrap();
    assert_eq!(hits[0].id, "qm-shared-1");
    let claimed = claims(&hits);

    let errors = verify_pack(&forged, &root).unwrap_err();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].starts_with("pack root mismatch"));
    assert!(verify_claimed_retrieval(&forged, &root, &query, 3, &claimed).is_err());

    let report = audit_leaf_sample(&forged, &root, 4, 7).unwrap();
    assert!(!report.pack_valid);
    assert!(!report.all_proofs_ok);
    let report = audit_leaf_sample(&forged, &root, 0, 7).unwrap();
    assert!(!report.all_proofs_ok);

    let report = audit_retrieval(&forged, &root, &query, 3, &claimed, 4, 7).unwrap();
    assert!(!report.pack_valid);
    assert!(!report.returned_proofs_ok);
    assert!(!report.all_proofs_ok);

    for entry in &forged.entries {
        let proof = leaf_proof(&forged, &entry.id).unwrap();
        assert!(verify_leaf_proof(&forged.header(), &root, entry, &proof).is_err());
        assert!(verify_leaf_proof(&pack.header(), &root, entry, &proof).is_err());
    }
}

#[test]
fn pack_root_covers_every_header_field() {
    let pack = sample_pack();
    let root = published_root(&pack);
    let edits: [fn(&mut Pack); 16] = [
        |p| p.format.push('x'),
        |p| p.ranking.push('x'),
        |p| p.vector_encoding.push('x'),
        |p| p.chunking = "other-chunks".into(),
        |p| p.model.name.push('x'),
        |p| p.model.weights_sha256.push('x'),
        |p| p.model.config_sha256.push('x'),
        |p| p.model.tokenizer_sha256.push('x'),
        |p| p.model.arithmetic.push('x'),
        |p| p.model.activation_bits += 1,
        |p| p.model.dimension += 1,
        |p| p.roots.entry_count -= 1,
        |p| p.roots.entry_count += 1,
        |p| p.roots.corpus_root = p.roots.leaf_root.clone(),
        |p| p.roots.vector_root = p.roots.leaf_root.clone(),
        |p| p.roots.leaf_root = p.roots.corpus_root.clone(),
    ];
    for (i, edit) in edits.iter().enumerate() {
        let mut changed = pack.clone();
        edit(&mut changed);
        assert_ne!(published_root(&changed), root, "edit {i}");
        assert!(verify_pack(&changed, &root).is_err(), "edit {i}");
    }
}

#[test]
fn changed_chunking_is_refused() {
    let mut pack = sample_pack();
    let root = published_root(&pack);
    pack.chunking = "other-chunks".into();
    assert!(check_consistency(&pack).is_ok());
    assert!(verify_pack(&pack, &root).is_err());
}

#[test]
fn inclusion_proof_is_bound_to_entry_count() {
    let raw = (0..8)
        .map(|i| entry(&format!("e{i}"), "text", &[i + 1, 0, 0]))
        .collect();
    let pack = build_pack(model(3), "test-chunks-v1".into(), raw).unwrap();
    let root = published_root(&pack);
    let proof = leaf_proof(&pack, "e0").unwrap();
    for count in [0, 1, 4, 5, 6, 7, 8, 9, usize::MAX] {
        let mut header = pack.header();
        header.roots.entry_count = count;
        let result = verify_leaf_proof(&header, &root, &pack.entries[0], &proof);
        assert_eq!(result.is_ok(), count == 8, "count {count}");
    }
    // A proof does not transfer to another position or entry.
    let mut moved = proof.clone();
    moved.index = 1;
    assert!(verify_leaf_proof(&pack.header(), &root, &pack.entries[0], &moved).is_err());
    assert!(verify_leaf_proof(&pack.header(), &root, &pack.entries[1], &proof).is_err());
}

#[test]
fn older_formats_are_refused() {
    for version in ["0.1", "0.2"] {
        let mut value = serde_json::to_value(sample_pack()).unwrap();
        value["format"] = format!("knowledgeops-exact-pack/{version}").into();
        value.as_object_mut().unwrap().remove("ranking");
        let pack: Pack = serde_json::from_value(value).unwrap();
        let errors = verify_pack(&pack, &published_root(&pack)).unwrap_err();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("unsupported format"));
    }
}

#[test]
fn other_rankings_are_refused() {
    let mut pack = sample_pack();
    pack.ranking = "dot-product".into();
    let root = published_root(&pack);
    let errors = verify_pack(&pack, &root).unwrap_err();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("unsupported ranking"));
    let proof = leaf_proof(&pack, "a").unwrap();
    let error = verify_leaf_proof(&pack.header(), &root, &pack.entries[0], &proof).unwrap_err();
    assert!(error.contains("unsupported ranking"));
}

#[test]
fn trusted_root_parsing_rejects_malformed_input() {
    let root = published_root(&sample_pack());
    assert_eq!(TrustedRoot::parse(&root.to_hex()), Ok(root));
    for bad in ["", "abcd", &"g".repeat(64), &"a".repeat(65)] {
        assert!(TrustedRoot::parse(bad).is_err());
    }
}
