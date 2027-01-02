//! The two layouts of a pack file: the same pack and root from both, and the files
//! that must be refused.

use knowledgeops_pack::merkle::hex;
use knowledgeops_pack::pack::{
    build_pack, check_consistency, load_pack, read_entries, save_pack, upgrade_pack, verify_pack,
    ModelBinding, Pack, RawEntry, TrustedRoot, FORMAT, PREVIOUS_FORMAT,
};
use knowledgeops_pack::pack_file::PACK_FILE_FORMAT;
use knowledgeops_pack::packed::pack_vector;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const QUILTMESH_ROOT: &str = "e832253460673c880d4105faf96a86a4bd1d4f0eb99480a9584fa47ac17760da";
/// Root of the same pack in format 0.4.
const PREVIOUS_ROOT: &str = "08918b652c9f1d5f7b858264c51d7f5900a663a4c388bf72c9e366210f4f577d";
const PACKED: &str = "examples/quiltmesh-pack.json";
/// The same pack as an earlier version wrote it, in format 0.4.
const PREVIOUS: &str = "tests/fixtures/quiltmesh-pack-indented.json";

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kops-pack"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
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

/// A pack of pseudorandom vectors with at most `bits` bits in each number.
fn generated(entries: usize, dimension: usize, bits: u32) -> Pack {
    let mut state = 7 + u64::from(bits);
    let mut next = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 32) as i32
    };
    let raw = (0..entries).map(|i| {
        let mut vector: Vec<i32> = (0..dimension).map(|_| next() >> (32 - bits)).collect();
        vector[0] |= 1;
        RawEntry {
            id: format!("entry \"{i:03}\" é"),
            source: format!("docs/{i}.md"),
            text: format!("Line one\nline \\ two \u{1f980} {i}"),
            vector,
        }
    });
    let model = ModelBinding {
        name: "test-model".into(),
        weights_sha256: "1a".repeat(32),
        config_sha256: "unspecified".into(),
        tokenizer_sha256: "unspecified".into(),
        arithmetic: "test".into(),
        activation_bits: 16,
        dimension,
    };
    build_pack(model, "test".into(), raw.collect()).unwrap()
}

fn root_of(pack: &Pack) -> TrustedRoot {
    TrustedRoot::new(pack.header().pack_root())
}

fn packed_value(pack: &Pack) -> Value {
    serde_json::from_slice(&pack.to_json().unwrap()).unwrap()
}

/// What a checker with the root of `pack` says about the file `bytes`.
fn check(bytes: &[u8], root: &TrustedRoot) -> Result<Pack, String> {
    let pack = Pack::from_json(bytes)?;
    verify_pack(&pack, root).map_err(|errors| errors.join("\n"))?;
    Ok(pack)
}

#[test]
fn both_layouts_hold_the_same_pack() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let packed = repo.join(PACKED);
    let pack = load_pack(&packed).unwrap();
    assert_eq!(hex(&pack.header().pack_root()), QUILTMESH_ROOT);
    verify_pack(&pack, &TrustedRoot::parse(QUILTMESH_ROOT).unwrap()).unwrap();
    assert_eq!(pack.to_json().unwrap(), std::fs::read(&packed).unwrap());
    // The earlier pack differs in its format and index root alone.
    let mut previous = load_pack(&repo.join(PREVIOUS)).unwrap();
    previous.format = FORMAT.into();
    previous.roots.index_root = pack.roots.index_root.clone();
    assert_eq!(previous, pack);

    for bits in 1..=32 {
        let pack = generated(5, 9, bits);
        let read = check(&pack.to_json().unwrap(), &root_of(&pack)).unwrap();
        assert_eq!(read, pack, "{bits} bits");
        let indented = serde_json::to_vec_pretty(&pack).unwrap();
        assert_eq!(check(&indented, &root_of(&pack)).unwrap(), pack);
    }
}

#[test]
fn no_changed_byte_or_cut_passes() {
    let pack = generated(3, 5, 7);
    let root = root_of(&pack);
    let bytes = pack.to_json().unwrap();
    for position in 0..bytes.len() {
        for change in [1, 2, 0x20, 0x80] {
            let mut changed = bytes.clone();
            changed[position] ^= change;
            if let Ok(read) = check(&changed, &root) {
                // Only white space outside strings can differ without a difference.
                assert_eq!(read, pack, "byte {position} ^ {change}");
                assert!(bytes[position].is_ascii_whitespace());
            }
        }
    }
    // The last byte is a line break, which may be missing.
    for length in 0..bytes.len() - 1 {
        assert!(Pack::from_json(&bytes[..length]).is_err(), "{length}");
    }
    for extra in ["x", "{}", "]"] {
        assert!(Pack::from_json(&[&bytes, extra.as_bytes()].concat()).is_err());
    }
}

