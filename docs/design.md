# Exact Retrieval Certificates — design

Status: **active direction**, started 2027-01-01. The former RAG release-check
specification pack and trials are historical; see [history](history.md).

## Problem

A signed retrieval pack proves who published its files, not that its stored
vectors are the honest output of the named embedding model on the stored text,
nor that a returned ranking is the exact top-k. Approximate indexes and floating-point
pipelines also drift across CPUs, thread counts and batch sizes.

Existing work covers pieces:

- **Amber** provides portable artifacts, Merkle commitments and a random-leaf
  sampling bound, but its semantic embedder uses a tolerance because float
  inference is not reproducible, and random leaf sampling is blind to a single
  forged leaf.
- **Signed but Steerable** (arXiv 2611.06498) measures tolerance attacks and
  proposes code-level verification; exact cross-architecture semantic
  embeddings are a separate problem.
- **V3DB / VISTA / VIDA** verify ANN execution with ZK/authenticated structures
  over supplied vectors, not that the text-to-vector computation was faithful.
- **Knolo** provides deterministic, vectorless knowledge images and receipts.
- **ultrafine** provides deterministic exact vector search, with the embedding
  model outside its guarantee.

## Direction

Build an open protocol and Rust tooling for **exact retrieval certificates**:

1. **τ = 0 semantic binding.** A pack manifest commits canonical chunks, exact
   integer vectors, and the named model/tokenizer/config hashes. Exact
   bit-reproducible vectors (DotProof's integer Qwen3-Embedding backend) replace
   tolerance checks.
2. **Retrieval correctness relative to the committed pack.** Exact integer dot
   products, deterministic tie-breaking and verifiable top-k results. Returned
   passages and boundary candidates are checked against the committed vectors;
   compact authenticated indexing/pruning certificates are a design goal.
3. **Targeted-hijack audits.** Random-leaf sampling (attributed to prior work)
   plus verification of returned top-k and margin-boundary passages, with
   verifier nonces and margin-aware allocation. The new result to establish is a
   detection bound for single-leaf/query-targeted hijack under a recomputation
   budget.
4. **First integration:** QuiltMesh donor embedding spot checks, replacing the
   current 0.999 cosine tolerance with exact verification on sampled leases.

DotProof is used as the pinned exact-embedding backend; it is not rewritten
here. Samay is a separate project and not part of this design.

## Pack prototype (v0.1)

Source: root Rust crate `knowledgeops-pack`, binary `kops-pack`.

Implemented:

- canonical JSON pack with model binding, per-entry text/vector/leaf SHA-256
  hashes and corpus, vector and entry Merkle roots;
- deterministic Merkle inclusion proofs;
- exact `i128` dot-product top-k with deterministic id tie-break and tie count;
- `verify` (detects tampered text, vectors, ids and roots);
- `verify-retrieval` (checks a claimed top-k against exact recomputation from
  the pack);
- deterministic leaf-sampling `audit` with Merkle proofs for sampled entries;
- `audit-retrieval` (returned proofs + exact ranking + leaf samples);
- `import-dotproof` adapter (joins DotProof base64 little-endian int32 vector
  JSONL with text JSONL into pack entries);
- real 4-snippet QuiltMesh pack with DotProof exact Qwen3-Embedding-0.6B vectors
  (`examples/quiltmesh-pack.json`, model/config/tokenizer hashes pinned);
- `bounds` helpers for random-leaf detection probability and required sample
  sizes (`src/bounds.rs`);
- `margin` and `audit-plan` helpers for exact top-k boundary margins and
  returned/boundary/sampled audit target selection (`src/policy.rs`).

Not yet implemented:

- targeted-hijack detection bound/margin-aware allocation theorem (initial
  `audit-plan` policy is implemented; formal guarantee remains to establish);
- compact exact top-k certificate with authenticated bounds (check
  authenticated-NN prior art before claiming novelty);
- QuiltMesh lease integration and benchmarks against Amber, securagenai and
  ultrafine;
- WebAssembly/MCP packaging.

## Quick start

```sh
cargo test --locked
cargo run --quiet -- build \
  --entries examples/mini-pack-entries.jsonl --out /tmp/pack.json \
  --model-name test-model --dimension 3
cargo run --quiet -- verify --pack /tmp/pack.json
cargo run --quiet -- query \
  --pack /tmp/pack.json --query examples/query.json --k 2
cargo run --quiet -- audit --pack /tmp/pack.json --samples 4 --seed 7
```

## Non-goals

- Generic chatbot, vector database, agent framework or memory server.
- Rewriting DotProof's exact inference engine.
- Claiming the Merkle tree or random-leaf sampling bound as novel.
- Claiming semantic exactness means corpus truthfulness.
