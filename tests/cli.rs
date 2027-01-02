use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Published root of `examples/quiltmesh-pack.json`.
const QUILTMESH_ROOT: &str = "08918b652c9f1d5f7b858264c51d7f5900a663a4c388bf72c9e366210f4f577d";
const PACK: &str = "examples/quiltmesh-pack.json";
const QUERY: &str = "examples/quiltmesh-query.json";
const CLAIMED: &str = "examples/quiltmesh-claimed.json";

fn run(args: &[&str]) -> Output {
    run_with_env(args, &[])
}

fn run_with_env(args: &[&str], variables: &[(&str, &str)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kops-pack"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .envs(variables.iter().copied())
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
        vec!["certify", "--pack", pack, "--query", QUERY, "--k", "3"],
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
        vec!["entries", "--pack", pack],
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
    let output = run(&["entries", "--pack", PACK, "--root", QUILTMESH_ROOT]);
    let mut lines = String::new();
    for line in String::from_utf8(output.stdout).unwrap().lines() {
        let mut entry: serde_json::Value = serde_json::from_str(line).unwrap();
        if entry["id"] == "qm-shared-1" {
            entry["vector"] = serde_json::json!(doubled);
        }
        lines.push_str(&format!("{entry}\n"));
    }
    std::fs::create_dir_all(dir).unwrap();
    let entries = dir.join("entries.jsonl");
    let forged = dir.join("forged.json");
    let claimed = dir.join("claimed.json");
    std::fs::write(&entries, lines).unwrap();
    let model = &pack["header"]["model"];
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
        pack["header"]["chunking"].as_str().unwrap(),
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

const TEST_PUBLIC_KEY: &str = "tests/fixtures/test-only-public-key.json";
const TEST_SIGNATURE: &str = "tests/fixtures/test-only-signature.json";

fn with<'a>(mut args: Vec<&'a str>, extra: &[&'a str]) -> Vec<&'a str> {
    args.extend(extra);
    args
}

/// An empty directory for one test.
fn fresh_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn checking_commands_accept_a_signature_from_the_trusted_key() {
    let signed = ["--signature", TEST_SIGNATURE, "--trust", TEST_PUBLIC_KEY];
    for args in checking_commands(PACK, CLAIMED) {
        for args in [
            with(args.clone(), &signed),
            with_root(with(args, &signed), QUILTMESH_ROOT),
        ] {
            let output = run(&args);
            assert_eq!(output.status.code(), Some(0), "{args:?}");
        }
    }
}

#[test]
fn checking_commands_refuse_a_signature_for_another_pack() {
    let (forged, claimed) = forge(&fresh_dir("signed-forgery"));
    for args in checking_commands(forged.to_str().unwrap(), claimed.to_str().unwrap()) {
        let args = with(
            args,
            &["--signature", TEST_SIGNATURE, "--trust", TEST_PUBLIC_KEY],
        );
        let output = run(&args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(format!("{output:?}").contains("pack root mismatch"));
    }
}

#[test]
fn a_root_and_a_signature_must_both_hold() {
    let other_root = "0".repeat(64);
    let output = run(&[
        "verify",
        "--pack",
        PACK,
        "--root",
        &other_root,
        "--signature",
        TEST_SIGNATURE,
        "--trust",
        TEST_PUBLIC_KEY,
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("is not the signed pack root"));

    let dir = fresh_dir("root-and-bad-signature");
    let bad = dir.join("signature.json");
    let text = std::fs::read_to_string(TEST_SIGNATURE).unwrap();
    std::fs::write(&bad, text.replace(QUILTMESH_ROOT, &other_root)).unwrap();
    let output = run(&[
        "verify",
        "--pack",
        PACK,
        "--root",
        QUILTMESH_ROOT,
        "--signature",
        bad.to_str().unwrap(),
        "--trust",
        TEST_PUBLIC_KEY,
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Ed25519 signature is not valid"));
}

#[test]
fn incomplete_trust_options_are_refused() {
    let verify = ["verify", "--pack", PACK, "--root", QUILTMESH_ROOT];
    for extra in [
        &["--signature", TEST_SIGNATURE][..],
        &["--trust", TEST_PUBLIC_KEY],
        &["--signature"],
        &["--trust"],
        &["--root", QUILTMESH_ROOT],
    ] {
        let output = run(&with(verify.to_vec(), extra));
        assert_eq!(output.status.code(), Some(2), "{extra:?}");
        assert!(output.stdout.is_empty(), "{extra:?}");
    }
}

#[test]
fn keygen_sign_and_verify() {
    let dir = fresh_dir("keygen-sign-verify");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let keys = path("keys");
    let (private, public) = (path("keys/signing-key.json"), path("keys/public-key.json"));
    let signature = path("pack.sig.json");

    let output = run(&["keygen", "--unencrypted", "--out", &keys]);
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("NOT ENCRYPTED"));
    let secret = std::fs::read_to_string(&private).unwrap();
    let secret_json: serde_json::Value = serde_json::from_str(&secret).unwrap();
    let printed = format!("{output:?}");
    for field in ["ed25519_seed", "ml_dsa_65_seed"] {
        assert!(!printed.contains(secret_json[field].as_str().unwrap()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&private).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    // Neither key file is ever replaced, even when only one is left.
    assert_eq!(
        run(&["keygen", "--unencrypted", "--out", &keys])
            .status
            .code(),
        Some(1)
    );
    assert_eq!(std::fs::read_to_string(&private).unwrap(), secret);
    let moved = path("moved.json");
    std::fs::rename(&public, &moved).unwrap();
    assert_eq!(
        run(&["keygen", "--unencrypted", "--out", &keys])
            .status
            .code(),
        Some(1)
    );
    assert_eq!(std::fs::read_to_string(&private).unwrap(), secret);
    assert!(!Path::new(&public).exists());
    std::fs::rename(&moved, &public).unwrap();

    let sign = ["sign", "--pack", PACK, "--key", &private, "--out"];
    let output = run(&with(sign.to_vec(), &[&signature]));
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains(QUILTMESH_ROOT));
    // `--out` never replaces a file, the key itself included.
    for existing in [&signature, &private] {
        let output = run(&with(sign.to_vec(), &[existing]));
        assert_eq!(output.status.code(), Some(1));
    }
    assert_eq!(std::fs::read_to_string(&private).unwrap(), secret);

    let verify = [
        "verify",
        "--pack",
        PACK,
        "--signature",
        &signature,
        "--trust",
    ];
    let output = run(&with(verify.to_vec(), &[&public]));
    assert!(output.status.success(), "{output:?}");
    let key_id = secret_json["key_id"].as_str().unwrap();
    assert!(String::from_utf8_lossy(&output.stdout).contains(&format!("signed by key {key_id}")));
    let output = run(&with(verify.to_vec(), &[TEST_PUBLIC_KEY]));
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("not the trusted key"));
}

#[test]
fn sign_refuses_a_damaged_or_unexpected_pack() {
    let dir = fresh_dir("sign-refusals");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    assert!(run(&["keygen", "--unencrypted", "--out", &path("keys")])
        .status
        .success());
    let key = path("keys/signing-key.json");
    let damaged = path("damaged.json");
    let text = std::fs::read_to_string(PACK).unwrap();
    std::fs::write(&damaged, text.replace("manual-snippets-v1", "other")).unwrap();
    let out = path("out.json");
    let other_root = "0".repeat(64);
    for (pack, root) in [(damaged.as_str(), QUILTMESH_ROOT), (PACK, &other_root)] {
        let output = run(&[
            "sign", "--pack", pack, "--key", &key, "--out", &out, "--root", root,
        ]);
        assert_eq!(output.status.code(), Some(1));
        assert!(!Path::new(&out).exists());
    }
    let mut pack: serde_json::Value = serde_json::from_str(&text).unwrap();
    pack["entries"][0]["text"] = "changed".into();
    std::fs::write(&damaged, pack.to_string()).unwrap();
    let output = run(&["sign", "--pack", &damaged, "--key", &key, "--out", &out]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!Path::new(&out).exists());
}

#[test]
fn encrypted_keys_need_their_password() {
    const VAR: &str = "KOPS_TEST_PASSWORD";
    const PASSWORD: &str = "test-only correct password";
    let dir = fresh_dir("encrypted-key");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let (keys, private) = (path("keys"), path("keys/signing-key.json"));
    let encrypt = ["keygen", "--out", &keys, "--password-env", VAR];

    let output = run_with_env(&encrypt, &[(VAR, PASSWORD)]);
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("encrypted, keep"));
    assert!(!format!("{output:?}").contains(PASSWORD));
    let text = std::fs::read_to_string(&private).unwrap();
    assert!(text.contains("knowledgeops-encrypted-signing-key/1"));
    assert!(!text.contains("seed") && !text.contains(PASSWORD));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&private).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    let signature = path("pack.sig.json");
    let sign = [
        "sign", "--pack", PACK, "--key", &private, "--out", &signature,
    ];
    let sign_encrypted = with(sign.to_vec(), &["--password-env", VAR]);
    for (args, variables, message) in [
        (&sign[..], &[][..], "the signing key is encrypted"),
        (&sign_encrypted, &[], "is not set"),
        (&sign_encrypted, &[(VAR, "")], "is empty"),
        (&sign_encrypted, &[(VAR, "wrong")], "wrong password"),
    ] {
        let output = run_with_env(args, variables);
        assert_eq!(output.status.code(), Some(1), "{message}");
        let error = String::from_utf8_lossy(&output.stderr).to_string();
        assert!(error.contains(message), "{error}");
        assert!(!Path::new(&signature).exists());
    }
    let output = run_with_env(&sign_encrypted, &[(VAR, PASSWORD)]);
    assert!(output.status.success(), "{output:?}");
    let output = run(&[
        "verify",
        "--pack",
        PACK,
        "--signature",
        &signature,
        "--trust",
        &path("keys/public-key.json"),
    ]);
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn an_unencrypted_key_is_never_written_or_used_by_mistake() {
    const VAR: &str = "KOPS_TEST_PASSWORD";
    let dir = fresh_dir("plain-key-mistakes");
    let keys = dir.join("keys");
    let keygen = ["keygen", "--out", keys.to_str().unwrap()];
    for (extra, variables, code) in [
        (&[][..], &[][..], 2),
        (&["--password-env"], &[], 2),
        (&["--password-env", VAR, "--unencrypted"], &[(VAR, "x")], 2),
        (&["--password-env", VAR], &[], 1),
        (&["--password-env", VAR], &[(VAR, "")], 1),
    ] {
        let output = run_with_env(&with(keygen.to_vec(), extra), variables);
        assert_eq!(output.status.code(), Some(code), "{extra:?}");
        assert!(!keys.exists(), "{extra:?}");
    }

    // A password for a key that is not encrypted is refused, not ignored.
    assert!(run(&with(keygen.to_vec(), &["--unencrypted"]))
        .status
        .success());
    let out = dir.join("pack.sig.json");
    let output = run_with_env(
        &[
            "sign",
            "--pack",
            PACK,
            "--key",
            keys.join("signing-key.json").to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--password-env",
            VAR,
        ],
        &[(VAR, "x")],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("is not encrypted"));
    assert!(!out.exists());
}
