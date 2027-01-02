//! Packs, claims and command lines that are well formed but must be refused.

use knowledgeops_pack::index::index_root;
use knowledgeops_pack::merkle::{hash_domain, hex, merkle_root, parse_hex};
use knowledgeops_pack::pack::{
    build_pack, leaf_proof, load_pack, model_digest, verify_leaf_proof, verify_pack, Entry,
    ModelBinding, Pack, RawEntry, TrustedRoot,
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const QUILTMESH_ROOT: &str = "08918b652c9f1d5f7b858264c51d7f5900a663a4c388bf72c9e366210f4f577d";
const PACK: &str = "examples/quiltmesh-pack.json";
const QUERY: &str = "examples/quiltmesh-query.json";
const MINI: &str = "examples/mini-pack-entries.jsonl";

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kops-pack"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// An empty directory for one test.
fn fresh_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn model() -> ModelBinding {
    ModelBinding {
        name: "test-model".into(),
        weights_sha256: "1a".repeat(32),
        config_sha256: "unspecified".into(),
        tokenizer_sha256: "3c".repeat(32),
        arithmetic: "test".into(),
        activation_bits: 16,
        dimension: 2,
    }
}

fn raw(id: &str) -> RawEntry {
    RawEntry {
        id: id.into(),
        source: format!("{id}.md"),
        text: id.into(),
        vector: vec![1, id.len() as i32],
    }
}

fn pack() -> Pack {
    let entries = ["a", "b", "c"].map(raw).to_vec();
    build_pack(model(), "test".into(), entries).unwrap()
}

type Edit<T> = (fn(&mut T), &'static str);

/// Recompute every hash after an edit, as a maker with other tools could.
fn reseal(pack: &mut Pack) {
    let digest = model_digest(&pack.model);
    let corpus = |e: &Entry| {
        let parts = [e.id.as_bytes(), e.source.as_bytes(), e.text.as_bytes()];
        hash_domain("knowledgeops:corpus-leaf:v1", &parts)
    };
    let vector = |e: &Entry| {
        let bytes: Vec<u8> = e.vector.iter().flat_map(|v| v.to_le_bytes()).collect();
        let parts = [e.id.as_bytes(), &digest, &bytes];
        hash_domain("knowledgeops:vector-leaf:v1", &parts)
    };
    for entry in &mut pack.entries {
        let parts = [corpus(entry), vector(entry)];
        let leaf = hash_domain("knowledgeops:entry-leaf:v1", &[&parts[0], &parts[1]]);
        entry.leaf_sha256 = hex(&leaf);
    }
    let root = |leaves: Vec<[u8; 32]>| hex(&merkle_root(&leaves));
    pack.roots.corpus_root = root(pack.entries.iter().map(corpus).collect());
    pack.roots.vector_root = root(pack.entries.iter().map(vector).collect());
    let leaves = pack.entries.iter().map(|e| parse_hex(&e.leaf_sha256));
    pack.roots.leaf_root = root(leaves.map(Option::unwrap).collect());
    pack.roots.index_root = hex(&index_root(&pack.entries, &pack.model));
    pack.roots.entry_count = pack.entries.len();
}

fn own_root(pack: &Pack) -> TrustedRoot {
    TrustedRoot::new(pack.header().pack_root())
}

#[test]
fn verify_is_as_strict_as_build() {
    let mut same = pack();
    reseal(&mut same);
    assert_eq!(same, pack(), "reseal computes the hashes that build does");

    let edits: [Edit<Pack>; 6] = [
        (|p| p.entries[0].id.clear(), "entry id is empty"),
        (
            |p| p.entries.swap(0, 1),
            "not in id order: b comes before a",
        ),
        (|p| p.entries.clear(), "pack has no entries"),
        (
            |p| p.model.weights_sha256 = "qwen3".into(),
            "weights_sha256",
        ),
        (|p| p.model.config_sha256.clear(), "config_sha256"),
        (
            |p| p.model.tokenizer_sha256 = "3C".repeat(32),
            "tokenizer_sha256",
        ),
    ];
    for (edit, message) in edits {
        let mut changed = pack();
        edit(&mut changed);
        reseal(&mut changed);
        let result = verify_pack(&changed, &own_root(&changed));
        let Err(errors) = result else {
            panic!("accepted: {message}");
        };
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains(message), "{errors:?}");
    }
}

/// Only the indented file layout can state vectors of different lengths.
#[test]
fn vectors_of_different_lengths_are_refused() {
    for (entry, change) in [(0, 1), (0, -1), (1, 1), (1, -1)] {
        let mut pack = pack();
        let root = own_root(&pack);
        let vector = &mut pack.entries[entry].vector;
        vector.resize(vector.len().wrapping_add_signed(change), 1);
        let errors = verify_pack(&pack, &root).unwrap_err().join("\n");
        assert!(errors.contains("vector length"), "{errors}");
    }
}

#[test]
fn an_inclusion_proof_needs_an_id_and_valid_model_hashes() {
    let edits: [fn(&mut Pack); 2] = [
        |p| p.entries[0].id.clear(),
        |p| p.model.weights_sha256 = "qwen3".into(),
    ];
    for (i, edit) in edits.iter().enumerate() {
        let mut changed = pack();
        edit(&mut changed);
        reseal(&mut changed);
        let entry = &changed.entries[0];
        let proof = leaf_proof(&changed, &entry.id).unwrap();
        let result = verify_leaf_proof(&changed.header(), &own_root(&changed), entry, &proof);
        assert!(result.is_err(), "edit {i}");
    }
}

#[test]
fn build_refuses_a_pack_without_entries() {
    assert!(build_pack(model(), "test".into(), Vec::new()).is_err());
    let dir = fresh_dir("empty-build");
    let (entries, out) = (dir.join("entries.jsonl"), dir.join("pack.json"));
    std::fs::write(&entries, "\n").unwrap();
    let (entries, out_arg) = (entries.to_str().unwrap(), out.to_str().unwrap());
    let args = ["build", "--entries", entries, "--dimension", "3", "--out"];
    let output = run(&[&args[..], &[out_arg]].concat());
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("no entries"));
    assert!(!out.exists());
}

