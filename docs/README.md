# Evidence-Driven KnowledgeOps Platform

**Specification pack:** 0.1.0  
**Planning baseline:** 2026-12-31  
**Status:** Architecture and product scope proposal; implementation not yet authorized  
**Product name:** Not selected (use “KnowledgeOps” as a working descriptor only)

## What this project is

An evidence-first MLOps platform for knowledge-dependent AI systems. It combines:

1. **Knowledge evolution:** immutable source revisions, evidence extraction, claim-level changes, temporal validity, provenance, conflict and supersession analysis.
2. **Adaptive retrieval:** a native retrieval runtime and an optimizer that tests and selects retrieval policies for different query classes and knowledge states.
3. **Mutation and evaluation:** controlled corpus mutations, metamorphic tests, query replay, retrieval/answer evaluation, and security regression tests.
4. **Knowledge release engineering:** reproducible candidate builds, quality gates, shadow/canary promotion, rollback, and release manifests.

The product is not another chatbot builder, general-purpose agent framework, vector database, model-serving platform, or generic observability dashboard.

## The central product thesis

RAG systems need more than document ingestion, embeddings, and a retriever. They need an engineering lifecycle that can answer:

- What changed in the knowledge?
- Which claims, queries, indexes, and downstream answers may be affected?
- How should the retrieval strategy change for this query and knowledge state?
- Does the proposed change improve behavior without introducing regressions?
- Can the exact knowledge and retrieval release be reconstructed, audited, and rolled back?

This platform owns those questions. Existing projects and providers supply parsing, model inference, embedding generation, source-specific analysis, and security enforcement through adapters.

## Four platform engines

| Engine | Ownership |
|---|---|
| Knowledge Evolution Engine | Source revisions, evidence compiler, claims, time, provenance, conflicts, semantic diffs, dependency impact |
| Adaptive Retrieval Engine | Query classification, retrieval plans, strategy portfolios, policy experiments, feedback attribution, guarded policy promotion |
| Mutation & Evaluation Lab | Test corpora, mutation operators, metamorphic assertions, query replay, quality/security/operational metrics |
| Knowledge Release Controller | Immutable release manifests, candidate indexes, baseline comparison, gates, promotion, canary, rollback |

A shared domain and artifact registry connect the engines. They are not four separately deployed products.

## Documents

| File | Purpose |
|---|---|
| `00-project-charter.md` | Vision, users, goals, non-goals, success criteria |
| `01-product-requirements.md` | Functional and non-functional requirements, workflows, acceptance criteria |
| `02-system-architecture.md` | Logical architecture, deployment, runtime flows, technology choices |
| `03-domain-model.md` | Core entities, relationships, identity, temporal semantics |
| `04-integration-and-reuse.md` | Existing-repository overlap audit, boundaries, adapters, license/reuse notes |
| `05-evidence-compiler.md` | Evidence extraction and semantic knowledge model specification |
| `06-adaptive-retrieval.md` | Native retrieval runtime and adaptive optimization design |
| `07-mutation-and-evaluation.md` | Corpus mutation, metamorphic testing, eval metrics and test suites |
| `08-knowledge-release.md` | Reproducible releases, gates, deployment and rollback |
| `09-security-and-privacy.md` | Threat model, data controls, permissions, retention and auditability |
| `10-implementation-roadmap.md` | Phases, dependency order, milestones and exit gates |
| `11-mvp-backlog.md` | Initial epics, work packages and acceptance criteria |
| `12-research-and-benchmark-plan.md` | Experimental questions, benchmarks, datasets and kill criteria |
| `13-agent-implementation-rules.md` | Instructions and guardrails for coding agents |
| `docs/adr/` | Architecture decision records |
| `schemas/` | Initial illustrative JSON contracts; not yet frozen |

## Existing ecosystem boundaries

The initial repository review surfaced substantial existing capabilities. The new project must integrate rather than recreate them:

- **PCARA / Polyglot.Guru:** code analysis, source evidence, immutable code snapshots, typed graph exports, schema registry, impact traversal, extension protocols, AI provider/embedding abstractions, and offline-first security posture.
- **PolyForge (inside PCARA):** package/task graphs, affected analysis, task planning, deterministic cache and worker execution. Do not build a generic task engine.
- **QuiltMesh / Skippy-QM:** local and distributed inference, embedding model catalogue/execution, model management and evaluation utilities.
- **GoEdgeInfer:** lightweight model gateway, schema adaptation, tool-call validation and edge evaluation.
- **VibeCosystem:** forked MIT-licensed agent ecosystem. It is a reference for existing agent memory/retrieval capabilities, not a dependency or the foundation of this project.
- **rnd:** scholarly research search, persistent paper library and research analyst workflows.
- **PIE:** project portfolio indexing, scoring, overlap detection and prioritization.
- **Agent Egress Guard:** deterministic process-level outbound network and credential controls.
- **DotProof:** reproducible inference and signed receipt concepts; optional integration only where its exactness guarantees apply.

See `04-integration-and-reuse.md` for the authoritative boundary table.

## Important repository-review qualification

The overlap review used GitHub repository metadata, README files, selected architecture documents, schemas, and source files from relevant public repositories. It was a targeted scope review, not a full line-by-line audit of every repository. Any code-level reuse must be rechecked against the current branch, exact source, tests, dependency/license notices, and interface stability before implementation.

## First implementation target

Build one narrow, end-to-end vertical slice:

1. Ingest a small set of local Markdown/text sources.
2. Store a content-addressed source revision.
3. Compile source spans into evidence records and initial claims.
4. Produce a baseline lexical + vector retrieval index using an adapter.
5. Run a fixed, versioned query benchmark.
6. Change one source and generate a semantic change report.
7. Generate affected regression cases and build a candidate index.
8. Compare candidate and baseline; promote only after explicit gates pass.

Adaptive retrieval interfaces exist from the beginning. Automated live policy learning is deferred until offline replay and safety gates demonstrate reliability.

## Status semantics

- **Specified:** a proposed requirement is documented.
- **Implemented:** code exists and has passed its stated tests.
- **Verified:** an acceptance test or experiment has been run and recorded.
- **Deferred:** intentionally outside the current milestone.
- **Open:** requires an explicit decision before implementation.

Nothing in this document claims that the proposed platform has already been implemented.
