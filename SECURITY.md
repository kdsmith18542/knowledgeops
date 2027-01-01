# Security policy

## Supported versions

KnowledgeOps is an early prototype. Security fixes go into the `main` branch.
There are no published releases yet.

## Reporting a vulnerability

Please do not report a vulnerability in a public issue, pull request or
discussion. [Report it privately on GitHub](https://github.com/kdsmith18542/knowledgeops/security/advisories/new)
instead. Include the affected revision, reproduction details and the potential
impact.

Do not include real credentials, private source code, customer data or active
attack payloads. Use minimal examples and describe the impact instead.

## Current scope

The repository contains an early Rust prototype for Exact Retrieval
Certificates; design notes are in [docs/design.md](docs/design.md). Useful
reports at this stage include:

- cryptographic or protocol weaknesses in pack manifests, Merkle proofs,
  commitments, exact integer retrieval, sampling audits or claimed-retrieval
  verification
- tampering, scale or denial-of-service issues in the prototype CLI
- broken repository checks or CI workflows that could be bypassed
- misleading claims about implemented or verified behavior

## Known limits

- This is an early prototype; no security guarantee or production readiness is
  claimed. It does not yet verify model recomputation receipts for real
  embeddings or implement targeted-hijack audit bounds.
- Checks are only as trustworthy as the pack root given to them. Packs are not
  signed, so the checker must get the root from the publisher over a trusted
  channel, not from the pack or a copy of it.
- A matching pack root shows which pack was checked, not that its vectors are the
  named model's output for its text.
- DotProof exact-embedding integration, real Qwen3 retrieval packs, QuiltMesh integration
  and performance claims are planned, not completed.
- Model outputs and retrieved passages are not proof of truthfulness.
- The project is not a DLP system or secure enclave.
