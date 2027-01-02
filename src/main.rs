use knowledgeops_pack::audit::{audit_leaf_sample, audit_retrieval};
use knowledgeops_pack::bounds::{leaf_detection_probability, required_leaf_samples};
use knowledgeops_pack::certificate::{verify_certificate, TopKCertificate};
use knowledgeops_pack::dotproof::{entries_from_dotproof, read_texts_jsonl};
use knowledgeops_pack::merkle::{hex, parse_hex};
use knowledgeops_pack::pack::{
    build_pack, check_consistency, load_pack, read_entries, save_pack, verify_pack, ModelBinding,
    TrustedRoot, UNSPECIFIED,
};
use knowledgeops_pack::policy::{plan_retrieval_audit, retrieval_margin};
use knowledgeops_pack::recompute::{
    finish, fresh_seed, start, Challenge, Query, Search, SeedSource, Verdict,
};
use knowledgeops_pack::retrieval::{verify_claimed_retrieval, Claim, RANKING};
use knowledgeops_pack::signing::{is_encrypted_signing_key, PackSignature, PublicKey, SigningKey};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

const OWN_ROOT_NOTE: &str =
    "note: this root was computed from the pack itself and does not show who made it";

fn usage() -> ! {
    eprintln!(
        "kops-pack commands:
  build --entries FILE --out FILE [--model-name NAME --weights-sha256 H --config-sha256 H --tokenizer-sha256 H --arithmetic A --activation-bits N --dimension N --chunking TEXT]
  root --pack FILE
  convert --pack FILE --out FILE [--root HEX]
  entries --pack FILE --root HEX
  keygen --out DIR (--password-env VAR | --unencrypted)
  sign --pack FILE --key FILE --out FILE [--password-env VAR] [--root HEX]
  verify --pack FILE --root HEX
  query --pack FILE --root HEX --query FILE --k N
  verify-retrieval --pack FILE --root HEX --query FILE --k N --claimed FILE
  certify --pack FILE --root HEX --query FILE --k N
  verify-certificate --certificate FILE --root HEX --query FILE --k N
  audit --pack FILE --root HEX --samples N --seed N
  audit-start --pack FILE --root HEX --samples N --out DIR [--query FILE --k N [--boundary N]] [--seed HEX]
  audit-finish --pack FILE --root HEX --challenge FILE --vectors FILE [--query FILE --claimed FILE]
  import-dotproof --vectors FILE --texts FILE --out FILE
  audit-retrieval --pack FILE --root HEX --query FILE --k N --claimed FILE --samples N --seed N
  bounds --entries N --corrupted M --samples K [--confidence 0.95]
  margin --pack FILE --root HEX --query FILE --k N
  audit-plan --pack FILE --root HEX --query FILE --k N --boundary N --samples N --seed N

--root is the pack root obtained from the pack's publisher, not from the pack itself.
For a signed pack, give --signature FILE --trust FILE in place of --root HEX, or as
well as it. --trust is the publisher's public key, obtained from the publisher and
not from the source of the pack or signature.
convert writes an existing pack in the current file layout, with the same root. entries
prints a pack's entries as build takes them.
A model hash given to build is 64 hexadecimal digits. --claimed takes the output of query.
audit-start picks entries and writes their texts for DotProof.Embed; audit-finish
compares the vectors it computed with the pack. audit and audit-retrieval check hashes only.
--password-env names the environment variable that holds the private key's password."
    );
    std::process::exit(2);
}

/// A command's options, by name.
struct Options(BTreeMap<String, String>);

impl Options {
    /// Refuse an option that is unknown, repeated or without a value, so that a
    /// mistake is never ignored. `flags` take no value.
    fn parse(args: &[String], names: &[&str], flags: &[&str]) -> Self {
        let mut options = BTreeMap::new();
        let mut args = args.iter();
        while let Some(name) = args.next() {
            let value = if flags.contains(&name.as_str()) {
                Some(String::new())
            } else if names.contains(&name.as_str()) {
                args.next().cloned()
            } else {
                None
            };
            let repeated = options.contains_key(name);
            match value {
                Some(value) if !repeated => options.insert(name.clone(), value),
                _ => {
                    eprintln!("unknown, repeated or incomplete option: {name}");
                    usage();
                }
            };
        }
        Self(options)
    }

    fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    fn get(&self, name: &str) -> Option<String> {
        self.0.get(name).cloned()
    }

    fn required(&self, name: &str) -> String {
        self.get(name).unwrap_or_else(|| {
            eprintln!("missing {name}");
            usage();
        })
    }

    /// A model hash as 64 lowercase hexadecimal digits. Either case is accepted.
    fn model_hash(&self, name: &str) -> Result<String, String> {
        match self.get(name) {
            Some(text) if text != UNSPECIFIED => parse_hex(&text)
                .map(|hash| hex(&hash))
                .ok_or_else(|| format!("{name} must be 64 hexadecimal digits")),
            _ => Ok(UNSPECIFIED.into()),
        }
    }
}

/// The options of `command`: those with a value, then flags.
fn options_of(command: &str) -> (&'static [&'static str], &'static [&'static str]) {
    let names: &[&str] = match command {
        "build" => &[
            "--entries",
            "--out",
            "--model-name",
            "--weights-sha256",
            "--config-sha256",
            "--tokenizer-sha256",
            "--arithmetic",
            "--activation-bits",
            "--dimension",
            "--chunking",
        ],
        "root" => &["--pack"],
        "convert" => &["--pack", "--out", "--root", "--signature", "--trust"],
        "entries" => &["--pack", "--root", "--signature", "--trust"],
        "keygen" => return (&["--out", "--password-env"], &["--unencrypted"]),
        "sign" => &["--pack", "--key", "--out", "--password-env", "--root"],
        "verify" => &["--pack", "--root", "--signature", "--trust"],
        "query" | "margin" => &[
            "--pack",
            "--root",
            "--signature",
            "--trust",
            "--query",
            "--k",
        ],
        "verify-retrieval" => &[
            "--pack",
            "--root",
            "--signature",
            "--trust",
            "--query",
            "--k",
            "--claimed",
        ],
        "certify" => &[
            "--pack",
            "--root",
            "--signature",
            "--trust",
            "--query",
            "--k",
        ],
        "verify-certificate" => &[
            "--certificate",
            "--root",
            "--signature",
            "--trust",
            "--query",
            "--k",
        ],
        "audit" => &[
            "--pack",
            "--root",
            "--signature",
            "--trust",
            "--samples",
            "--seed",
        ],
        "audit-start" => &[
            "--pack",
            "--root",
            "--signature",
            "--trust",
            "--samples",
            "--out",
            "--query",
            "--k",
            "--boundary",
            "--seed",
        ],
        "audit-finish" => &[
            "--pack",
            "--root",
            "--signature",
            "--trust",
            "--challenge",
            "--vectors",
            "--query",
            "--claimed",
        ],
        "import-dotproof" => &["--vectors", "--texts", "--out"],
        "audit-retrieval" => &[
            "--pack",
            "--root",
            "--signature",
            "--trust",
            "--query",
            "--k",
            "--claimed",
            "--samples",
            "--seed",
        ],
        "bounds" => &["--entries", "--corrupted", "--samples", "--confidence"],
        "audit-plan" => &[
            "--pack",
            "--root",
            "--signature",
            "--trust",
            "--query",
            "--k",
            "--boundary",
            "--samples",
            "--seed",
        ],
        _ => usage(),
    };
    (names, &[])
}

fn parse_root(text: &str) -> Result<TrustedRoot, String> {
    TrustedRoot::parse(text).map_err(|e| format!("--root: {e}"))
}

/// What the checker trusts: a pack root, a publisher's key with its signature
/// over the pack root, or both.
struct Trust {
    root: TrustedRoot,
    signer: Option<PublicKey>,
}

