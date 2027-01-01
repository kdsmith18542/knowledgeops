use base64::Engine;
use knowledgeops_pack::audit::{audit_leaf_sample, audit_retrieval};
use knowledgeops_pack::dotproof::{decode_vector_base64, entries_from_dotproof};
use knowledgeops_pack::pack::{
    build_pack, leaf_proof, verify_leaf_proof, verify_pack, ModelBinding, RawEntry,
};
use knowledgeops_pack::retrieval::{
    exact_dot, exact_top_k_with_ties, verify_claimed_retrieval, ClaimedHit,
};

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

fn sample_pack() -> knowledgeops_pack::pack::Pack {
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
    assert!(verify_pack(&pack).is_ok());
    let json = serde_json::to_string(&pack).unwrap();
    let round: knowledgeops_pack::pack::Pack = serde_json::from_str(&json).unwrap();
    assert_eq!(pack, round);
    assert!(verify_pack(&round).is_ok());
}

#[test]
fn verify_detects_text_and_vector_tampering() {
    let mut pack = sample_pack();
    pack.entries[0].text = "tampered".into();
    assert!(verify_pack(&pack).is_err());
    let mut pack = sample_pack();
    pack.entries[0].vector[0] = 99;
    assert!(verify_pack(&pack).is_err());
    let mut pack = sample_pack();
    pack.entries[0].id = "z".into();
    assert!(verify_pack(&pack).is_err());
}

#[test]
fn exact_dot_and_ranking_are_exact_with_tie_break() {
    assert_eq!(exact_dot(&[2, 3], &[4, -1]).unwrap(), 5);
    let pack = sample_pack();
    let (hits, ties) = exact_top_k_with_ties(&pack, &[10, 0, 0], 2).unwrap();
    assert_eq!(
        hits.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(),
        vec!["a", "c"]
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
            score: Some(h.score.to_string()),
        })
        .collect::<Vec<_>>();
    assert!(verify_claimed_retrieval(&pack, &query, 2, &ok).is_ok());
    let mut bad = ok.clone();
    bad.swap(0, 1);
    assert!(verify_claimed_retrieval(&pack, &query, 2, &bad).is_err());
}

#[test]
fn leaf_proofs_and_audit_detect_tamper() {
    let pack = sample_pack();
    let proof = leaf_proof(&pack, "a").unwrap();
    assert!(verify_leaf_proof(&pack, "a", &proof).is_ok());
    let mut bad = pack.clone();
    bad.entries[0].text = "tampered".into();
    let report = audit_leaf_sample(&bad, 4, 7).unwrap();
    assert!(!report.pack_valid);
    assert!(!report.all_proofs_ok);
    let report = audit_leaf_sample(&pack, 4, 7).unwrap();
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
            score: Some(h.score.to_string()),
        })
        .collect::<Vec<_>>();
    let report = audit_retrieval(&pack, &query, 2, &good, 3, 9).unwrap();
    assert!(report.claimed_matches_exact_top_k);
    assert!(report.returned_proofs_ok);
    assert!(report.all_proofs_ok);
    let mut bad = good.clone();
    bad[0].id = "b".into();
    let report = audit_retrieval(&pack, &query, 2, &bad, 3, 9).unwrap();
    assert!(!report.claimed_matches_exact_top_k);
    assert!(!report.all_proofs_ok);
}

#[test]
fn real_dotproof_pack_fixture_verifies_and_audits() {
    let pack: knowledgeops_pack::pack::Pack =
        serde_json::from_str(include_str!("../examples/quiltmesh-pack.json")).unwrap();
    verify_pack(&pack).unwrap();
    assert_eq!(pack.model.name, "Qwen3-Embedding-0.6B");
    let query: Vec<i32> =
        serde_json::from_str(include_str!("../examples/quiltmesh-query.json")).unwrap();
    let claimed_value: serde_json::Value =
        serde_json::from_str(include_str!("../examples/quiltmesh-claimed.json")).unwrap();
    let claimed: Vec<ClaimedHit> =
        serde_json::from_value(claimed_value.get("hits").unwrap().clone()).unwrap();
    let report = audit_retrieval(&pack, &query, 3, &claimed, 3, 11).unwrap();
    assert!(report.pack_valid);
    assert!(report.claimed_matches_exact_top_k);
    assert!(report.returned_proofs_ok);
    assert!(report.all_proofs_ok);
}

#[test]
fn margin_and_audit_plan_expose_boundary_risk() {
    let pack = sample_pack();
    let query = [10, 1, 0];
    let margin = knowledgeops_pack::policy::retrieval_margin(&pack, &query, 2).unwrap();
    // scores: c=21, a=20, d=19, b=10
    assert_eq!(margin.kth_score, Some(20));
    assert_eq!(margin.best_excluded_score, Some(19));
    assert_eq!(margin.margin, Some(1));
    let plan = knowledgeops_pack::policy::plan_retrieval_audit(&pack, &query, 2, 1, 1, 7).unwrap();
    assert_eq!(plan.returned, vec!["c", "a"]);
    assert_eq!(plan.boundary, vec!["d"]);
    assert_eq!(plan.all_targets.len(), 4);
    assert_eq!(plan.query_margin.as_deref(), Some("1"));
}
