//! Publisher signatures over pack roots.
//!
//! A signing key is an Ed25519 key and an ML-DSA-65 key that are always used
//! together. A signature is valid only if both of its halves are.

use crate::merkle::{hash_domain, hex, parse_hex};
use crate::pack::TrustedRoot;
use aes_gcm::aead::{Aead as _, KeyInit as _, Payload};
use aes_gcm::Aes256Gcm;
use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use ml_dsa::{signature::Keypair as _, MlDsa65};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fmt;
use zeroize::{Zeroize, Zeroizing};

pub const SIGNING_KEY_FORMAT: &str = "knowledgeops-signing-key/1";
pub const ENCRYPTED_SIGNING_KEY_FORMAT: &str = "knowledgeops-encrypted-signing-key/1";
pub const PUBLIC_KEY_FORMAT: &str = "knowledgeops-public-key/1";
pub const SIGNATURE_FORMAT: &str = "knowledgeops-pack-signature/1";

/// Names the purpose of a signature. It starts the signed message and is also
/// the ML-DSA context. A new kind of statement needs its own value.
pub const PACK_SIGNATURE_DOMAIN: &str = "knowledgeops:pack-signature:v1";
const KEY_ID_DOMAIN: &str = "knowledgeops:key-id:v1";

/// The key derivation and cipher of an encrypted signing key. The settings are
/// fixed by the file format and never read from a file, so an edited file can
/// neither weaken the derivation nor make it run for long.
const KDF: &str = "argon2id-v19-m65536-t3-p4";
const KDF_MEMORY_KIB: u32 = 64 * 1024;
const KDF_PASSES: u32 = 3;
const KDF_LANES: u32 = 4;
const CIPHER: &str = "aes-256-gcm";
const SALT_LEN: usize = 32;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

const SEED_LEN: usize = 32;
const ED25519_PUBLIC_KEY_LEN: usize = 32;
const ED25519_SIGNATURE_LEN: usize = 64;
const ML_DSA_65_PUBLIC_KEY_LEN: usize = 1952;
const ML_DSA_65_SIGNATURE_LEN: usize = 3309;

/// The private half of a publisher's key. Its `Debug` output shows only the
/// key id.
pub struct SigningKey {
    ed25519: ed25519_dalek::SigningKey,
    ml_dsa_65: ml_dsa::SigningKey<MlDsa65>,
    public: PublicKey,
}

/// The public half of a publisher's key. A checker gets it from the publisher,
/// not from the place that supplied the pack or the signature.
#[derive(Clone, PartialEq)]
pub struct PublicKey {
    ed25519: ed25519_dalek::VerifyingKey,
    ml_dsa_65: ml_dsa::VerifyingKey<MlDsa65>,
    id: [u8; 32],
}

/// A detached signature over a pack root. It names the signer's key id but does
/// not contain the public key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackSignature {
    key_id: [u8; 32],
    pack_root: [u8; 32],
    ed25519: [u8; ED25519_SIGNATURE_LEN],
    ml_dsa_65: [u8; ML_DSA_65_SIGNATURE_LEN],
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SigningKeyFile {
    format: String,
    key_id: String,
    ed25519_seed: String,
    ml_dsa_65_seed: String,
}

