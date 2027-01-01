# 11 — MVP Backlog and Acceptance Plan

## 1. MVP definition

The MVP is the first local, reproducible knowledge-release pipeline. It must prove the unique product idea before broad connectors, adaptive learning, or elaborate UI work.

## 2. Epics and work packages

### EPIC-00 — Foundation and contracts

- `KOP-001`: Create solution, CI, coding standards, dependency policy, and test projects.
- `KOP-002`: Define IDs, timestamps, canonical serialization rules, and schema versioning.
- `KOP-003`: Implement artifact digest and content-addressed storage abstraction.
- `KOP-004`: Implement durable job state and idempotency support.
- `KOP-005`: Add architecture tests that prevent forbidden project dependencies.

Acceptance: build/test pipeline passes; no business logic references provider SDKs or another repository's internal packages.

### EPIC-01 — Projects and source snapshots

- `KOP-010`: Create/list/inspect projects.
- `KOP-011`: Register local filesystem source.
- `KOP-012`: Discover files using explicit include/exclude and size limits.
- `KOP-013`: Create immutable source revision and snapshot manifest.
- `KOP-014`: Deduplicate content blobs by digest.
- `KOP-015`: Record source deletion/change/tombstone events.

Acceptance: re-ingesting unchanged files is idempotent; changed files create new revisions; source paths are confined to approved roots.

### EPIC-02 — Evidence compiler

- `KOP-020`: Markdown/plain-text parser.
- `KOP-021`: HTML parser with safe text extraction.
- `KOP-022`: Canonical text and source map.
- `KOP-023`: Versioned chunk/retrieval-unit generator.
- `KOP-024`: Evidence record storage and source locator resolution.
- `KOP-025`: Initial deterministic claim extractors for dates, quantities, identifiers, and structured key/value patterns.
- `KOP-026`: Optional model-assisted extraction contract only; no hosted provider required for MVP.
- `KOP-027`: Compiler completeness report and diagnostics.

Acceptance: every claim has evidence or is rejected; every evidence location resolves; parser limitations are visible.

### EPIC-03 — Retrieval runtime

- `KOP-030`: Define retrieval interfaces and policy descriptor.
- `KOP-031`: Implement PostgreSQL lexical search.
- `KOP-032`: Implement embedding provider adapter interface.
- `KOP-033`: Add first embedding adapter after confirming target provider compatibility.
- `KOP-034`: Build pgvector index adapter with pinned dimensions/model metadata.
- `KOP-035`: Implement hybrid fusion.
- `KOP-036`: Implement evidence-only query endpoint and CLI command.
- `KOP-037`: Add permission/temporal filter hooks even if initial policy is simple.
- `KOP-038`: Store query trace and resource measurements without raw content by default.

Acceptance: lexical-only path works offline; hybrid path works with configured embedding provider; result includes evidence provenance and selected policy.

### EPIC-04 — Baseline evaluation

- `KOP-040`: Define QueryCase and EvaluationSuite.
- `KOP-041`: Add JSONL import/export for cases.
- `KOP-042`: Implement Recall@K, Precision@K, MRR, nDCG@K.
- `KOP-043`: Add expected-evidence and claim-support assertions.
- `KOP-044`: Pin benchmark inputs and evaluator versions.
- `KOP-045`: Generate Markdown/JSON evaluation report.

Acceptance: same pinned query suite can be executed repeatedly; report records missing/invalid labels.

### EPIC-05 — Knowledge evolution

- `KOP-050`: Compare source revisions by content and structure.
- `KOP-051`: Compare evidence records.
- `KOP-052`: Match candidate claims across revisions with deterministic and optional assisted modes.
- `KOP-053`: Emit claim diff categories including `unknown`.
- `KOP-054`: Add claim temporal validity fields.
- `KOP-055`: Build impact query for changed evidence → retrieval units → index → query cases.
- `KOP-056`: Generate affected regression test plan.

Acceptance: update a numeric value in a test document; report must show old/new claims, old/new evidence, affected retrieval units, and affected tests.

### EPIC-06 — Candidate build and release

- `KOP-060`: Build candidate index separately from active index.
- `KOP-061`: Create immutable KnowledgeRelease manifest.
- `KOP-062`: Compare baseline and candidate metrics.
- `KOP-063`: Implement hard gates and configurable quality gates.
- `KOP-064`: Manual release approval and promotion.
- `KOP-065`: Active release pointer and rollback.
- `KOP-066`: Release diff report.

Acceptance: failed candidate cannot be activated; prior release remains queryable after promotion; rollback restores prior active release pointer.

## 3. Not MVP work

- Contextual bandits or online learning.
- Large connector catalogue.
- Multi-tenant SaaS billing.
- Full visual dashboard.
- Fine-tuning/model training.
- Distributed worker orchestration.
- Hosted vector database.
- General agent memory.

## 4. Test fixtures

Create a small synthetic product specification corpus containing:
- a current specification;
- an older superseded specification;
- a policy change;
- an explicit contradiction from a lower-authority source;
- a document with a cosmetic edit;
- a deleted supporting document;
- documents with different access labels;
- an injection-style instruction embedded as quoted source text.

Include at least 30 manually reviewed query cases across exact lookup, current/historical, conflict, source authority, abstention, and access tests.

## 5. MVP demo script

1. Initialize a project.
2. Ingest `fixtures/product-docs/v1`.
3. Compile evidence and claims.
4. Build baseline retrieval release.
5. Run benchmark and save report.
6. Change the temperature claim, add a contradictory note, and remove one source in `fixtures/product-docs/v2`.
7. Ingest v2 and show semantic diff and impact graph.
8. Build candidate index and rerun affected tests.
9. Show at least one stale-answer regression in a deliberately weak policy and one pass in the corrected policy.
10. Promote candidate after gates pass.
11. Roll back and show previous release is reactivated.

## 6. Definition of done

A work package is done only when:
- code and contract tests pass;
- errors/limitations are documented;
- data model migrations are covered;
- security/privacy impact is reviewed;
- no duplicate capability was introduced against `04-integration-and-reuse.md`;
- acceptance evidence is attached to the issue/PR or implementation log.
