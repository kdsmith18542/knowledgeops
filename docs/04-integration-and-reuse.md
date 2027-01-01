# 04 — Existing Ecosystem Integration and Reuse Boundaries

## 1. Purpose

Prevent duplicated development across the user's GitHub portfolio. This document is a product ownership map: the new platform owns only the knowledge-evolution, adaptive retrieval, mutation/evaluation, and release-engineering capabilities that are not already owned by another project.

## 2. Repository review basis

The review used accessible GitHub repository metadata, README files, selected architecture documents, contracts, schemas, and source files. It is a targeted overlap audit, not a complete code-level audit of every line in every repository. Before any code is reused, recheck the live branch, dependency graph, tests, license notices, and current implementation status.

## 3. Ownership matrix

| Existing project | Observed scope | New-platform decision | Boundary |
|---|---|---|---|
| [PCARA / Polyglot.Guru](https://github.com/kdsmith18542/polyglotguru) | Rust local-first code analysis; immutable snapshots; typed graph exports with evidence; snapshot comparison; reverse impact traversal; schemas; extension protocol; SARIF; optional AI provider/embedding abstractions | Integrate; reuse only stable contracts/libraries | PCARA remains codebase analysis owner. New platform consumes PCARA snapshots/graphs as one knowledge source. Do not create generic code parsers or another generic source graph. |
| [PolyForge](https://github.com/kdsmith18542/polyglotguru) | Package/task graphs, affected analysis, planning, reproducibility metadata, cache, worker-only execution, SBOM/policy features | Integrate if needed | PolyForge remains build/task orchestration. New platform's release controller manages knowledge/retrieval releases, not software build DAGs or arbitrary tasks. |
| [PIE](https://github.com/kdsmith18542/pie) | Project discovery, evidence-based scoring, prioritization, overlap and merge suggestions | No duplication | PIE manages the software portfolio. It is not the runtime knowledge registry for customer RAG data. |
| [VibeCosystem fork](https://github.com/kdsmith18542/vibecosystem) | Agent team ecosystem, hooks/skills, agent memory, knowledge graph and retrieval patterns | Reference only; not a dependency | GitHub marks this repository as a fork of `vibeeval/vibecosystem`; its repository license is MIT. Treat it as a forked MIT-licensed ecosystem component, not as an independently originated platform or a core dependency. It demonstrates existing agent-memory/retrieval overlap; do not rebuild agent memory or copy code without checking upstream provenance and preserving MIT notices. |
| [rnd](https://github.com/kdsmith18542/rnd) | Scholarly search, persistent papers/library, project research context, analyst and document deliverables | No duplication | rnd remains research discovery and literature-management tooling. It may be used by developers researching retrieval techniques, but new product does not become a research assistant. |
| [QuiltMesh](https://github.com/kdsmith18542/quiltmesh) | Local/distributed model execution, local embeddings, shared embeddings, model catalogue and inference routing | Integrate through adapter | QuiltMesh supplies embedding/inference capability. It explicitly does not aim to provide a hosted vector database/nearest-neighbor service; new platform owns knowledge/index lifecycle and retrieval policy, not embedding model serving. |
| [Skippy-QM](https://github.com/kdsmith18542/Skippy-QM) | Inference engine/runtime, serving, pipeline parallelism, memory-aware scheduling and caching | Integrate as optional inference backend | Do not create a model server or distributed inference engine. |
| [GoEdgeInfer](https://github.com/kdsmith18542/GoEdgeInfer) | Small-model gateway, schema adaptation, tool-call parsing/validation, edge evaluation harness | Integrate as optional local gateway | Do not recreate schema adaptation, constrained tool-call repair, or CPU model-serving logic. |
| [Agent Egress Guard](https://github.com/kdsmith18542/agent-egress-guard) | Local deterministic agent outbound HTTP(S) proxy, host policy, secret redaction, credential injection and spend controls | Integrate/delegate | New platform may classify data and decide whether an external provider call is allowed. Process-level network enforcement and credential custody remain with Agent Egress Guard or a similar boundary. |
| [DotProof](https://github.com/kdsmith18542/dotproof) | Bit-exact supported model inference, signed receipts, replay verification and tool-call contracts | Optional integration only | Do not claim RAG output is bit-verifiable through DotProof. Use only where a specific inference/runtime path meets DotProof's supported deterministic constraints. |
| [ChronoNode](https://github.com/kdsmith18542/chrononode) | Verifiable archival layer for blockchain/app-ledger history | Source adapter opportunity | Could supply historical ledger data as a source. Do not recreate blockchain archival/Merkle proof service. |
| [BaaLS](https://github.com/kdsmith18542/BaaLS) | Local-first deterministic blockchain runtime | Source adapter only if needed | Not a dependency of the knowledge platform. |
| [cra-kit](https://github.com/kdsmith18542/cra-kit) | Firmware compliance, build-truth SBOM, VEX, CBOM, signing and CI evidence | Source adapter/integration later | Reuse CRA-kit output as structured evidence; do not recreate SBOM/compliance scanning. |
| [ProofGate](https://github.com/kdsmith18542/proofgate) | Reproducer execution, sandboxed verification, signed vulnerability evidence bundles | Optional test-evidence adapter | Keep vulnerability reproducer verification in ProofGate. |
| [CageProof](https://github.com/kdsmith18542/cageproof) | Deterministic container containment regression reports | Optional security-test adapter | Keep container sandbox checks in CageProof. |
| [NodeProof](https://github.com/kdsmith18542/nodeproof) | GPU node readiness and DCGM evidence scoring | Optional infrastructure source | Do not create GPU hardware health validation. |
| [QuiltMesh embedding design](https://github.com/kdsmith18542/quiltmesh/blob/main/docs/design/embedding-models.md) | Local and opt-in shared embedding execution; no hosted vector DB | Adapter boundary | Consume vectors through a versioned API; the platform owns index manifests and retrieval evaluation. |

## 4. Specific PCARA integration

### Reusable concepts/contracts

- PCARA's `pcara-semantic` domain types include `Evidence`, `SourceRange`, confidence, resolution and related metadata.
- PCARA export contracts include deterministic snapshots and typed evidence-backed graph edges.
- PCARA supports content-addressed artifacts and published JSON Schema contracts.
- PCARA AI includes `ModelProvider` and `EmbeddingProvider` interfaces, explicit egress policy, budgets, structured-output validation, and recorded request metadata.

### Integration design

Create a `PCARA Knowledge Source Adapter` that:
1. imports a pinned PCARA snapshot and graph export;
2. preserves original PCARA snapshot ID, schema version, producer and evidence locations;
3. maps code entities, findings, and evidence into the new platform's source/evidence domain without replacing PCARA IDs;
4. creates new-platform source revision and adapter manifest;
5. emits a dependency edge from imported platform artifact to derived claims/retrieval units;
6. never asks the new platform to re-parse code already analyzed by PCARA unless the user explicitly chooses a second extraction route.

Do not fork PCARA internals or import its Rust crates as an early hard dependency. Start with published JSON contracts. Consider shared crate/library reuse only after both repositories agree on lifecycle, versioning, and license strategy.

### Graph model boundary

PCARA's graph represents code entities (files, symbols, modules, routes, packages) and code relationships. The new platform's knowledge graph represents sources, evidence, claims, temporal relations, conflicts, retrieval artifacts, and tests. It may link to PCARA graph IDs but must not overload PCARA node/edge kinds to represent all knowledge semantics.

## 5. Embedding and inference integration

Define provider-neutral interfaces inside the new platform. Initial adapters may target:
- PCARA AI embedding/model provider boundary;
- QuiltMesh embedding endpoint and local model service;
- OpenAI-compatible endpoints exposed by GoEdgeInfer or other local inference gateways;
- Skippy-compatible local serving endpoints where available.

The core runtime must not know which project produced an embedding. It records provider ID, model ID/revision, tokenizer/pooling/normalization metadata, dimensionality, and request policy. Changing embedding models requires an explicit index rebuild/migration plan; vectors from incompatible spaces must never be mixed.

## 6. VibeCosystem license and fork treatment

Repository metadata identifies `kdsmith18542/vibecosystem` as a fork of `vibeeval/vibecosystem`. The repository has an MIT license with copyright notice `Copyright (c) 2026 vibeeval`.

Implications:
- The new platform must not assume VibeCosystem is original first-party code.
- It is useful evidence of existing agent memory/retrieval patterns and therefore a duplication warning.
- The new project should not depend on its runtime, hooks, skills, or memory store.
- If any code is copied or adapted, inspect the exact upstream source and history, retain applicable copyright and MIT permission notices, preserve attribution, and document the copied files/dependencies in a third-party notices inventory.
- A permissive license does not make reuse architecturally desirable. Prefer a clean implementation of knowledge-evolution and retrieval-release functions rather than importing agent framework code.

## 7. Integration contract rules

- Use documented versioned APIs/schemas, not private database access.
- Adapters own external DTO-to-domain mapping.
- Preserve upstream IDs and provenance.
- Record producer version and input digest.
- Treat all external content and tool output as untrusted data.
- Do not use a dependency solely because it is available in the same GitHub account.
- Every integration requires contract tests and a failure-mode policy.
- Core functions must still work when an optional integration is unavailable.

## 8. Explicit no-duplication list

The new platform must not implement:
- general multi-agent coordination or agent memory;
- code graph extraction from scratch;
- general-purpose task/build graph orchestration;
- a model/embedding serving fleet;
- an outbound network proxy or credential vault;
- a scholarly paper search engine;
- a general project portfolio dashboard;
- a generic LLM tracing/observability platform.

## 9. Unresolved reuse questions

- Whether PCARA will publish a separately versioned stable library for its evidence primitives or keep JSON contracts as the only integration boundary.
- Whether QuiltMesh exposes a stable external embedding endpoint suitable for production adapter use.
- Whether GoEdgeInfer will expose a stable embedding API in addition to chat/tool-call handling.
- Whether DotProof's supported deterministic inference can cover any specific retrieval/generation path without overstating what the receipt proves.