/// Something from outside the pack is always required: a pack that only agrees
/// with its own hashes may have been rebuilt by anyone. A root and a signature
/// given together must name the same pack.
fn trust(args: &Options) -> Result<Trust, String> {
    let root = args.get("--root");
    let signature = args.get("--signature");
    let key = args.get("--trust");
    let root = root.as_deref().map(parse_root).transpose()?;
    let (signature, key) = match (signature, key, root) {
        (Some(signature), Some(key), _) => (signature, key),
        (None, None, Some(root)) => return Ok(Trust { root, signer: None }),
        (None, None, None) => {
            eprintln!("missing --root, or --signature with --trust");
            usage();
        }
        _ => {
            eprintln!("--signature and --trust must be given together");
            usage();
        }
    };
    let key = PublicKey::from_json(&read_file(Path::new(&key))?)
        .map_err(|e| format!("--trust {key}: {e}"))?;
    let signed = PackSignature::from_json(&read_file(Path::new(&signature))?)
        .and_then(|s| s.verify(&key))
        .map_err(|e| format!("--signature {signature}: {e}"))?;
    if let Some(root) = root.filter(|root| *root != signed) {
        return Err(format!(
            "--root {} is not the signed pack root {}",
            root.to_hex(),
            signed.to_hex()
        ));
    }
    Ok(Trust {
        root: signed,
        signer: Some(key),
    })
}

fn trusted_root(args: &Options) -> Result<TrustedRoot, String> {
    trust(args).map(|t| t.root)
}

fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))
}

/// Write a file that must not exist yet. On Unix a private file is readable and
/// writable only by its owner from the moment it is created.
fn write_new(path: &Path, bytes: &[u8], private: bool) -> Result<(), String> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    options
        .open(path)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .map_err(|e| format!("write {}: {e}", path.display()))
}

/// The password in the environment variable that `--password-env` names.
/// Naming a variable that is unset or empty is an error.
fn password(args: &Options) -> Result<Option<Zeroizing<String>>, String> {
    let Some(name) = args.get("--password-env") else {
        return Ok(None);
    };
    let value = env::var_os(&name).ok_or_else(|| format!("--password-env: {name} is not set"))?;
    let value = value
        .into_string()
        .map(Zeroizing::new)
        .map_err(|_| format!("--password-env: {name} is not valid Unicode"))?;
    if value.is_empty() {
        return Err(format!("--password-env: {name} is empty"));
    }
    Ok(Some(value))
}

fn keygen(args: &Options) -> Result<(), String> {
    let dir = PathBuf::from(args.required("--out"));
    let password = password(args)?;
    if password.is_some() == args.has("--unencrypted") {
        eprintln!("keygen needs either --password-env or --unencrypted");
        usage();
    }
    let private = dir.join("signing-key.json");
    let public = dir.join("public-key.json");
    for path in [&private, &public] {
        if path.symlink_metadata().is_ok() {
            return Err(format!("{} already exists", path.display()));
        }
    }
    let key = SigningKey::generate()?;
    let private_json = match &password {
        Some(password) => Zeroizing::new(key.to_encrypted_json(password.as_bytes())?),
        None => key.to_json(),
    };
    fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    write_new(&private, &private_json, true)?;
    write_new(&public, &key.public_key().to_json(), false)?;
    println!("key id: {}", key.public_key().id_hex());
    let protection = match password {
        Some(_) => "encrypted, keep it and its password secret",
        None => "NOT ENCRYPTED, keep it secret",
    };
    println!("private key, {protection}: {}", private.display());
    println!("public key, for checkers: {}", public.display());
    Ok(())
}

fn read_signing_key(
    path: &Path,
    password: Option<Zeroizing<String>>,
) -> Result<SigningKey, String> {
    let bytes = Zeroizing::new(fs::read(path).map_err(|e| e.to_string())?);
    match password {
        Some(password) => SigningKey::from_encrypted_json(&bytes, password.as_bytes()),
        None if is_encrypted_signing_key(&bytes)? => {
            Err("the signing key is encrypted; give its password with --password-env".into())
        }
        None => SigningKey::from_json(&bytes),
    }
}

fn sign(args: &Options) -> Result<(), String> {
    let pack = load_pack(&PathBuf::from(args.required("--pack")))?;
    let key_path = PathBuf::from(args.required("--key"));
    let out = PathBuf::from(args.required("--out"));
    match args.get("--root") {
        Some(root) => verify_pack(&pack, &parse_root(&root)?),
        None => check_consistency(&pack),
    }
    .map_err(|e| e.join("\n"))?;
    let key = read_signing_key(&key_path, password(args)?)
        .map_err(|e| format!("--key {}: {e}", key_path.display()))?;
    let root = pack.header().pack_root();
    write_new(&out, &key.sign_pack_root(root)?.to_json(), false)?;
    println!("signed pack root: {}", hex(&root));
    println!("key id: {}", key.public_key().id_hex());
    println!("signature: {}", out.display());
    Ok(())
}

