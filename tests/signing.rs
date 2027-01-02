//! Publisher signatures: key and signature files, and what each check refuses.

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use ed25519_dalek::Signer as _;
use knowledgeops_pack::merkle::{hex, parse_hex};
use knowledgeops_pack::pack::{load_pack, verify_pack, TrustedRoot};
use knowledgeops_pack::signing::{
    PackSignature, PublicKey, SigningKey, ENCRYPTED_SIGNING_KEY_FORMAT, PACK_SIGNATURE_DOMAIN,
    SIGNING_KEY_FORMAT,
};
use ml_dsa::MlDsa65;
use serde_json::Value;
use std::path::Path;

/// Published root of `examples/quiltmesh-pack.json`.
const QUILTMESH_ROOT: &str = "e832253460673c880d4105faf96a86a4bd1d4f0eb99480a9584fa47ac17760da";
/// Made with OpenSSL from the seeds in [`test_key`], not with this crate.
const PEER_PUBLIC_KEY: &[u8] = include_bytes!("fixtures/test-only-public-key.json");
const PEER_SIGNATURE: &[u8] = include_bytes!("fixtures/test-only-signature.json");

/// The same key encrypted with OpenSSL's Argon2id and AES-256-GCM.
const PEER_ENCRYPTED_KEY: &[u8] = include_bytes!("fixtures/test-only-encrypted-signing-key.json");
const PASSWORD: &[u8] = b"test-only password";

const ED25519_SEED: [u8; 32] = [1; 32];
const ML_DSA_65_SEED: [u8; 32] = [2; 32];

fn test_key() -> SigningKey {
    SigningKey::from_seeds(&ED25519_SEED, &ML_DSA_65_SEED)
}

fn root() -> [u8; 32] {
    parse_hex(QUILTMESH_ROOT).unwrap()
}

fn json(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap()
}

/// The error from parsing and verifying `signature` against the test key.
fn refusal(signature: &Value) -> String {
    PackSignature::from_json(signature.to_string().as_bytes())
        .and_then(|s| s.verify(test_key().public_key()))
        .unwrap_err()
}

/// Sign arbitrary bytes with both halves of the test key.
fn sign_raw(message: &[u8], context: &[u8], root: &[u8; 32]) -> Value {
    let ed25519 = ed25519_dalek::SigningKey::from_bytes(&ED25519_SEED).sign(message);
    let ml_dsa_65 = ml_dsa::SigningKey::<MlDsa65>::from_seed(&ML_DSA_65_SEED.into())
        .expanded_key()
        .sign_deterministic(message, context)
        .unwrap();
    let mut out = json(PEER_SIGNATURE);
    out["pack_root"] = hex(root).into();
    out["ed25519"] = BASE64.encode(ed25519.to_bytes()).into();
    out["ml_dsa_65"] = BASE64.encode(ml_dsa_65.encode()).into();
    out
}

fn message(domain: &str, key_id: &[u8; 32], root: &[u8; 32]) -> Vec<u8> {
    [domain.as_bytes(), &[0], key_id, root].concat()
}

fn flip(value: &mut Value, index: usize) {
    let mut bytes = BASE64.decode(value.as_str().unwrap()).unwrap();
    bytes[index] ^= 1;
    *value = BASE64.encode(bytes).into();
}

#[test]
fn a_signature_authenticates_its_pack() {
    let pack = load_pack(Path::new("examples/quiltmesh-pack.json")).unwrap();
    let signature = test_key()
        .sign_pack_root(pack.header().pack_root())
        .unwrap();
    let signature = PackSignature::from_json(&signature.to_json()).unwrap();
    let trusted = signature.verify(test_key().public_key()).unwrap();
    assert_eq!(trusted.to_hex(), QUILTMESH_ROOT);
    verify_pack(&pack, &trusted).unwrap();

    let mut altered = pack;
    altered.chunking.push('x');
    assert!(verify_pack(&altered, &trusted).is_err());
}

#[test]
fn files_made_by_another_implementation_verify() {
    let public = PublicKey::from_json(PEER_PUBLIC_KEY).unwrap();
    assert_eq!(&public, test_key().public_key());
    let trusted = PackSignature::from_json(PEER_SIGNATURE)
        .unwrap()
        .verify(&public)
        .unwrap();
    assert_eq!(trusted, TrustedRoot::new(root()));
}

#[test]
fn ml_dsa_signing_is_hedged() {
    let key = test_key();
    let (a, b) = (
        json(&key.sign_pack_root(root()).unwrap().to_json()),
        json(&key.sign_pack_root(root()).unwrap().to_json()),
    );
    assert_eq!(a["ed25519"], b["ed25519"]);
    assert_ne!(a["ml_dsa_65"], b["ml_dsa_65"]);
}

#[test]
fn another_key_is_refused() {
    let signature = SigningKey::generate()
        .unwrap()
        .sign_pack_root(root())
        .unwrap();
    let error = signature.verify(test_key().public_key()).unwrap_err();
    assert!(error.contains("not the trusted key"), "{error}");

    let mut relabelled = json(&signature.to_json());
    relabelled["key_id"] = test_key().public_key().id_hex().into();
    assert!(refusal(&relabelled).contains("Ed25519 signature is not valid"));
}

