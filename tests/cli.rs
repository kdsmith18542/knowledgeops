use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Published root of `examples/quiltmesh-pack.json`.
const QUILTMESH_ROOT: &str = "aba81fc76feaa164c5d4c472d1004973860fe3e6e6d1f20cd356c0a52efd33a6";
const PACK: &str = "examples/quiltmesh-pack.json";
const QUERY: &str = "examples/quiltmesh-query.json";
const CLAIMED: &str = "examples/quiltmesh-claimed.json";

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kops-pack"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap()
}

/// Every command that checks a pack or a retrieval, without `--root`.
fn checking_commands<'a>(pack: &'a str, claimed: &'a str) -> Vec<Vec<&'a str>> {
    vec![
        vec!["verify", "--pack", pack],
        vec!["query", "--pack", pack, "--query", QUERY, "--k", "3"],
        vec![
            "verify-retrieval",
            "--pack",
            pack,
            "--query",
            QUERY,
            "--k",
            "3",
            "--claimed",
            claimed,
        ],
        vec!["audit", "--pack", pack, "--samples", "4"],
        vec![
            "audit-retrieval",
            "--pack",
            pack,
            "--query",
            QUERY,
            "--k",
            "3",
            "--claimed",
            claimed,
            "--samples",
            "4",
        ],
        vec!["margin", "--pack", pack, "--query", QUERY, "--k", "3"],
        vec!["audit-plan", "--pack", pack, "--query", QUERY, "--k", "3"],
    ]
}

fn with_root<'a>(mut args: Vec<&'a str>, root: &'a str) -> Vec<&'a str> {
    args.extend(["--root", root]);
    args
}

/// Rebuild the example pack with `build` after replacing one vector, and write
/// the ranking that the forged pack produces.
fn forge(dir: &Path) -> (PathBuf, PathBuf) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |path: &str| -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(root.join(path)).unwrap()).unwrap()
    };
    let pack = read(PACK);
    let query: Vec<i64> = serde_json::from_value(read(QUERY)).unwrap();
    let doubled: Vec<i64> = query.iter().map(|v| v * 2).collect();
    let mut lines = String::new();
    for entry in pack["entries"].as_array().unwrap() {
        let vector = if entry["id"] == "qm-shared-1" {
            serde_json::json!(doubled)
        } else {
            entry["vector"].clone()
        };
        let line = serde_json::json!({
            "id": entry["id"], "source": entry["source"], "text": entry["text"], "vector": vector,
        });
        lines.push_str(&format!("{line}\n"));
    }
    std::fs::create_dir_all(dir).unwrap();
    let entries = dir.join("entries.jsonl");
    let forged = dir.join("forged.json");
    let claimed = dir.join("claimed.json");
    std::fs::write(&entries, lines).unwrap();
    let model = &pack["model"];
    let text = |field: &str| model[field].as_str().unwrap().to_string();
    let output = run(&[
        "build",
        "--entries",
        entries.to_str().unwrap(),
        "--out",
        forged.to_str().unwrap(),
        "--model-name",
        &text("name"),
        "--weights-sha256",
        &text("weights_sha256"),
        "--config-sha256",
        &text("config_sha256"),
        "--tokenizer-sha256",
        &text("tokenizer_sha256"),
        "--arithmetic",
        &text("arithmetic"),
        "--activation-bits",
        &model["activation_bits"].to_string(),
        "--dimension",
        &model["dimension"].to_string(),
        "--chunking",
        pack["chunking"].as_str().unwrap(),
    ]);
    assert!(output.status.success());

    let forged_root = run(&["root", "--pack", forged.to_str().unwrap()]);
    let forged_root = String::from_utf8(forged_root.stdout).unwrap();
    let ranking = run(&with_root(
        vec![
            "query",
            "--pack",
            forged.to_str().unwrap(),
            "--query",
            QUERY,
            "--k",
            "3",
        ],
        forged_root.trim(),
    ));
    assert!(ranking.status.success());
    let hits: serde_json::Value = serde_json::from_slice(&ranking.stdout).unwrap();
    assert_eq!(hits["hits"][0]["id"], "qm-shared-1");
    std::fs::write(&claimed, ranking.stdout).unwrap();
    (forged, claimed)
}

#[test]
fn checking_commands_accept_the_published_pack() {
    for args in checking_commands(PACK, CLAIMED) {
        let output = run(&with_root(args.clone(), QUILTMESH_ROOT));
        assert_eq!(output.status.code(), Some(0), "{args:?}");
    }
}

#[test]
fn checking_commands_require_a_root() {
    for args in checking_commands(PACK, CLAIMED) {
        let output = run(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("missing --root"));
    }
}

#[test]
fn checking_commands_refuse_a_rebuilt_forgery() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("rebuilt-forgery");
    let (forged, claimed) = forge(&dir);
    for args in checking_commands(forged.to_str().unwrap(), claimed.to_str().unwrap()) {
        let output = run(&with_root(args.clone(), QUILTMESH_ROOT));
        assert_eq!(output.status.code(), Some(1), "{args:?}");
    }
}

#[test]
fn root_prints_the_pack_root_with_a_note() {
    let output = run(&["root", "--pack", PACK]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        QUILTMESH_ROOT
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("does not show who made it"));
}