impl Drop for SigningKeyFile {
    fn drop(&mut self) {
        self.ed25519_seed.zeroize();
        self.ml_dsa_65_seed.zeroize();
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EncryptedSigningKeyFile {
    format: String,
    key_id: String,
    kdf: String,
    salt: String,
    cipher: String,
    nonce: String,
    ciphertext: String,
}

/// Only the format of a file, whatever else it holds.
#[derive(Deserialize)]
struct FormatOnly {
    format: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PublicKeyFile {
    format: String,
    key_id: String,
    ed25519: String,
    ml_dsa_65: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SignatureFile {
    format: String,
    key_id: String,
    pack_root: String,
    ed25519: String,
    ml_dsa_65: String,
}

/// The bytes both halves sign: the purpose, a zero byte, the signer's key id
/// and the pack root.
fn signed_message(key_id: &[u8; 32], pack_root: &[u8; 32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(PACK_SIGNATURE_DOMAIN.len() + 1 + 64);
    out.extend_from_slice(PACK_SIGNATURE_DOMAIN.as_bytes());
    out.push(0);
    out.extend_from_slice(key_id);
    out.extend_from_slice(pack_root);
    out
}

/// Parse a JSON object. Missing, unknown and repeated fields are errors, and so
/// is the array form that serde also accepts for a struct.
fn parse_object<T: DeserializeOwned>(bytes: &[u8], what: &str) -> Result<T, String> {
    if bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
        return Err(format!("{what} is not a JSON object"));
    }
    serde_json::from_slice(bytes).map_err(|e| format!("parse {what}: {e}"))
}

fn check_format(found: &str, expected: &str, what: &str) -> Result<(), String> {
    if found == expected {
        Ok(())
    } else {
        Err(format!(
            "unsupported {what} format: {found:?} (expected {expected})"
        ))
    }
}

fn decode_hash(text: &str, field: &str) -> Result<[u8; 32], String> {
    parse_hex(text).ok_or_else(|| format!("{field} must be 64 hexadecimal digits"))
}

fn decode<const N: usize>(text: &str, field: &str) -> Result<Zeroizing<[u8; N]>, String> {
    let bytes = Zeroizing::new(
        BASE64
            .decode(text)
            .map_err(|_| format!("{field} is not valid base64"))?,
    );
    let fixed: [u8; N] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| format!("{field} has {} bytes, expected {N}", bytes.len()))?;
    Ok(Zeroizing::new(fixed))
}

fn to_json(value: &impl Serialize) -> Vec<u8> {
    let mut out = serde_json::to_vec_pretty(value).expect("plain string fields serialize");
    out.push(b'\n');
    out
}

/// Whether a signing key file is encrypted, judged by its format.
pub fn is_encrypted_signing_key(bytes: &[u8]) -> Result<bool, String> {
    let FormatOnly { format } = parse_object(bytes, "signing key")?;
    match format.as_str() {
        SIGNING_KEY_FORMAT => Ok(false),
        ENCRYPTED_SIGNING_KEY_FORMAT => Ok(true),
        _ => Err(format!("unsupported signing key format: {format:?}")),
    }
}

/// Derive the AES key from a password with Argon2id and set up the cipher.
fn password_cipher(password: &[u8], salt: &[u8; SALT_LEN]) -> Result<Aes256Gcm, String> {
    if password.is_empty() {
        return Err("the password is empty".into());
    }
    let failed = |e: argon2::Error| format!("derive key from password: {e}");
    let params = Params::new(KDF_MEMORY_KIB, KDF_PASSES, KDF_LANES, Some(32)).map_err(failed)?;
    let mut memory = Zeroizing::new(vec![argon2::Block::default(); params.block_count()]);
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into_with_memory(password, salt, &mut *key, &mut *memory)
        .map_err(failed)?;
    Aes256Gcm::new_from_slice(&*key).map_err(|_| "set up AES-256-GCM".into())
}

/// The associated data of an encrypted signing key: its format, a zero byte and
/// the key id.
fn encrypted_key_context(key_id: &[u8; 32]) -> Vec<u8> {
    [ENCRYPTED_SIGNING_KEY_FORMAT.as_bytes(), &[0], key_id].concat()
}

impl SigningKey {
    /// Create a key from the operating system's random source.
    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    pub fn generate() -> Result<Self, String> {
        let mut seeds = Zeroizing::new([[0u8; SEED_LEN]; 2]);
        for seed in seeds.iter_mut() {
            getrandom::fill(seed).map_err(|e| format!("system random source: {e}"))?;
        }
        Ok(Self::from_seeds(&seeds[0], &seeds[1]))
    }

    /// Build a key from its two secret seeds, which must be independent and
    /// uniformly random.
    pub fn from_seeds(ed25519_seed: &[u8; SEED_LEN], ml_dsa_65_seed: &[u8; SEED_LEN]) -> Self {
        let ed25519 = ed25519_dalek::SigningKey::from_bytes(ed25519_seed);
        let seed = Zeroizing::new(ml_dsa::Seed::from(*ml_dsa_65_seed));
        let ml_dsa_65 = ml_dsa::SigningKey::<MlDsa65>::from_seed(&seed);
        let public = PublicKey::new(ed25519.verifying_key(), ml_dsa_65.verifying_key());
        Self {
            ed25519,
            ml_dsa_65,
            public,
        }
    }

    pub fn public_key(&self) -> &PublicKey {
        &self.public
    }

    /// Sign a pack root. ML-DSA signing is hedged with fresh randomness, and the
    /// result is verified before it is returned.
    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    pub fn sign_pack_root(&self, pack_root: [u8; 32]) -> Result<PackSignature, String> {
        use ed25519_dalek::Signer as _;

        let message = signed_message(&self.public.id, &pack_root);
        let ml_dsa_65 = self
            .ml_dsa_65
            .expanded_key()
            .sign_randomized(
                &message,
                PACK_SIGNATURE_DOMAIN.as_bytes(),
                &mut getrandom::SysRng,
            )
            .map_err(|_| "ML-DSA-65 signing failed".to_string())?;
        let signature = PackSignature {
            key_id: self.public.id,
            pack_root,
            ed25519: self.ed25519.sign(&message).to_bytes(),
            ml_dsa_65: ml_dsa_65.encode().into(),
        };
        signature.verify(&self.public)?;
        Ok(signature)
    }

    /// The private key file, not encrypted. See [`SigningKey::to_encrypted_json`].
    pub fn to_json(&self) -> Zeroizing<Vec<u8>> {
        let file = SigningKeyFile {
            format: SIGNING_KEY_FORMAT.into(),
            key_id: self.public.id_hex(),
            ed25519_seed: BASE64.encode(self.ed25519.as_bytes()),
            ml_dsa_65_seed: BASE64.encode(self.ml_dsa_65.as_seed()),
        };
        Zeroizing::new(to_json(&file))
    }

    /// Parse a private key file that is not encrypted.
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        if is_encrypted_signing_key(bytes)? {
            return Err("the signing key is encrypted and needs its password".into());
        }
        let file: SigningKeyFile = parse_object(bytes, "signing key")?;
        let key = Self::from_seeds(
            &*decode(&file.ed25519_seed, "ed25519_seed")?,
            &*decode(&file.ml_dsa_65_seed, "ml_dsa_65_seed")?,
        );
        if decode_hash(&file.key_id, "key_id")? != key.public.id {
            return Err("signing key does not match its key_id".into());
        }
        Ok(key)
    }

    /// The private key file, encrypted under a password with a fresh salt and
    /// nonce.
    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    pub fn to_encrypted_json(&self, password: &[u8]) -> Result<Vec<u8>, String> {
        let mut salt = [0u8; SALT_LEN];
        let mut nonce = [0u8; NONCE_LEN];
        for random in [&mut salt[..], &mut nonce[..]] {
            getrandom::fill(random).map_err(|e| format!("system random source: {e}"))?;
        }
        let mut seeds = Zeroizing::new([0u8; 2 * SEED_LEN]);
        seeds[..SEED_LEN].copy_from_slice(self.ed25519.as_bytes());
        seeds[SEED_LEN..].copy_from_slice(self.ml_dsa_65.as_seed());
        let ciphertext = password_cipher(password, &salt)?
            .encrypt(
                &nonce.into(),
                Payload {
                    msg: &*seeds,
                    aad: &encrypted_key_context(&self.public.id),
                },
            )
            .map_err(|_| "encrypt signing key".to_string())?;
        Ok(to_json(&EncryptedSigningKeyFile {
            format: ENCRYPTED_SIGNING_KEY_FORMAT.into(),
            key_id: self.public.id_hex(),
            kdf: KDF.into(),
            salt: BASE64.encode(salt),
            cipher: CIPHER.into(),
            nonce: BASE64.encode(nonce),
            ciphertext: BASE64.encode(ciphertext),
        }))
    }

    /// Decrypt a private key file made by [`SigningKey::to_encrypted_json`]. A
    /// file that is not encrypted is refused.
    pub fn from_encrypted_json(bytes: &[u8], password: &[u8]) -> Result<Self, String> {
        if !is_encrypted_signing_key(bytes)? {
            return Err("the signing key is not encrypted, but a password was given".into());
        }
        let file: EncryptedSigningKeyFile = parse_object(bytes, "signing key")?;
        for (name, found, expected) in [("kdf", &file.kdf, KDF), ("cipher", &file.cipher, CIPHER)] {
            if found != expected {
                return Err(format!(
                    "unsupported {name}: {found:?} (expected {expected})"
                ));
            }
        }
        let key_id = decode_hash(&file.key_id, "key_id")?;
        let salt = decode::<SALT_LEN>(&file.salt, "salt")?;
        let nonce = decode::<NONCE_LEN>(&file.nonce, "nonce")?;
        let ciphertext = decode::<{ 2 * SEED_LEN + TAG_LEN }>(&file.ciphertext, "ciphertext")?;
        let refused = || "wrong password, or the signing key file was changed".to_string();
        let seeds = password_cipher(password, &salt)?
            .decrypt(
                &(*nonce).into(),
                Payload {
                    msg: &*ciphertext,
                    aad: &encrypted_key_context(&key_id),
                },
            )
            .map(Zeroizing::new)
            .map_err(|_| refused())?;
        let (ed25519, ml_dsa_65) = seeds.split_at(SEED_LEN);
        let seed = |half: &[u8]| -> Result<Zeroizing<[u8; SEED_LEN]>, String> {
            half.try_into().map(Zeroizing::new).map_err(|_| refused())
        };
        let key = Self::from_seeds(&*seed(ed25519)?, &*seed(ml_dsa_65)?);
        if key_id != key.public.id {
            return Err("signing key does not match its key_id".into());
        }
        Ok(key)
    }
}

impl fmt::Debug for SigningKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SigningKey({})", self.public.id_hex())
    }
}