#[test]
fn each_half_is_required_to_be_valid() {
    for (field, name, len) in [("ed25519", "Ed25519", 64), ("ml_dsa_65", "ML-DSA-65", 3309)] {
        for index in [0, len / 2, len - 1] {
            let mut signature = json(PEER_SIGNATURE);
            flip(&mut signature[field], index);
            let error = refusal(&signature);
            assert_eq!(error, format!("{name} signature is not valid"), "{index}");
        }
    }
}

#[test]
fn halves_from_different_keys_do_not_combine() {
    for (ed25519, ml_dsa_65, name) in [
        ([9; 32], ML_DSA_65_SEED, "Ed25519"),
        (ED25519_SEED, [9; 32], "ML-DSA-65"),
    ] {
        let mixed = SigningKey::from_seeds(&ed25519, &ml_dsa_65);
        assert_ne!(mixed.public_key().id(), test_key().public_key().id());
        let mixed = json(&mixed.sign_pack_root(root()).unwrap().to_json());
        let mut signature = json(PEER_SIGNATURE);
        let field = if name == "Ed25519" {
            "ed25519"
        } else {
            "ml_dsa_65"
        };
        signature[field] = mixed[field].clone();
        assert_eq!(
            refusal(&signature),
            format!("{name} signature is not valid")
        );
    }
}

#[test]
fn the_signature_binds_purpose_key_and_root() {
    let id = test_key().public_key().id();
    let domain = PACK_SIGNATURE_DOMAIN;
    let good = message(domain, &id, &root());
    let verify = |signature: &Value| {
        PackSignature::from_json(signature.to_string().as_bytes())
            .unwrap()
            .verify(test_key().public_key())
    };
    verify(&sign_raw(&good, domain.as_bytes(), &root())).unwrap();

    let other = "knowledgeops:other-statement:v1";
    for (case, signature) in [
        (
            "purpose",
            sign_raw(&message(other, &id, &root()), other.as_bytes(), &root()),
        ),
        (
            "key id",
            sign_raw(
                &message(domain, &[0; 32], &root()),
                domain.as_bytes(),
                &root(),
            ),
        ),
        ("root", sign_raw(&good, domain.as_bytes(), &[0; 32])),
        ("bare root", sign_raw(&root(), domain.as_bytes(), &root())),
    ] {
        assert!(verify(&signature).is_err(), "{case}");
    }
    // The ML-DSA context separates purposes on its own.
    for context in [other.as_bytes(), b""] {
        let error = verify(&sign_raw(&good, context, &root())).unwrap_err();
        assert_eq!(error, "ML-DSA-65 signature is not valid");
    }
}

#[test]
fn malformed_files_are_refused() {
    type Parse = fn(&[u8]) -> Result<(), String>;
    let secret = test_key().to_json();
    let files: [(&[u8], Parse, &[&str]); 4] = [
        (
            PEER_SIGNATURE,
            |b| PackSignature::from_json(b).map(drop),
            &["ed25519", "ml_dsa_65"],
        ),
        (
            PEER_PUBLIC_KEY,
            |b| PublicKey::from_json(b).map(drop),
            &["ed25519", "ml_dsa_65"],
        ),
        (
            &secret,
            |b| SigningKey::from_json(b).map(drop),
            &["ed25519_seed", "ml_dsa_65_seed"],
        ),
        (
            PEER_ENCRYPTED_KEY,
            |b| SigningKey::from_encrypted_json(b, PASSWORD).map(drop),
            &["salt", "nonce", "ciphertext"],
        ),
    ];
    for (bytes, parse, encoded) in files {
        parse(bytes).unwrap();
        let good = json(bytes);
        let refused = |value: &Value, case: &str| {
            assert!(parse(value.to_string().as_bytes()).is_err(), "{case}");
        };
        let object = good.as_object().unwrap();
        for field in object.keys() {
            let mut bad = good.clone();
            bad.as_object_mut().unwrap().remove(field);
            refused(&bad, &format!("missing {field}"));
            bad[field] = Value::Null;
            refused(&bad, &format!("null {field}"));
            bad[field] = "".into();
            refused(&bad, &format!("empty {field}"));

            let text = String::from_utf8(bytes.to_vec()).unwrap();
            let repeated = text.replacen('{', &format!("{{\"{field}\": {},", good[field]), 1);
            assert!(parse(repeated.as_bytes()).is_err(), "repeated {field}");
        }
        for field in encoded {
            let value = good[*field].as_str().unwrap();
            let raw = BASE64.decode(value).unwrap();
            let longer = [&raw[..], &[0]].concat();
            for (case, text) in [
                ("short", BASE64.encode(&raw[1..])),
                ("long", BASE64.encode(longer)),
                ("not base64", format!("!{}", &value[1..])),
                ("padded with space", format!("{value} ")),
            ] {
                let mut bad = good.clone();
                bad[*field] = text.into();
                refused(&bad, &format!("{case} {field}"));
            }
        }
        let mut bad = good.clone();
        bad["public_key"] = "x".into();
        refused(&bad, "unknown field");
        let mut bad = good.clone();
        bad["format"] = "knowledgeops-other/1".into();
        refused(&bad, "unknown format");
        refused(&object.values().cloned().collect(), "array");
        assert!(parse(&[bytes, b"{}"].concat()).is_err(), "trailing data");
        assert!(parse(b"").is_err(), "empty file");
    }
}

