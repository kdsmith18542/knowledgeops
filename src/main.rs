use knowledgeops_pack::audit::{audit_leaf_sample, audit_retrieval};
use knowledgeops_pack::bounds::{leaf_detection_probability, required_leaf_samples};
use knowledgeops_pack::dotproof::{entries_from_dotproof, read_texts_jsonl};
use knowledgeops_pack::merkle::hex;
use knowledgeops_pack::pack::{
    build_pack, check_consistency, load_pack, read_entries, save_pack, verify_pack, ModelBinding,
    TrustedRoot,
};
use knowledgeops_pack::policy::{plan_retrieval_audit, retrieval_margin};
use knowledgeops_pack::retrieval::{
    exact_top_k_with_ties, output_hits, verify_claimed_retrieval, ClaimedHit,
};
use std::env;
use std::fs;
use std::path::PathBuf;

fn usage() -> ! {
    eprintln!(
        "kops-pack commands:
  build --entries FILE --out FILE [--model-name NAME --weights-sha256 H --config-sha256 H --tokenizer-sha256 H --arithmetic A --activation-bits N --dimension N --chunking TEXT]
  root --pack FILE
  verify --pack FILE --root HEX
  query --pack FILE --root HEX --query FILE --k N
  verify-retrieval --pack FILE --root HEX --query FILE --k N --claimed FILE
  audit --pack FILE --root HEX --samples N --seed N
  import-dotproof --vectors FILE --texts FILE --out FILE
  audit-retrieval --pack FILE --root HEX --query FILE --k N --claimed FILE --samples N --seed N
  bounds --entries N --corrupted M --samples K [--confidence 0.95]
  margin --pack FILE --root HEX --query FILE --k N
  audit-plan --pack FILE --root HEX --query FILE --k N --boundary N --samples N --seed N

--root is the pack root obtained from the pack's publisher, not from the pack itself."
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

/// The trusted root is always required: a pack that only agrees with its own
/// hashes may have been rebuilt by anyone.
fn trusted_root(args: &[String]) -> Result<TrustedRoot, String> {
    TrustedRoot::parse(&required(args, "--root")).map_err(|e| format!("--root: {e}"))
}

fn parse_query(path: &PathBuf) -> Result<Vec<i32>, String> {
    let bytes = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| format!("parse query: {e}"))?;
    let array = value
        .get("vector")
        .and_then(|v| v.as_array())
        .or_else(|| value.as_array())
        .ok_or_else(|| "query must be an int array or {\"vector\":[...]}".to_string())?;
    array
        .iter()
        .map(|v| {
            v.as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .ok_or_else(|| "query values must be int32".to_string())
        })
        .collect()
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
        "verify" => (|| {
            let trusted = trusted_root(&args)?;
            let pack = load_pack(&PathBuf::from(required(&args, "--pack")))?;
            match verify_pack(&pack, &trusted) {
                Ok(()) => {
                    println!(
                        "ok: {} entries verified against trusted root {}",
                        pack.entries.len(),
                        trusted.to_hex()
                    );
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
            let out = serde_json::json!({"hits": output_hits(&hits), "ties_beyond_k": ties});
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
            let claimed_bytes =
                fs::read(required(&args, "--claimed")).map_err(|e| format!("read claimed: {e}"))?;
            let claimed_value: serde_json::Value = serde_json::from_slice(&claimed_bytes)
                .map_err(|e| format!("parse claimed: {e}"))?;
            let claimed_items = claimed_value
                .get("hits")
                .and_then(|v| v.as_array())
                .or_else(|| claimed_value.as_array())
                .ok_or_else(|| "claimed must be a hit array or {\"hits\":[...]}".to_string())?;
            let claimed: Vec<ClaimedHit> = claimed_items
                .iter()
                .cloned()
                .map(serde_json::from_value)
                .collect::<Result<_, _>>()
                .map_err(|e| format!("parse claimed hits: {e}"))?;
            match verify_claimed_retrieval(&pack, &trusted, &query, k, &claimed) {
                Ok(()) => {
                    println!("ok: claimed retrieval matches exact top-{k}");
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
            let claimed_bytes =
                fs::read(required(&args, "--claimed")).map_err(|e| format!("read claimed: {e}"))?;
            let claimed_value: serde_json::Value = serde_json::from_slice(&claimed_bytes)
                .map_err(|e| format!("parse claimed: {e}"))?;
            let claimed_items = claimed_value
                .get("hits")
                .and_then(|v| v.as_array())
                .or_else(|| claimed_value.as_array())
                .ok_or_else(|| "claimed must be a hit array or {\"hits\":[...]}".to_string())?;
            let claimed: Vec<ClaimedHit> = claimed_items
                .iter()
                .cloned()
                .map(serde_json::from_value)
                .collect::<Result<_, _>>()
                .map_err(|e| format!("parse claimed hits: {e}"))?;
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
            let m = retrieval_margin(&pack, &query, k)?;
            let out = serde_json::json!({
                "kth_score": m.kth_score.map(|v| v.to_string()),
                "best_excluded_score": m.best_excluded_score.map(|v| v.to_string()),
                "margin": m.margin.map(|v| v.to_string()),
                "ties_beyond_k": m.ties_beyond_k,
            });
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
