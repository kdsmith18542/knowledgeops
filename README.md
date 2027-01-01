# KnowledgeOps

[![CI](https://github.com/kdsmith18542/knowledgeops/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/kdsmith18542/knowledgeops/actions/workflows/ci.yml)
[![License: Apache 2.0](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.85%2B-orange)](https://www.rust-lang.org/)

KnowledgeOps is building **Exact Retrieval Certificates** for portable retrieval
packs: exact integer semantic vectors, Merkle commitments, exact retrieval
verification and targeted-hijack audits. See [docs/design.md](docs/design.md)
for the design, prior art and open questions.

This is an early Rust prototype. It is not production-ready. The former
RAG release-check work is kept only in [history](docs/history.md) and Git.

## Status

- **Implemented:** canonical pack format with model binding and corpus/vector/
  entry Merkle roots; deterministic Merkle inclusion proofs; exact integer
  dot-product top-k with deterministic tie-break; `verify`, `verify-retrieval`,
  deterministic leaf-sampling `audit`, `audit-retrieval` (returned proofs +
  exact ranking + samples), and `import-dotproof` for DotProof's base64
  little-endian int32 JSONL output.
- **Verified fixture:** `examples/quiltmesh-pack.json` is a real 4-snippet pack built
  with DotProof exact Qwen3-Embedding-0.6B vectors (model/config/tokenizer SHA-256
  pinned); see `examples/quiltmesh-query.json` and `examples/quiltmesh-claimed.json`.
- **Bounds helpers:** `bounds` command/library for random-leaf detection probability
  and required sample sizes (`src/bounds.rs`).
- **Margin-aware audit planning:** `margin` and `audit-plan` commands/library compute
  the exact top-k boundary margin and select returned, boundary and sampled targets
  (`src/policy.rs`).
- **Next:** targeted-hijack & margin-aware audit allocation, compact exact top-k
  certificate, QuiltMesh lease integration, benchmarks and WASM packaging.
- DotProof is the pinned exact-embedding backend; it is not rewritten here.
- Samay is a separate project and is not part of this repository.

## Try it

Requires Rust 1.85+ (developed with Rust 1.100).

```sh
cargo test --locked
cargo run --quiet -- build \
  --entries examples/mini-pack-entries.jsonl --out /tmp/pack.json \
  --model-name test-model --dimension 3
cargo run --quiet -- verify --pack /tmp/pack.json
cargo run --quiet -- query \
  --pack /tmp/pack.json --query examples/query.json --k 2
cargo run --quiet -- audit --pack /tmp/pack.json --samples 4 --seed 7
cargo run --quiet -- verify-retrieval --pack examples/quiltmesh-pack.json \
  --query examples/quiltmesh-query.json --k 3 --claimed examples/quiltmesh-claimed.json
cargo run --quiet -- bounds --entries 1000 --corrupted 10 --samples 50 --confidence 0.95
cargo run --quiet -- margin --pack examples/quiltmesh-pack.json \
  --query examples/quiltmesh-query.json --k 3
cargo run --quiet -- audit-plan --pack examples/quiltmesh-pack.json \
  --query examples/quiltmesh-query.json --k 3 --boundary 1 --samples 1 --seed 7
```

Existing DotProof embedding JSONL + text JSONL can be joined with:

```sh
cargo run --quiet -- import-dotproof --vectors dotproof.jsonl --texts texts.jsonl --out entries.jsonl
```

Entry input is one JSON object per line:

```json
{"id":"a","source":"docs/a.md","text":"alpha","vector":[2,0,0]}
```

Vectors are exact integers (the `import-dotproof` adapter consumes DotProof
base64 little-endian int32 Q16.16 vector JSONL). Pack manifests bind the
model/tokenizer/config hashes passed on `build`.

## Documentation

- [Design](docs/design.md) — Exact Retrieval Certificates, prior art and roadmap
- [Development](docs/development.md) — layout, build/test, real fixture and repository workflow
- [History](docs/history.md) — what the former release-check work found and where it lives in Git
- [Changelog](CHANGELOG.md)
- [Security](SECURITY.md)

## Limitations

- This is an early prototype; no production security guarantee is claimed.
- The real fixture is 4 snippets; full-paper audits and benchmarks against Amber,
  securagenai and ultrafine are still to do.
- Targeted-hijack/margin-aware audit bounds and compact exact top-k certificates
  are designed but not yet implemented.
- DotProof exact recomputation and QuiltMesh lease integration are next steps;
  the pack prototype itself does not run the embedding model.

## License

[Apache License 2.0](LICENSE).