#[test]
fn build_takes_only_sha256_hashes_for_the_model() {
    let dir = fresh_dir("model-hashes");
    let out = dir.join("pack.json");
    let build = ["build", "--entries", MINI, "--out", out.to_str().unwrap()];
    for option in ["--weights-sha256", "--config-sha256", "--tokenizer-sha256"] {
        for bad in ["", "banana", &"g".repeat(64), &"a".repeat(63)] {
            let output = run(&[&build[..], &[option, bad]].concat());
            assert_eq!(output.status.code(), Some(1), "{option} {bad:?}");
            assert!(stderr(&output).contains(option));
            assert!(!out.exists());
        }
    }
    let upper = "AB".repeat(32);
    let options = ["--weights-sha256", &upper, "--config-sha256", "unspecified"];
    let output = run(&[&build[..], &options].concat());
    assert!(output.status.success(), "{}", stderr(&output));
    let pack = load_pack(&out).unwrap();
    assert_eq!(pack.model.weights_sha256, "ab".repeat(32));
    assert_eq!(pack.model.config_sha256, "unspecified");
    assert_eq!(pack.model.tokenizer_sha256, "unspecified");
}

/// Commands that succeed with these options, except for files they would write.
fn complete_commands(out: &str) -> Vec<Vec<String>> {
    let claim = "examples/quiltmesh-claimed.json";
    [
        format!("build --entries {MINI} --out {out}"),
        format!("root --pack {PACK}"),
        format!("convert --pack {PACK} --out {out}"),
        format!("entries --pack {PACK} --root {QUILTMESH_ROOT}"),
        format!("keygen --out {out} --unencrypted"),
        format!("sign --pack {PACK} --key {out} --out {out}"),
        format!("verify --pack {PACK} --root {QUILTMESH_ROOT}"),
        format!("query --pack {PACK} --root {QUILTMESH_ROOT} --query {QUERY} --k 3"),
        format!("verify-retrieval --pack {PACK} --root {QUILTMESH_ROOT} --query {QUERY} --k 3 --claimed {claim}"),
        format!("certify --pack {PACK} --root {QUILTMESH_ROOT} --query {QUERY} --k 3"),
        format!("verify-certificate --certificate {PACK} --root {QUILTMESH_ROOT} --query {QUERY} --k 3"),
        format!("audit --pack {PACK} --root {QUILTMESH_ROOT} --samples 1"),
        format!("audit-start --pack {PACK} --root {QUILTMESH_ROOT} --samples 1 --out {out}"),
        format!("audit-finish --pack {PACK} --root {QUILTMESH_ROOT} --challenge {out} --vectors {out}"),
        format!("import-dotproof --vectors {out} --texts {out} --out {out}"),
        format!("audit-retrieval --pack {PACK} --root {QUILTMESH_ROOT} --query {QUERY} --k 3 --claimed {claim} --samples 1"),
        "bounds --entries 10 --corrupted 1".into(),
        format!("margin --pack {PACK} --root {QUILTMESH_ROOT} --query {QUERY} --k 3"),
        format!("audit-plan --pack {PACK} --root {QUILTMESH_ROOT} --query {QUERY} --k 3"),
    ]
    .map(|command| command.split(' ').map(String::from).collect())
    .to_vec()
}