/// Without a root there is still the check against the roots in the file, although the
/// hashes of the entries are not stored.
#[test]
fn a_changed_entry_contradicts_the_roots_in_the_file() {
    let pack = generated(3, 5, 7);
    for (field, value, root) in [
        ("id", json!("entry \"000\" e"), "corpus_root"),
        ("source", json!("evil.md"), "corpus_root"),
        ("text", json!("changed"), "corpus_root"),
        (
            "vector",
            json!(pack_vector(&[1, 2, 3, 4, 5])),
            "vector_root",
        ),
    ] {
        let mut file = packed_value(&pack);
        file["entries"][0][field] = value;
        let changed = Pack::from_json(file.to_string().as_bytes()).unwrap();
        let errors = check_consistency(&changed).unwrap_err().join("\n");
        for root in [root, "leaf_root", "index_root"] {
            assert!(errors.contains(root), "{field}: {errors}");
        }
    }
    type Edit = fn(&mut Value);
    let edits: [Edit; 6] = [
        |f| f["entries"].as_array_mut().unwrap().swap(0, 1),
        |f| drop(f["entries"].as_array_mut().unwrap().pop()),
        |f| {
            let entry = f["entries"][0].clone();
            f["entries"].as_array_mut().unwrap().insert(0, entry);
        },
        |f| f["entries"] = json!([]),
        |f| f["header"]["roots"]["entry_count"] = json!(2),
        |f| f["header"]["roots"]["index_root"] = json!("0".repeat(64)),
    ];
    for (i, edit) in edits.iter().enumerate() {
        let mut file = packed_value(&pack);
        edit(&mut file);
        let changed = Pack::from_json(file.to_string().as_bytes()).unwrap();
        assert!(check_consistency(&changed).is_err(), "edit {i}");
    }
}

#[test]
fn unknown_repeated_and_missing_fields_are_refused() {
    let pack = generated(2, 3, 7);
    let indented = serde_json::to_value(&pack).unwrap();
    for (file, objects) in [
        (
            packed_value(&pack),
            [
                "",
                "/header",
                "/header/model",
                "/header/roots",
                "/entries/1",
            ]
            .as_slice(),
        ),
        (indented, &["", "/model", "/roots", "/entries/1"]),
    ] {
        let text = file.to_string();
        Pack::from_json(text.as_bytes()).unwrap();
        for object in objects {
            let fields = file.pointer(object).unwrap().as_object().unwrap();
            let mut extra = file.clone();
            extra.pointer_mut(object).unwrap()["note"] = json!("x");
            assert!(
                Pack::from_json(extra.to_string().as_bytes()).is_err(),
                "{object}: unknown field"
            );
            for (name, value) in fields {
                let whole = file.pointer(object).unwrap().to_string();
                let twice = format!("{{{}:{value},{}", json!(name), &whole[1..]);
                let repeated = text.replacen(&whole, &twice, 1);
                assert_ne!(repeated, text);
                let error = Pack::from_json(repeated.as_bytes()).unwrap_err();
                assert!(
                    error.contains("duplicate field"),
                    "{object} {name}: {error}"
                );

                let mut missing = file.clone();
                let fields = missing.pointer_mut(object).unwrap();
                fields.as_object_mut().unwrap().remove(name);
                let result = check(missing.to_string().as_bytes(), &root_of(&pack));
                assert!(result.is_err(), "{object} {name}: missing");
            }
        }
    }
}

#[test]
fn a_vector_has_one_form() {
    let pack = generated(2, 3, 7);
    let good = packed_value(&pack);
    for bad in [
        json!(pack.entries[0].vector),     // the earlier form
        json!(""),                         // no width
        json!("AA=="),                     // all zeros
        json!(pack_vector(&[1, 2])),       // too short
        json!(pack_vector(&[1 << 20; 4])), // too long
        json!("BCICAA=="),                 // trailing byte
        json!("BCIC"),                     // wider than needed
        json!(pack_vector(&[100, 2, 3]).trim_end_matches('=')), // no padding
        json!(format!("{} ", pack_vector(&[1, 2, 3]))), // white space
        json!(pack_vector(&[i32::MIN; 3]).replace('/', "_")), // another alphabet
    ] {
        let mut file = good.clone();
        file["entries"][0]["vector"] = bad.clone();
        let read = Pack::from_json(file.to_string().as_bytes());
        assert!(read.is_err(), "{bad}");
    }
}

