# Changelog

## [Unreleased]

### Changed

- Pivoted to **Exact Retrieval Certificates** for portable knowledge packs; the
  former RAG release-check specs, .NET check command and trials were removed
  from the moving tree and preserved in Git history (see [docs/history.md](docs/history.md)).
- Replaced the repository scaffold with a root Rust crate `knowledgeops-pack`
  and CLI `kops-pack`: canonical pack with model binding, corpus/vector/entry
  Merkle roots and proofs, exact integer top-k, `verify`, `verify-retrieval`
  and deterministic leaf-sampling audits.
- Added `import-dotproof` for DotProof JSONL vectors (base64 little-endian
  int32 Q16.16) and `audit-retrieval` (returned-passage proofs, exact ranking
  and leaf samples).
- CI now checks Rust formatting and tests; Dependabot tracks Cargo and GitHub
  Actions.

## Former release-check versions

The 0.1.0 and 0.2.0 specification work is historical; see
[docs/history.md](docs/history.md) and commit `88c1942`.