impl PublicKey {
    fn new(ed25519: ed25519_dalek::VerifyingKey, ml_dsa_65: ml_dsa::VerifyingKey<MlDsa65>) -> Self {
        let id = hash_domain(KEY_ID_DOMAIN, &[ed25519.as_bytes(), &ml_dsa_65.encode()]);
        Self {
            ed25519,
            ml_dsa_65,
            id,
        }
    }

    /// The hash of both public keys.
    pub fn id(&self) -> [u8; 32] {
        self.id
    }

    pub fn id_hex(&self) -> String {
        hex(&self.id)
    }

    pub fn to_json(&self) -> Vec<u8> {
        to_json(&PublicKeyFile {
            format: PUBLIC_KEY_FORMAT.into(),
            key_id: self.id_hex(),
            ed25519: BASE64.encode(self.ed25519.as_bytes()),
            ml_dsa_65: BASE64.encode(self.ml_dsa_65.encode()),
        })
    }

    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        let file: PublicKeyFile = parse_object(bytes, "public key")?;
        check_format(&file.format, PUBLIC_KEY_FORMAT, "public key")?;
        let ed25519 = decode::<ED25519_PUBLIC_KEY_LEN>(&file.ed25519, "ed25519")?;
        let ed25519 = ed25519_dalek::VerifyingKey::from_bytes(&ed25519)
            .ok()
            .filter(|key| !key.is_weak())
            .ok_or_else(|| "ed25519 is not a valid public key".to_string())?;
        let ml_dsa_65 = decode::<ML_DSA_65_PUBLIC_KEY_LEN>(&file.ml_dsa_65, "ml_dsa_65")?;
        let ml_dsa_65 = ml_dsa::VerifyingKey::<MlDsa65>::decode(&(*ml_dsa_65).into());
        let key = Self::new(ed25519, ml_dsa_65);
        if decode_hash(&file.key_id, "key_id")? != key.id {
            return Err("public key does not match its key_id".into());
        }
        Ok(key)
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PublicKey({})", self.id_hex())
    }
}