#[test]
fn keys_must_match_their_key_id() {
    let secret = test_key().to_json();
    let other = SigningKey::from_seeds(&[9; 32], &ML_DSA_65_SEED);
    for field in ["key_id", "ed25519"] {
        let mut public = json(PEER_PUBLIC_KEY);
        public[field] = json(&other.public_key().to_json())[field].clone();
        assert!(PublicKey::from_json(public.to_string().as_bytes()).is_err());
    }
    for field in ["key_id", "ed25519_seed"] {
        let mut signing = json(&secret);
        signing[field] = json(&other.to_json())[field].clone();
        assert!(SigningKey::from_json(signing.to_string().as_bytes()).is_err());
    }
}

#[test]
fn weak_ed25519_keys_are_refused() {
    let mut identity = [0; 32];
    identity[0] = 1;
    let mut public = json(PEER_PUBLIC_KEY);
    public["ed25519"] = BASE64.encode(identity).into();
    let error = PublicKey::from_json(public.to_string().as_bytes()).unwrap_err();
    assert_eq!(error, "ed25519 is not a valid public key");
}

#[test]
fn debug_output_does_not_show_the_private_key() {
    let key = test_key();
    assert_eq!(
        format!("{key:?}"),
        format!("SigningKey({})", key.public_key().id_hex())
    );
}

#[test]
fn encrypted_keys_open_with_their_password() {
    let key = SigningKey::from_encrypted_json(PEER_ENCRYPTED_KEY, PASSWORD).unwrap();
    assert_eq!(key.to_json(), test_key().to_json());

    let (a, b) = (
        test_key().to_encrypted_json(PASSWORD).unwrap(),
        test_key().to_encrypted_json(PASSWORD).unwrap(),
    );
    for field in ["salt", "nonce", "ciphertext"] {
        assert_ne!(json(&a)[field], json(&b)[field], "{field}");
    }
    let key = SigningKey::from_encrypted_json(&a, PASSWORD).unwrap();
    assert_eq!(key.to_json(), test_key().to_json());
}

#[test]
fn a_wrong_password_or_an_edited_key_file_is_refused() {
    const REFUSED: &str = "wrong password, or the signing key file was changed";
    let open = |file: &Value, password: &[u8]| {
        SigningKey::from_encrypted_json(file.to_string().as_bytes(), password).unwrap_err()
    };
    let good = json(PEER_ENCRYPTED_KEY);
    assert_eq!(open(&good, b"test-only Password"), REFUSED);
    assert_eq!(open(&good, b""), "the password is empty");
    assert!(test_key().to_encrypted_json(b"").is_err());

    for (field, index) in [
        ("salt", 0),
        ("nonce", 11),
        ("ciphertext", 0),
        ("ciphertext", 79),
    ] {
        let mut bad = good.clone();
        flip(&mut bad[field], index);
        assert_eq!(open(&bad, PASSWORD), REFUSED, "{field}");
    }
    let mut bad = good.clone();
    bad["key_id"] = "0".repeat(64).into();
    assert_eq!(open(&bad, PASSWORD), REFUSED);

    // The derivation settings are part of the format, so none can be changed.
    for (field, value) in [
        ("kdf", "argon2id-v19-m8-t1-p1"),
        ("kdf", "argon2id-v19-m4194304-t1000-p4"),
        ("cipher", "none"),
    ] {
        let mut bad = good.clone();
        bad[field] = value.into();
        assert!(open(&bad, PASSWORD).contains(&format!("unsupported {field}")));
    }
}

#[test]
fn plain_and_encrypted_key_files_are_not_confused() {
    let plain = test_key().to_json();
    let error = SigningKey::from_encrypted_json(&plain, PASSWORD).unwrap_err();
    assert!(error.contains("not encrypted"), "{error}");
    let error = SigningKey::from_json(PEER_ENCRYPTED_KEY).unwrap_err();
    assert!(error.contains("is encrypted"), "{error}");

    // Changing only the format name does not turn one into the other.
    let mut relabelled = json(PEER_ENCRYPTED_KEY);
    relabelled["format"] = SIGNING_KEY_FORMAT.into();
    assert!(SigningKey::from_json(relabelled.to_string().as_bytes()).is_err());
    let mut relabelled = json(&plain);
    relabelled["format"] = ENCRYPTED_SIGNING_KEY_FORMAT.into();
    assert!(SigningKey::from_encrypted_json(relabelled.to_string().as_bytes(), PASSWORD).is_err());
}