#[test]
fn every_command_refuses_mistaken_options() {
    let out = fresh_dir("mistaken-options").join("out");
    for command in complete_commands(out.to_str().unwrap()) {
        let command: Vec<&str> = command.iter().map(String::as_str).collect();
        for extra in [
            &["--sede", "7"][..],
            &["stray"],
            &["--unknown-flag"],
            &command[1..3],
            &["--seed"],
        ] {
            let args = [&command[..], extra].concat();
            let output = run(&args);
            assert_eq!(output.status.code(), Some(2), "{args:?}");
            assert!(output.stdout.is_empty(), "{args:?}");
            assert!(stderr(&output).contains("unknown, repeated or incomplete"));
            assert!(!out.exists(), "{args:?}");
        }
    }
}

/// What `query` prints, checked by `verify-retrieval` and `audit-retrieval` after
/// an edit. Returns their exit codes and messages.
fn check_claim(
    dir: &Path,
    claimed_k: &str,
    k: &str,
    edit: impl Fn(&mut Value),
) -> [(Option<i32>, String); 2] {
    let search = [
        "--pack",
        PACK,
        "--root",
        QUILTMESH_ROOT,
        "--query",
        QUERY,
        "--k",
        claimed_k,
    ];
    let output = run(&[&["query"][..], &search].concat());
    assert!(output.status.success());
    let mut claim: Value = serde_json::from_slice(&output.stdout).unwrap();
    edit(&mut claim);
    let path = dir.join("claim.json");
    std::fs::write(&path, claim.to_string()).unwrap();
    let mut search = search.to_vec();
    *search.last_mut().unwrap() = k;
    search.extend(["--claimed", path.to_str().unwrap()]);
    [
        run(&[&["verify-retrieval"][..], &search].concat()),
        run(&[&["audit-retrieval", "--samples", "1"][..], &search].concat()),
    ]
    .map(|output| {
        let text = String::from_utf8_lossy(&output.stdout).into_owned() + &stderr(&output);
        (output.status.code(), text)
    })
}

#[test]
fn every_field_of_a_claim_is_checked() {
    let dir = fresh_dir("claims");
    for (code, text) in check_claim(&dir, "3", "3", |_| ()) {
        assert_eq!(code, Some(0), "{text}");
    }
    let edits: [Edit<Value>; 14] = [
        (|c| c["hits"][0]["source"] = json!("evil.md"), "source"),
        (|c| remove(&mut c["hits"][0], "source"), "source"),
        (|c| remove(&mut c["hits"][0], "score"), "score"),
        (|c| c["hits"][0]["score"] = Value::Null, "score"),
        (|c| c["hits"][0]["note"] = json!("x"), "note"),
        (|c| c["ties_beyond_k"] = json!(1), "ties_beyond_k"),
        (|c| c["pack_root"] = json!("0".repeat(64)), "pack_root"),
        (
            |c| c["query_vector_sha256"] = json!("0".repeat(64)),
            "query_vector_sha256",
        ),
        (|c| c["k"] = json!(4), "k: expected 3, claimed 4"),
        (|c| c["ranking"] = json!("dot-product"), "ranking"),
        (|c| remove(c, "pack_root"), "pack_root"),
        (|c| remove(c, "k"), "missing field `k`"),
        (|c| remove(c, "format"), "unsupported claim format"),
        (|c| *c = c["hits"].take(), "unsupported claim format"),
    ];
    for (i, (edit, message)) in edits.into_iter().enumerate() {
        for (code, text) in check_claim(&dir, "3", "3", edit) {
            assert_eq!(code, Some(1), "edit {i}: {text}");
            assert!(text.contains(message), "edit {i}: {text}");
        }
    }
}

fn remove(value: &mut Value, field: &str) {
    value.as_object_mut().unwrap().remove(field);
}

/// The pack has four entries, so the hits are the same for every k from 4 up.
#[test]
fn a_claim_for_another_k_is_refused() {
    let dir = fresh_dir("claim-k");
    for (code, text) in check_claim(&dir, "4", "5", |_| ()) {
        assert_eq!(code, Some(1));
        assert!(text.contains("k: expected 5, claimed 4"), "{text}");
    }
}