/// Write a pack in the current file layout. A pack that is damaged, or is not the
/// one that the root or signature names, is not written.
fn convert(args: &Options) -> Result<(), String> {
    let pack = load_pack(Path::new(&args.required("--pack")))?;
    let out = PathBuf::from(args.required("--out"));
    let authenticated = ["--root", "--signature", "--trust"]
        .iter()
        .any(|name| args.has(name));
    if authenticated {
        verify_pack(&pack, &trusted_root(args)?)
    } else {
        check_consistency(&pack)
    }
    .map_err(|e| e.join("\n"))?;
    write_new(&out, &pack.to_json()?, false)?;
    println!(
        "wrote pack with {} entries -> {}",
        pack.entries.len(),
        out.display()
    );
    println!("pack root: {}", hex(&pack.header().pack_root()));
    if !authenticated {
        eprintln!("{OWN_ROOT_NOTE}");
    }
    Ok(())
}

/// Print a pack's entries as JSON lines that `build` accepts.
fn entries(args: &Options) -> Result<(), String> {
    let trusted = trusted_root(args)?;
    let pack = load_pack(Path::new(&args.required("--pack")))?;
    verify_pack(&pack, &trusted).map_err(|e| e.join("\n"))?;
    for entry in pack.raw_entries() {
        println!(
            "{}",
            serde_json::to_string(&entry).map_err(|e| e.to_string())?
        );
    }
    Ok(())
}

fn parse_query(path: &Path) -> Result<Vec<i32>, String> {
    read_query(path).map(|query| query.vector)
}

/// A query file is an array of integers, or an object with `vector` and the
/// `text` that was embedded.
fn read_query(path: &Path) -> Result<Query, String> {
    let bytes = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| format!("parse query: {e}"))?;
    let array = value
        .get("vector")
        .and_then(|v| v.as_array())
        .or_else(|| value.as_array())
        .ok_or_else(|| "query must be an int array or {\"vector\":[...]}".to_string())?;
    let vector = array
        .iter()
        .map(|v| {
            v.as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .ok_or_else(|| "query values must be int32".to_string())
        })
        .collect::<Result<_, _>>()?;
    let text = match value.get("text") {
        None => None,
        Some(serde_json::Value::String(text)) => Some(text.clone()),
        Some(_) => return Err("query text must be a string".into()),
    };
    Ok(Query { vector, text })
}

fn number(name: &str, value: &str) -> Result<usize, String> {
    value.parse().map_err(|e| format!("{name}: {e}"))
}

fn audit_start(args: &Options) -> Result<(), String> {
    let trusted = trusted_root(args)?;
    let pack = load_pack(Path::new(&args.required("--pack")))?;
    let samples = number("--samples", &args.required("--samples"))?;
    let dir = PathBuf::from(args.required("--out"));
    let query = args
        .get("--query")
        .map(|path| read_query(Path::new(&path)))
        .transpose()?;
    let search = match (&query, args.get("--k"), args.get("--boundary")) {
        (Some(query), Some(k), boundary) => Some(Search {
            query,
            k: number("--k", &k)?,
            boundary: boundary.map_or(Ok(2), |b| number("--boundary", &b))?,
        }),
        (None, None, None) => None,
        _ => {
            eprintln!("--query and --k must be given together; --boundary needs both");
            usage();
        }
    };
    let (seed, source) = match args.get("--seed") {
        Some(seed) => (
            parse_hex(&seed).ok_or("--seed must be 64 hexadecimal digits")?,
            SeedSource::Supplied,
        ),
        None => (fresh_seed()?, SeedSource::System),
    };
    let challenge = start(&pack, &trusted, search, samples, seed, source)?;
    let texts = challenge.texts_jsonl(&pack, &trusted, query.as_ref())?;
    let (challenge_path, texts_path) = (dir.join("challenge.json"), dir.join("texts.jsonl"));
    for path in [&challenge_path, &texts_path] {
        if path.symlink_metadata().is_ok() {
            return Err(format!("{} already exists", path.display()));
        }
    }
    fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    write_new(&challenge_path, challenge.to_json().as_bytes(), false)?;
    write_new(&texts_path, texts.as_bytes(), false)?;
    println!("challenge: {}", challenge_path.display());
    println!(
        "texts to embed: {} in {}",
        texts.lines().count(),
        texts_path.display()
    );
    if source == SeedSource::Supplied {
        eprintln!(
            "note: a supplied seed repeats an audit; it does not surprise a maker who knew it"
        );
    }
    if query.is_some_and(|q| q.text.is_none()) {
        eprintln!("note: the query file has no text, so the query's own vector is not recomputed");
    }
    Ok(())
}

