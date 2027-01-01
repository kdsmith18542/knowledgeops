use knowledgeops_pack::audit::{audit_leaf_sample, audit_retrieval};
use knowledgeops_pack::bounds::{leaf_detection_probability, required_leaf_samples};
use knowledgeops_pack::dotproof::{entries_from_dotproof, read_texts_jsonl};
use knowledgeops_pack::merkle::{hex, parse_hex};
use knowledgeops_pack::pack::{
    build_pack, check_consistency, load_pack, read_entries, save_pack, verify_pack, ModelBinding,
    TrustedRoot,
};
use knowledgeops_pack::policy::{plan_retrieval_audit, retrieval_margin};
use knowledgeops_pack::recompute::{
    finish, fresh_seed, start, Challenge, Query, Search, SeedSource, Verdict,
};
use knowledgeops_pack::retrieval::{
    exact_top_k_with_ties, output_hits, parse_claimed, verify_claimed_retrieval, ClaimedHit,
    RANKING,
};
use knowledgeops_pack::signing::{is_encrypted_signing_key, PackSignature, PublicKey, SigningKey};
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

fn usage() -> ! {
    eprintln!(
        "kops-pack commands:
  build --entries FILE --out FILE [--model-name NAME --weights-sha256 H --config-sha256 H --tokenizer-sha256 H --arithmetic A --activation-bits N --dimension N --chunking TEXT]
  root --pack FILE
  keygen --out DIR (--password-env VAR | --unencrypted)
  sign --pack FILE --key FILE --out FILE [--password-env VAR] [--root HEX]
  verify --pack FILE --root HEX
  query --pack FILE --root HEX --query FILE --k N
  verify-retrieval --pack FILE --root HEX --query FILE --k N --claimed FILE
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
audit-start picks entries and writes their texts for DotProof.Embed; audit-finish
compares the vectors it computed with the pack. audit and audit-retrieval check hashes only.
--password-env names the environment variable that holds the private key's password."
    );
    std::process::exit(2);
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn required(args: &[String], name: &str) -> String {
    arg(args, name).unwrap_or_else(|| {
        eprintln!("missing {name}");
        usage();
    })
}

/// An option that decides what is trusted or how a key is protected. It may
/// appear once, and never without a value, so that a mistake cannot drop it.
fn single_option(args: &[String], name: &str) -> Option<String> {
    let count = args.iter().filter(|a| *a == name).count();
    let value = arg(args, name);
    if count > 1 || (count == 1 && value.is_none()) {
        eprintln!("{name} must be given once, with a value");
        usage();
    }
    value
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
fn trust(args: &[String]) -> Result<Trust, String> {
    let root = single_option(args, "--root");
    let signature = single_option(args, "--signature");
    let key = single_option(args, "--trust");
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

fn trusted_root(args: &[String]) -> Result<TrustedRoot, String> {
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
fn password(args: &[String]) -> Result<Option<Zeroizing<String>>, String> {
    let Some(name) = single_option(args, "--password-env") else {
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

fn keygen(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(required(args, "--out"));
    let password = password(args)?;
    if password.is_some() == args.iter().any(|a| a == "--unencrypted") {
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

fn sign(args: &[String]) -> Result<(), String> {
    let pack = load_pack(&PathBuf::from(required(args, "--pack")))?;
    let key_path = PathBuf::from(required(args, "--key"));
    let out = PathBuf::from(required(args, "--out"));
    match single_option(args, "--root") {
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

/// Refuse arguments that are misspelled, repeated or without a value, so that no
/// part of an audit is dropped by mistake.
fn known_options(args: &[String], names: &[&str]) {
    let mut seen = Vec::new();
    for pair in args[2..].chunks(2) {
        let name = pair[0].as_str();
        if !names.contains(&name) || seen.contains(&name) || pair.len() != 2 {
            eprintln!("unknown, repeated or incomplete option: {name}");
            usage();
        }
        seen.push(name);
    }
}

fn number(name: &str, value: &str) -> Result<usize, String> {
    value.parse().map_err(|e| format!("{name}: {e}"))
}

fn audit_start(args: &[String]) -> Result<(), String> {
    known_options(
        args,
        &[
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
    );
    let trusted = trusted_root(args)?;
    let pack = load_pack(Path::new(&required(args, "--pack")))?;
    let samples = number("--samples", &required(args, "--samples"))?;
    let dir = PathBuf::from(required(args, "--out"));
    let query = arg(args, "--query")
        .map(|path| read_query(Path::new(&path)))
        .transpose()?;
    let search = match (&query, arg(args, "--k"), arg(args, "--boundary")) {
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
    let (seed, source) = match arg(args, "--seed") {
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

fn audit_finish(args: &[String]) -> Result<(), String> {
    known_options(
        args,
        &[
            "--pack",
            "--root",
            "--signature",
            "--trust",
            "--challenge",
            "--vectors",
            "--query",
            "--claimed",
        ],
    );
    let trusted = trusted_root(args)?;
    let pack = load_pack(Path::new(&required(args, "--pack")))?;
    let challenge = Challenge::from_json(&read_file(Path::new(&required(args, "--challenge")))?)?;
    let vectors = PathBuf::from(required(args, "--vectors"));
    let vectors =
        fs::read_to_string(&vectors).map_err(|e| format!("read {}: {e}", vectors.display()))?;
    let query = arg(args, "--query")
        .map(|path| read_query(Path::new(&path)))
        .transpose()?;
    let claimed = arg(args, "--claimed")
        .map(|path| read_claimed(&PathBuf::from(path)))
        .transpose()?;
    let report = finish(
        &pack,
        &trusted,
        &challenge,
        query.as_ref(),
        claimed.as_deref(),
        &vectors,
    )?;
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    match report.verdict {
        Verdict::Passed => Ok(()),
        Verdict::Failed => Err("audit failed".into()),
        Verdict::Incomplete => Err("audit incomplete: it does not show a pass".into()),
    }
}

fn read_claimed(path: &PathBuf) -> Result<Vec<ClaimedHit>, String> {
    let bytes = fs::read(path).map_err(|e| format!("read claimed: {e}"))?;
    let value = serde_json::from_slice(&bytes).map_err(|e| format!("parse claimed: {e}"))?;
    parse_claimed(&value)
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        usage();
    }
    let result: Result<(), String> = match args[1].as_str() {
        "build" => (|| {
            let entries_path = PathBuf::from(required(&args, "--entries"));
            let out = PathBuf::from(required(&args, "--out"));
            let entries = read_entries(&entries_path)?;
            let dimension = arg(&args, "--dimension")
                .map(|s| s.parse::<usize>().map_err(|e| format!("--dimension: {e}")))
                .transpose()?
                .or_else(|| entries.first().map(|e| e.vector.len()))
                .unwrap_or(0);
            let model = ModelBinding {
                name: arg(&args, "--model-name").unwrap_or_else(|| "unspecified".into()),
                weights_sha256: arg(&args, "--weights-sha256")
                    .unwrap_or_else(|| "unspecified".into()),
                config_sha256: arg(&args, "--config-sha256")
                    .unwrap_or_else(|| "unspecified".into()),
                tokenizer_sha256: arg(&args, "--tokenizer-sha256")
                    .unwrap_or_else(|| "unspecified".into()),
                arithmetic: arg(&args, "--arithmetic").unwrap_or_else(|| "unspecified".into()),
                activation_bits: arg(&args, "--activation-bits")
                    .map(|s| {
                        s.parse::<u16>()
                            .map_err(|e| format!("--activation-bits: {e}"))
                    })
                    .transpose()?
                    .unwrap_or(16),
                dimension,
            };
            let chunking = arg(&args, "--chunking").unwrap_or_else(|| "unspecified".into());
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
            let pack = load_pack(&PathBuf::from(required(&args, "--pack")))?;
            check_consistency(&pack).map_err(|e| e.join("\n"))?;
            println!("{}", hex(&pack.header().pack_root()));
            eprintln!(
                "note: this root was computed from the pack itself and does not show who made it"
            );
            Ok(())
        })(),
        "keygen" => keygen(&args),
        "sign" => sign(&args),
        "verify" => (|| {
            let Trust {
                root: trusted,
                signer,
            } = trust(&args)?;
            let pack = load_pack(&PathBuf::from(required(&args, "--pack")))?;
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
            let pack = load_pack(&PathBuf::from(required(&args, "--pack")))?;
            verify_pack(&pack, &trusted).map_err(|e| e.join("\n"))?;
            let query = parse_query(&PathBuf::from(required(&args, "--query")))?;
            let k = required(&args, "--k")
                .parse::<usize>()
                .map_err(|e| format!("--k: {e}"))?;
            let (hits, ties) = exact_top_k_with_ties(&pack, &query, k)?;
            let out = serde_json::json!({
                "ranking": RANKING,
                "hits": output_hits(&hits),
                "ties_beyond_k": ties,
            });
            println!("{}", serde_json::to_string_pretty(&out).unwrap());
            Ok(())
        })(),
        "verify-retrieval" => (|| {
            let trusted = trusted_root(&args)?;
            let pack = load_pack(&PathBuf::from(required(&args, "--pack")))?;
            let query = parse_query(&PathBuf::from(required(&args, "--query")))?;
            let k = required(&args, "--k")
                .parse::<usize>()
                .map_err(|e| format!("--k: {e}"))?;
            let claimed = read_claimed(&PathBuf::from(required(&args, "--claimed")))?;
            match verify_claimed_retrieval(&pack, &trusted, &query, k, &claimed) {
                Ok(()) => {
                    println!("ok: claimed retrieval matches exact top-{k} ({RANKING})");
                    Ok(())
                }
                Err(errors) => Err(errors.join("\n")),
            }
        })(),
        "audit" => (|| {
            let trusted = trusted_root(&args)?;
            let pack = load_pack(&PathBuf::from(required(&args, "--pack")))?;
            let samples = required(&args, "--samples")
                .parse::<usize>()
                .map_err(|e| format!("--samples: {e}"))?;
            let seed = arg(&args, "--seed")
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
            let vectors_path = PathBuf::from(required(&args, "--vectors"));
            let texts_path = PathBuf::from(required(&args, "--texts"));
            let out = PathBuf::from(required(&args, "--out"));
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
            let pack = load_pack(&PathBuf::from(required(&args, "--pack")))?;
            let query = parse_query(&PathBuf::from(required(&args, "--query")))?;
            let k = required(&args, "--k")
                .parse::<usize>()
                .map_err(|e| format!("--k: {e}"))?;
            let claimed = read_claimed(&PathBuf::from(required(&args, "--claimed")))?;
            let samples = required(&args, "--samples")
                .parse::<usize>()
                .map_err(|e| format!("--samples: {e}"))?;
            let seed = arg(&args, "--seed")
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
            let entries = required(&args, "--entries")
                .parse::<usize>()
                .map_err(|e| format!("--entries: {e}"))?;
            let corrupted = required(&args, "--corrupted")
                .parse::<usize>()
                .map_err(|e| format!("--corrupted: {e}"))?;
            let samples = arg(&args, "--samples")
                .map(|s| s.parse::<usize>().map_err(|e| format!("--samples: {e}")))
                .transpose()?;
            let confidence = arg(&args, "--confidence")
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
            let pack = load_pack(&PathBuf::from(required(&args, "--pack")))?;
            verify_pack(&pack, &trusted).map_err(|e| e.join("\n"))?;
            let query = parse_query(&PathBuf::from(required(&args, "--query")))?;
            let k = required(&args, "--k")
                .parse::<usize>()
                .map_err(|e| format!("--k: {e}"))?;
            let out = retrieval_margin(&pack, &query, k)?;
            println!("{}", serde_json::to_string_pretty(&out).unwrap());
            Ok(())
        })(),
        "audit-plan" => (|| {
            let trusted = trusted_root(&args)?;
            let pack = load_pack(&PathBuf::from(required(&args, "--pack")))?;
            verify_pack(&pack, &trusted).map_err(|e| e.join("\n"))?;
            let query = parse_query(&PathBuf::from(required(&args, "--query")))?;
            let k = required(&args, "--k")
                .parse::<usize>()
                .map_err(|e| format!("--k: {e}"))?;
            let boundary = arg(&args, "--boundary")
                .map(|s| s.parse::<usize>().map_err(|e| format!("--boundary: {e}")))
                .transpose()?
                .unwrap_or(2);
            let samples = arg(&args, "--samples")
                .map(|s| s.parse::<usize>().map_err(|e| format!("--samples: {e}")))
                .transpose()?
                .unwrap_or(0);
            let seed = arg(&args, "--seed")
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