/// The dimension is read before anything is authenticated.
#[test]
fn a_false_dimension_reserves_no_memory() {
    let pack = generated(1, 3, 7);
    let root = root_of(&pack);
    for dimension in [0, 1, 1 << 40, usize::MAX] {
        for vector in ["AA==", "AQ==", "AQE=", &pack_vector(&[1, 2, 3])] {
            let mut file = packed_value(&pack);
            file["header"]["model"]["dimension"] = json!(dimension);
            file["entries"][0]["vector"] = json!(vector);
            let result = check(file.to_string().as_bytes(), &root);
            assert!(result.is_err(), "{dimension} {vector}");
        }
    }
}

#[test]
fn other_layouts_are_refused() {
    let pack = generated(2, 3, 7);
    let mut file = packed_value(&pack);
    assert_eq!(file["format"], PACK_FILE_FORMAT);
    file["format"] = json!("knowledgeops-pack-file/2");
    let error = Pack::from_json(file.to_string().as_bytes()).unwrap_err();
    assert!(error.contains("unsupported pack file format"), "{error}");

    // Neither layout is read as the other.
    file["format"] = json!(pack.format);
    assert!(Pack::from_json(file.to_string().as_bytes()).is_err());
    let mut file = serde_json::to_value(&pack).unwrap();
    for format in [PACK_FILE_FORMAT, "knowledgeops-pack-file/2"] {
        file["format"] = json!(format);
        assert!(Pack::from_json(file.to_string().as_bytes()).is_err());
    }
}

#[test]
fn a_pack_that_the_file_cannot_show_is_not_saved() {
    let path = fresh_dir("unsaved-packs").join("pack.json");
    let edits: [fn(&mut Pack); 5] = [
        |p| p.entries[0].text_sha256 = "0".repeat(64),
        |p| p.entries[0].vector_sha256 = "0".repeat(64),
        |p| p.entries[0].leaf_sha256 = "0".repeat(64),
        |p| p.entries[0].vector.push(1),
        |p| p.entries[0].vector = vec![0; 3],
    ];
    for (i, edit) in edits.iter().enumerate() {
        let mut pack = generated(2, 3, 7);
        edit(&mut pack);
        assert!(save_pack(&pack, &path).is_err(), "edit {i}");
        assert!(!path.exists());
    }
}

const OWN_ROOT: &str = "does not show who made it";
const NEW_ROOT: &str = "its old root and signatures do not cover it";

/// The options that name a signature file with the test key.
fn signed(signature: &'static str) -> [&'static str; 4] {
    let key = "tests/fixtures/test-only-public-key.json";
    ["--signature", signature, "--trust", key]
}

#[test]
fn convert_upgrades_the_previous_format() {
    let dir = fresh_dir("convert");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let out = path("pack.json");
    let convert = ["convert", "--pack", PREVIOUS, "--out", &out];
    let signature = signed("tests/fixtures/test-only-signature-format-0.4.json");
    for trust in [&[][..], &["--root", PREVIOUS_ROOT], &signature] {
        let output = run(&[&convert[..], trust].concat());
        assert!(output.status.success(), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains(QUILTMESH_ROOT));
        let notes = String::from_utf8_lossy(&output.stderr);
        assert!(notes.contains(NEW_ROOT));
        assert_eq!(notes.contains(OWN_ROOT), trust.is_empty());
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let written = std::fs::read(&out).unwrap();
        assert_eq!(written, std::fs::read(repo.join(PACKED)).unwrap());

        // An existing file is never replaced, the original included.
        let output = run(&[&convert[..], trust].concat());
        assert_eq!(output.status.code(), Some(1));
        std::fs::remove_file(&out).unwrap();
    }

    // The old pack is checked against the old root, which the new one is not.
    let other = "0".repeat(64);
    let new_signature = signed("tests/fixtures/test-only-signature.json");
    for trust in [
        &["--root", &other][..],
        &["--root", QUILTMESH_ROOT],
        &new_signature,
    ] {
        let output = run(&[&convert[..], trust].concat());
        assert_eq!(output.status.code(), Some(1));
        assert!(!Path::new(&out).exists());
    }
    let damaged = path("damaged.json");
    let file: Value =
        serde_json::from_slice(include_bytes!("fixtures/quiltmesh-pack-indented.json")).unwrap();
    for field in ["text", "text_sha256", "vector_sha256", "leaf_sha256"] {
        let mut file = file.clone();
        file["entries"][0][field] = json!(other);
        std::fs::write(&damaged, file.to_string()).unwrap();
        let output = run(&["convert", "--pack", &damaged, "--out", &out]);
        assert_eq!(output.status.code(), Some(1), "{field}");
        assert!(!Path::new(&out).exists(), "{field}");
    }
    for root in ["corpus_root", "vector_root", "leaf_root"] {
        let mut file = file.clone();
        file["roots"][root] = json!(other);
        let pack = Pack::from_json(file.to_string().as_bytes()).unwrap();
        let errors = upgrade_pack(&pack, None).unwrap_err();
        assert_eq!(errors, [format!("{root} mismatch")]);
    }
    // The old index is not recomputed, but the old root covers it.
    let mut file = file.clone();
    file["roots"]["index_root"] = json!(other);
    let pack = Pack::from_json(file.to_string().as_bytes()).unwrap();
    let old_root = TrustedRoot::parse(PREVIOUS_ROOT).unwrap();
    assert!(upgrade_pack(&pack, Some(&old_root)).is_err());
}

