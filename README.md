# KnowledgeOps

[![CI](https://github.com/kdsmith18542/knowledgeops/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/kdsmith18542/knowledgeops/actions/workflows/ci.yml)
[![License: Apache 2.0](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.88%2B-orange)](https://www.rust-lang.org/)

KnowledgeOps is building **Exact Retrieval Certificates** for portable retrieval
packs: exact integer semantic vectors, Merkle commitments, exact retrieval
verification and targeted-hijack audits. See [docs/design.md](docs/design.md)
for the design, prior art and open questions.

This is an early Rust prototype. It is not production-ready. The former
RAG release-check work is kept only in [history](docs/history.md) and Git.

## Status

- **Implemented:** canonical pack format with model binding, corpus/vector/entry
  Merkle roots and one pack root over the whole pack; verification and Merkle
  inclusion proofs against a pack root that the checker supplies; publisher signatures
  over the pack root with Ed25519 and ML-DSA-65 together; top-k by cosine
  similarity, decided exactly with integers, with deterministic tie-break; `verify`, `verify-retrieval`,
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

Requires Rust 1.88+ (developed with Rust 1.100).

```sh
cargo test --locked
cargo run --quiet -- build \
  --entries examples/mini-pack-entries.jsonl --out /tmp/pack.json \
  --model-name test-model --dimension 3
ROOT=$(cargo run --quiet -- root --pack /tmp/pack.json)
cargo run --quiet -- verify --pack /tmp/pack.json --root "$ROOT"
cargo run --quiet -- query \
  --pack /tmp/pack.json --root "$ROOT" --query examples/query.json --k 2
cargo run --quiet -- audit --pack /tmp/pack.json --root "$ROOT" --samples 4 --seed 7
cargo run --quiet -- bounds --entries 1000 --corrupted 10 --samples 50 --confidence 0.95
```

The QuiltMesh example is checked against its published pack root:

```sh
ROOT=5d89a92ab8a142e0ab926fff72c1678ba84f07f50aba8de7e80285b9169633c5
cargo run --quiet -- verify-retrieval --pack examples/quiltmesh-pack.json --root "$ROOT" \
  --query examples/quiltmesh-query.json --k 3 --claimed examples/quiltmesh-claimed.json
cargo run --quiet -- margin --pack examples/quiltmesh-pack.json --root "$ROOT" \
  --query examples/quiltmesh-query.json --k 3
cargo run --quiet -- audit-plan --pack examples/quiltmesh-pack.json --root "$ROOT" \
  --query examples/quiltmesh-query.json --k 3 --boundary 1 --samples 1 --seed 7
```

### Ranking and scores

Results are ranked by cosine similarity, so a longer vector has no advantage.
Every comparison uses exact integers, and entries with equal cosines are ordered by
id. The pack names this rule as `"ranking": "cosine-exact/1"`, and the pack root
covers it.

`query` prints each score as the three integers that define the cosine:

```json
{"dot": "20736144389870", "entry_norm_squared": "30500715980068", "query_norm_squared": "38312426523373"}
```

The cosine is `dot / sqrt(entry_norm_squared * query_norm_squared)`, here about
0.6066. `verify-retrieval` and `audit-retrieval` compare ids and scores exactly.

`margin` prints the scores on both sides of the top-k boundary and
`margin_at_least`, a lower bound on the cosine gap between them.
[Design](docs/design.md#ranking) defines both.

A pack cannot contain an all-zero vector, and a query cannot be one, because a zero
vector has no cosine.

### Pack roots

`build` prints the pack root: one SHA-256 hash that commits to the format, model
binding, vector encoding, ranking rule, chunking, entry count and every entry. Publish it
somewhere other than the pack file.

`verify`, `query`, `verify-retrieval`, `audit`, `audit-retrieval`, `margin` and
`audit-plan` require that root as `--root` and fail if the pack does not match it.
A pack whose contents were changed and whose hashes were rebuilt has a different
root.

`root` prints the root of a pack you already trust, such as one you built. For a
pack received from someone else, get the root from its publisher: a root computed
from the received file does not show who made it.

A signature can take the place of the root; see [Signed packs](#signed-packs).

Packs in formats 0.1 and 0.2 are refused. See the [changelog](CHANGELOG.md) to
rebuild one.

### Signed packs

A signature lets a checker rely on a publisher's public key instead of a new root for
every pack. Each signature has an Ed25519 half and an ML-DSA-65 half, the
post-quantum signature from FIPS 204, and both must be valid.

The publisher creates a key once, then signs each pack:

```sh
read -rs KOPS_KEY_PASSWORD && export KOPS_KEY_PASSWORD
cargo run --quiet -- keygen --out keys --password-env KOPS_KEY_PASSWORD
cargo run --quiet -- sign --pack /tmp/pack.json --key keys/signing-key.json \
  --password-env KOPS_KEY_PASSWORD --out /tmp/pack.sig.json
```

`--password-env` names the environment variable that holds the password, which keeps
the password out of shell history and process lists. Use a long, random password and
keep a copy somewhere safe: a lost password cannot be recovered.

- `keys/signing-key.json` is the private key, encrypted under the password. On Linux and
  macOS only its owner can read it; on Windows it gets the folder's permissions. Keep it
  out of version control. `keygen --unencrypted` writes it without encryption; `keygen`
  does nothing unless one of the two is chosen.
- `keys/public-key.json` is for checkers. They should get it from the publisher, not
  from the place that supplied the pack or the signature. `keygen` prints its key id,
  which a checker can compare with the `key_id` in the file.

The checker uses the signature and the public key in place of `--root`:

```sh
cargo run --quiet -- verify --pack /tmp/pack.json \
  --signature /tmp/pack.sig.json --trust keys/public-key.json
```

Every command that takes `--root` takes `--signature` with `--trust` instead. If all
three are given, the signature must be valid and must cover that root. `keygen` and
`sign` never replace an existing file.

A valid signature shows that the holder of the private key signed this exact pack. It
does not show that the vectors are the named model's output for the text, that the text
is true or when the pack was signed. [Design](docs/design.md#pack-signatures) defines
the files and the signed bytes.

### Importing vectors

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
- A pack root or signature is only as trustworthy as the channel that supplied the root
  or the public key.
- There is no key rotation or revocation. The ML-DSA-65 library has not been
  independently audited; see [Security](SECURITY.md#known-limits).
- The real fixture is 4 snippets; full-paper audits and benchmarks against Amber,
  securagenai and ultrafine are still to do.
- Targeted-hijack/margin-aware audit bounds and compact exact top-k certificates
  are designed but not yet implemented.
- DotProof exact recomputation and QuiltMesh lease integration are next steps;
  the pack prototype itself does not run the embedding model.

## License

[Apache License 2.0](LICENSE).