fn audit_finish(args: &Options) -> Result<(), String> {
    let trusted = trusted_root(args)?;
    let pack = load_pack(Path::new(&args.required("--pack")))?;
    let challenge = Challenge::from_json(&read_file(Path::new(&args.required("--challenge")))?)?;
    let vectors = PathBuf::from(args.required("--vectors"));
    let vectors =
        fs::read_to_string(&vectors).map_err(|e| format!("read {}: {e}", vectors.display()))?;
    let query = args
        .get("--query")
        .map(|path| read_query(Path::new(&path)))
        .transpose()?;
    let claimed = args
        .get("--claimed")
        .map(|path| read_claim(Path::new(&path)))
        .transpose()?;
    let report = finish(
        &pack,
        &trusted,
        &challenge,
        query.as_ref(),
        claimed.as_ref(),
        &vectors,
    )?;
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    match report.verdict {
        Verdict::Passed => Ok(()),
        Verdict::Failed => Err("audit failed".into()),
        Verdict::Incomplete => Err("audit incomplete: it does not show a pass".into()),
    }
}

fn read_claim(path: &Path) -> Result<Claim, String> {
    Claim::from_json(&read_file(path)?)
}

fn main() {
    let mut words = env::args().skip(1);
    let Some(command) = words.next() else {
        usage();
    };
    let words: Vec<String> = words.collect();
    let (names, flags) = options_of(&command);
    let args = Options::parse(&words, names, flags);
    let result: Result<(), String> = match command.as_str() {
        "build" => (|| {
            let entries_path = PathBuf::from(args.required("--entries"));
            let out = PathBuf::from(args.required("--out"));
            let entries = read_entries(&entries_path)?;
            let dimension = args
                .get("--dimension")
                .map(|s| s.parse::<usize>().map_err(|e| format!("--dimension: {e}")))
                .transpose()?
                .or_else(|| entries.first().map(|e| e.vector.len()))
                .unwrap_or(0);
            let model = ModelBinding {
                name: args
                    .get("--model-name")
                    .unwrap_or_else(|| "unspecified".into()),
                weights_sha256: args.model_hash("--weights-sha256")?,
                config_sha256: args.model_hash("--config-sha256")?,
                tokenizer_sha256: args.model_hash("--tokenizer-sha256")?,
                arithmetic: args
                    .get("--arithmetic")
                    .unwrap_or_else(|| "unspecified".into()),
                activation_bits: args
                    .get("--activation-bits")
                    .map(|s| {
                        s.parse::<u16>()
                            .map_err(|e| format!("--activation-bits: {e}"))
                    })
                    .transpose()?
                    .unwrap_or(16),
                dimension,
            };
            let chunking = args
                .get("--chunking")
                .unwrap_or_else(|| "unspecified".into());
            let pack = build_pack(model, chunking, entries)?;
            save_pack(&pack, &out)?;
            println!(
                "built pack with {} entries -> {}",
                pack.entries.len(),
                out.display()
            );
            println!("pack root: {}", hex(&pack.header().pack_root()));
            Ok(())
        })(),
        "root" => (|| {
            let pack = load_pack(&PathBuf::from(args.required("--pack")))?;
            check_consistency(&pack).map_err(|e| e.join("\n"))?;
            println!("{}", hex(&pack.header().pack_root()));
            eprintln!("{OWN_ROOT_NOTE}");
            Ok(())
        })(),
        "convert" => convert(&args),
        "entries" => entries(&args),
        "keygen" => keygen(&args),
        "sign" => sign(&args),
        "verify" => (|| {
            let Trust {
                root: trusted,
                signer,
            } = trust(&args)?;
            let pack = load_pack(&PathBuf::from(args.required("--pack")))?;
            match verify_pack(&pack, &trusted) {
                Ok(()) => {
                    println!(
                        "ok: {} entries verified against trusted root {}",
                        pack.entries.len(),
                        trusted.to_hex()
                    );
                    if let Some(key) = signer {
                        println!("signed by key {}", key.id_hex());
                    }
                    Ok(())
                }
                Err(errors) => Err(errors.join("\n")),
            }
        })(),
        "query" => (|| {
            let trusted = trusted_root(&args)?;
            let pack = load_pack(&PathBuf::from(args.required("--pack")))?;
            verify_pack(&pack, &trusted).map_err(|e| e.join("\n"))?;
            let query = parse_query(&PathBuf::from(args.required("--query")))?;
            let k = args
                .required("--k")
                .parse::<usize>()
                .map_err(|e| format!("--k: {e}"))?;
            let out = Claim::exact(&pack, &query, k)?;
            println!("{}", serde_json::to_string_pretty(&out).unwrap());
            Ok(())
        })(),
        "verify-retrieval" => (|| {
            let trusted = trusted_root(&args)?;
            let pack = load_pack(&PathBuf::from(args.required("--pack")))?;
            let query = parse_query(&PathBuf::from(args.required("--query")))?;
            let k = args
                .required("--k")
                .parse::<usize>()
                .map_err(|e| format!("--k: {e}"))?;
            let claimed = read_claim(Path::new(&args.required("--claimed")))?;
            match verify_claimed_retrieval(&pack, &trusted, &query, k, &claimed) {
                Ok(()) => {
                    println!("ok: claimed retrieval matches exact top-{k} ({RANKING})");
                    Ok(())
                }
                Err(errors) => Err(errors.join("\n")),
            }
        })(),
        "certify" => (|| {
            let trusted = trusted_root(&args)?;
            let pack = load_pack(&PathBuf::from(args.required("--pack")))?;
            verify_pack(&pack, &trusted).map_err(|e| e.join("\n"))?;
            let query = parse_query(&PathBuf::from(args.required("--query")))?;
            let k = args
                .required("--k")
                .parse::<usize>()
                .map_err(|e| format!("--k: {e}"))?;
            let certificate = TopKCertificate::prove(&pack, &query, k)?;
            println!("{}", serde_json::to_string(&certificate).unwrap());
            Ok(())
        })(),
        "verify-certificate" => (|| {
            let trusted = trusted_root(&args)?;
            let certificate = TopKCertificate::from_json(&read_file(Path::new(
                &args.required("--certificate"),
            ))?)?;
            let query = parse_query(&PathBuf::from(args.required("--query")))?;
            let k = args
                .required("--k")
                .parse::<usize>()
                .map_err(|e| format!("--k: {e}"))?;
            match verify_certificate(&certificate, &trusted, &query, k) {
                Ok(()) => {
                    println!("ok: certificate proves exact top-{k} ({RANKING})");
                    Ok(())
                }
                Err(errors) => Err(errors.join("\n")),
            }
        })(),
        "audit" => (|| {
            let trusted = trusted_root(&args)?;
            let pack = load_pack(&PathBuf::from(args.required("--pack")))?;
            let samples = args
                .required("--samples")
                .parse::<usize>()
                .map_err(|e| format!("--samples: {e}"))?;
            let seed = args
                .get("--seed")
                .unwrap_or_else(|| "1".into())
                .parse::<u64>()
                .map_err(|e| format!("--seed: {e}"))?;
            let report = audit_leaf_sample(&pack, &trusted, samples, seed)?;
            println!("{}", serde_json::to_string_pretty(&report).unwrap());
            if report.all_proofs_ok && report.pack_valid {
                Ok(())
            } else {
                Err("audit failed".into())
            }
        })(),
        "audit-start" => audit_start(&args),
        "audit-finish" => audit_finish(&args),
        "import-dotproof" => (|| {
            let vectors_path = PathBuf::from(args.required("--vectors"));
            let texts_path = PathBuf::from(args.required("--texts"));
            let out = PathBuf::from(args.required("--out"));
            let vectors = fs::read_to_string(&vectors_path)
                .map_err(|e| format!("read {}: {e}", vectors_path.display()))?;
            let texts = read_texts_jsonl(&texts_path)?;
            let entries = entries_from_dotproof(&vectors, &texts)?;
            let mut lines = String::new();
            for entry in entries {
                lines.push_str(&serde_json::to_string(&entry).map_err(|e| e.to_string())?);
                lines.push('\n');
            }
            fs::write(&out, lines).map_err(|e| format!("write {}: {e}", out.display()))?;
            println!("wrote DotProof entries -> {}", out.display());
            Ok(())
        })(),
        "audit-retrieval" => (|| {
            let trusted = trusted_root(&args)?;
            let pack = load_pack(&PathBuf::from(args.required("--pack")))?;
            let query = parse_query(&PathBuf::from(args.required("--query")))?;
            let k = args
                .required("--k")
                .parse::<usize>()
                .map_err(|e| format!("--k: {e}"))?;
            let claimed = read_claim(Path::new(&args.required("--claimed")))?;
            let samples = args
                .required("--samples")
                .parse::<usize>()
                .map_err(|e| format!("--samples: {e}"))?;
            let seed = args
                .get("--seed")
                .unwrap_or_else(|| "1".into())
                .parse::<u64>()
                .map_err(|e| format!("--seed: {e}"))?;
            let report = audit_retrieval(&pack, &trusted, &query, k, &claimed, samples, seed)?;
            println!("{}", serde_json::to_string_pretty(&report).unwrap());
            if report.all_proofs_ok {
                Ok(())
            } else {
                Err("retrieval audit failed".into())
            }
        })(),
        "bounds" => (|| {
            let entries = args
                .required("--entries")
                .parse::<usize>()
                .map_err(|e| format!("--entries: {e}"))?;
            let corrupted = args
                .required("--corrupted")
                .parse::<usize>()
                .map_err(|e| format!("--corrupted: {e}"))?;
            let samples = args
                .get("--samples")
                .map(|s| s.parse::<usize>().map_err(|e| format!("--samples: {e}")))
                .transpose()?;
            let confidence = args
                .get("--confidence")
                .map(|s| s.parse::<f64>().map_err(|e| format!("--confidence: {e}")))
                .transpose()?
                .unwrap_or(0.95);
            let detection = samples
                .map(|k| leaf_detection_probability(entries, corrupted, k))
                .unwrap_or(0.0);
            let needed = required_leaf_samples(entries, corrupted, confidence);
            let out = serde_json::json!({
                "entries": entries,
                "corrupted": corrupted,
                "samples": samples,
                "leaf_detection_probability": detection,
                "confidence_target": confidence,
                "required_leaf_samples": needed,
            });
            println!("{}", serde_json::to_string_pretty(&out).unwrap());
            Ok(())
        })(),
        "margin" => (|| {
            let trusted = trusted_root(&args)?;
            let pack = load_pack(&PathBuf::from(args.required("--pack")))?;
            verify_pack(&pack, &trusted).map_err(|e| e.join("\n"))?;
            let query = parse_query(&PathBuf::from(args.required("--query")))?;
            let k = args
                .required("--k")
                .parse::<usize>()
                .map_err(|e| format!("--k: {e}"))?;
            let out = retrieval_margin(&pack, &query, k)?;
            println!("{}", serde_json::to_string_pretty(&out).unwrap());
            Ok(())
        })(),
        "audit-plan" => (|| {
            let trusted = trusted_root(&args)?;
            let pack = load_pack(&PathBuf::from(args.required("--pack")))?;
            verify_pack(&pack, &trusted).map_err(|e| e.join("\n"))?;
            let query = parse_query(&PathBuf::from(args.required("--query")))?;
            let k = args
                .required("--k")
                .parse::<usize>()
                .map_err(|e| format!("--k: {e}"))?;
            let boundary = args
                .get("--boundary")
                .map(|s| s.parse::<usize>().map_err(|e| format!("--boundary: {e}")))
                .transpose()?
                .unwrap_or(2);
            let samples = args
                .get("--samples")
                .map(|s| s.parse::<usize>().map_err(|e| format!("--samples: {e}")))
                .transpose()?
                .unwrap_or(0);
            let seed = args
                .get("--seed")
                .unwrap_or_else(|| "1".into())
                .parse::<u64>()
                .map_err(|e| format!("--seed: {e}"))?;
            let plan = plan_retrieval_audit(&pack, &query, k, boundary, samples, seed)?;
            println!("{}", serde_json::to_string_pretty(&plan).unwrap());
            Ok(())
        })(),
        _ => usage(),
    };
    if let Err(error) = result {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}