#[test]
fn the_previous_format_is_refused_with_advice() {
    for args in [
        &["verify", "--pack", PREVIOUS, "--root", PREVIOUS_ROOT][..],
        &["verify", "--pack", PREVIOUS, "--root", QUILTMESH_ROOT],
        &["entries", "--pack", PREVIOUS, "--root", PREVIOUS_ROOT],
        &["root", "--pack", PREVIOUS],
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(1));
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains("upgrade the pack with convert"), "{error}");
        assert!(!error.contains("index_root"), "{error}");
    }
    // Only that format can be upgraded.
    for format in [FORMAT, "knowledgeops-exact-pack/0.3", "other"] {
        let mut pack = generated(2, 3, 7);
        pack.format = format.into();
        assert!(upgrade_pack(&pack, None).is_err(), "{format}");
    }
    let mut pack = generated(2, 3, 7);
    pack.format = PREVIOUS_FORMAT.into();
    assert_eq!(upgrade_pack(&pack, None).unwrap(), generated(2, 3, 7));
}

#[test]
fn convert_keeps_a_current_pack_and_its_root() {
    let dir = fresh_dir("convert-current");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let (indented, out) = (path("indented.json"), path("pack.json"));
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let pack = load_pack(&repo.join(PACKED)).unwrap();
    std::fs::write(&indented, serde_json::to_vec_pretty(&pack).unwrap()).unwrap();
    let signature = signed("tests/fixtures/test-only-signature.json");
    for trust in [&[][..], &["--root", QUILTMESH_ROOT], &signature] {
        let convert = ["convert", "--pack", &indented, "--out", &out];
        let output = run(&[&convert[..], trust].concat());
        assert!(output.status.success(), "{output:?}");
        let notes = String::from_utf8_lossy(&output.stderr);
        assert!(!notes.contains(NEW_ROOT));
        assert_eq!(notes.contains(OWN_ROOT), trust.is_empty());
        let written = std::fs::read(&out).unwrap();
        assert_eq!(written, std::fs::read(repo.join(PACKED)).unwrap());
        std::fs::remove_file(&out).unwrap();
    }
    let convert = ["convert", "--pack", &indented, "--out", &out];
    let output = run(&[&convert[..], &["--root", PREVIOUS_ROOT]].concat());
    assert_eq!(output.status.code(), Some(1));
    assert!(!Path::new(&out).exists());
}

#[test]
fn entries_can_be_built_into_the_same_pack() {
    let dir = fresh_dir("entries");
    let entries = dir.join("entries.jsonl");
    let output = run(&["entries", "--pack", PACKED, "--root", QUILTMESH_ROOT]);
    assert!(output.status.success(), "{output:?}");
    std::fs::write(&entries, &output.stdout).unwrap();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let pack = load_pack(&repo.join(PACKED)).unwrap();
    let rebuilt = build_pack(
        pack.model.clone(),
        pack.chunking.clone(),
        read_entries(&entries).unwrap(),
    );
    assert_eq!(rebuilt.unwrap(), pack);
    let output = run(&["entries", "--pack", PACKED, "--root", &"0".repeat(64)]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
}