impl PackSignature {
    /// Check the signature against a public key that the checker already trusts
    /// and return the pack root it covers.
    ///
    /// The result says nothing about a particular pack until that pack is
    /// checked against the returned root.
    pub fn verify(&self, trusted: &PublicKey) -> Result<TrustedRoot, String> {
        if self.key_id != trusted.id {
            return Err(format!(
                "signature is by key {}, not the trusted key {}",
                hex(&self.key_id),
                trusted.id_hex()
            ));
        }
        let message = signed_message(&trusted.id, &self.pack_root);
        let ed25519 = ed25519_dalek::Signature::from_bytes(&self.ed25519);
        trusted
            .ed25519
            .verify_strict(&message, &ed25519)
            .map_err(|_| "Ed25519 signature is not valid".to_string())?;
        ml_dsa::Signature::<MlDsa65>::decode(&self.ml_dsa_65.into())
            .filter(|signature| {
                trusted.ml_dsa_65.verify_with_context(
                    &message,
                    PACK_SIGNATURE_DOMAIN.as_bytes(),
                    signature,
                )
            })
            .ok_or_else(|| "ML-DSA-65 signature is not valid".to_string())?;
        Ok(TrustedRoot::new(self.pack_root))
    }

    pub fn to_json(&self) -> Vec<u8> {
        to_json(&SignatureFile {
            format: SIGNATURE_FORMAT.into(),
            key_id: hex(&self.key_id),
            pack_root: hex(&self.pack_root),
            ed25519: BASE64.encode(self.ed25519),
            ml_dsa_65: BASE64.encode(self.ml_dsa_65),
        })
    }

    /// Parse a signature file. This does not verify it.
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        let file: SignatureFile = parse_object(bytes, "signature")?;
        check_format(&file.format, SIGNATURE_FORMAT, "signature")?;
        Ok(Self {
            key_id: decode_hash(&file.key_id, "key_id")?,
            pack_root: decode_hash(&file.pack_root, "pack_root")?,
            ed25519: *decode(&file.ed25519, "ed25519")?,
            ml_dsa_65: *decode(&file.ml_dsa_65, "ml_dsa_65")?,
        })
    }
}
