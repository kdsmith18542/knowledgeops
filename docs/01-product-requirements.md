# 01 — Product Requirements Specification

## 1. Scope

This specification defines the externally observable behavior of the first product line. Detailed internal contracts are in the architecture and subsystem specifications.

## 2. User workflows

### WF-01 — Register a knowledge project

1. Create a project with a stable project ID.
2. Configure one or more sources.
3. Select parser/extraction profile, security classification, retention policy, and source authority metadata.
4. Run a source discovery and ingestion preview.
5. Approve ingestion and create a source revision.

Acceptance:
- Duplicate source content is deduplicated by content hash where policy permits.
- Unsupported content is reported, not silently dropped.
- Source identity is distinct from source revision identity.
- Secrets and credentials are not stored in source metadata or logs.

### WF-02 — Compile evidence

1. Extract normalized text and source locations.
2. Split content into retrieval units using a versioned chunking profile.
3. Extract candidate claims and evidence spans.
4. Record extraction method, parser/model version, confidence, and limitations.
5. Allow a reviewer to validate, reject, or amend a candidate claim.

Acceptance:
- Evidence spans resolve to their source revision.
- Candidate claims are never silently marked verified.
- Every extraction run records its configuration and artifact digest.
- The platform can distinguish “no fact found” from “extraction incomplete.”

### WF-03 — Build and query a baseline RAG release

1. Select embedding and retrieval adapters.
2. Build lexical and/or vector indexes.
3. Save an immutable index manifest.
4. Run a query against the native runtime or an instrumented external runtime.
5. Inspect retrieval plan, evidence candidates, final evidence set, and source provenance.

Acceptance:
- Every query run records the release, policy, and adapter versions.
- A query can be replayed against a prior release when its source data remains available.
- Access controls apply before evidence content is sent to a generator.

### WF-04 — Detect knowledge evolution

1. Ingest a changed source revision.
2. Compile it using a pinned extraction profile.
3. Compare the new evidence against the previous revision.
4. Classify additions, modifications, removals, supersession, conflicts, and extraction uncertainty.
5. Traverse impact links to affected claims, indexes, tests, and release candidates.

Acceptance:
- A diff includes supporting old/new source locations.
- A cosmetic edit can be classified as non-material when supported by evidence.
- Uncertain semantic comparisons remain `unknown` or `needs_review`.
- Source deletion produces a tombstone/withdrawal event and triggers retention policy handling.

### WF-05 — Run mutation and regression tests

1. Select a source snapshot and test suite.
2. Select mutation operators and deterministic seeds.
3. Generate isolated mutated corpora.
4. Execute retrieval and answer tests against baseline and candidate systems.
5. Produce a report with failures, deltas, coverage, limitations, and run identity.

Acceptance:
- Mutated content cannot be written into production sources or indexes.
- Every mutation is reproducible from operator version, seed, and source revision.
- Tests distinguish expected metamorphic changes from invariant behavior.
- A failed test includes enough evidence to reproduce the failure.

### WF-06 — Optimize retrieval policy

1. Define eligible candidate strategies and workload classes.
2. Execute offline experiments against a pinned benchmark.
3. Compare quality, latency, token use, and monetary cost.
4. Generate a policy candidate and explain its behavior.
5. Promote only through release gates.

Acceptance:
- The baseline policy remains available.
- Policy selection can be deterministic and replayable.
- The optimizer cannot add an unapproved provider or data-egress route.
- Online exploration is disabled by default.

### WF-07 — Release and rollback

1. Assemble candidate knowledge, index, retrieval policy, and tests.
2. Generate a release manifest.
3. Execute required evaluation and security gates.
4. Promote to a target environment with an explicit approval policy.
5. Monitor canary results and revert to the prior release if thresholds fail.

Acceptance:
- A release references immutable artifact digests.
- Promotion is an explicit state transition with an audit record.
- Rollback does not mutate an old release; it changes the active release pointer.
- Critical access-control or provenance failures block promotion regardless of aggregate quality score.

## 3. Functional requirements

Priority: `P0` required for first useful vertical slice; `P1` required for public MVP; `P2` later.

### Project and source management

- `FR-SRC-001 P0`: Create, inspect, and archive knowledge projects.
- `FR-SRC-002 P0`: Register local filesystem sources.
- `FR-SRC-003 P0`: Create immutable source revisions and content hashes.
- `FR-SRC-004 P1`: Register Git repositories and pin commit/tree identity.
- `FR-SRC-005 P1`: Support incremental ingestion based on source revision comparison.
- `FR-SRC-006 P1`: Support source tombstones and configurable retention/erasure behavior.
- `FR-SRC-007 P2`: Add API, database, object-storage, and SaaS connectors.

### Evidence compiler

- `FR-EVD-001 P0`: Extract text from Markdown, plaintext, and HTML.
- `FR-EVD-002 P0`: Record exact source revision and source ranges for extracted evidence.
- `FR-EVD-003 P0`: Produce versioned retrieval units/chunks.
- `FR-EVD-004 P0`: Extract candidate claims with provenance and confidence.
- `FR-EVD-005 P1`: Detect candidate duplicates, conflicts, and supersession.
- `FR-EVD-006 P1`: Represent valid time separately from ingestion/recording time.
- `FR-EVD-007 P1`: Support deterministic extraction rules plus optional model-assisted extraction.
- `FR-EVD-008 P2`: Add domain-specific claim schemas and structured source adapters.

### Retrieval runtime

- `FR-RET-001 P0`: Provide a native query API.
- `FR-RET-002 P0`: Support lexical retrieval.
- `FR-RET-003 P0`: Define provider-neutral embedding and vector-search interfaces.
- `FR-RET-004 P0`: Support a hybrid retrieval plan.
- `FR-RET-005 P0`: Return evidence IDs, source locations, scores, strategy trace, and access decisions.
- `FR-RET-006 P1`: Support reranking adapters and iterative evidence expansion.
- `FR-RET-007 P1`: Support temporal and authority-aware filters.
- `FR-RET-008 P1`: Support external RAG runtime instrumentation/adapters.
- `FR-RET-009 P2`: Support graph and multi-hop retrieval strategies.

### Adaptive engine

- `FR-ADP-001 P0`: Represent retrieval strategies as versioned policies.
- `FR-ADP-002 P0`: Execute candidate policies offline against pinned workloads.
- `FR-ADP-003 P0`: Compare quality, latency, and cost with a baseline.
- `FR-ADP-004 P1`: Classify queries into configurable workload features/classes.
- `FR-ADP-005 P1`: Generate policy candidates using bounded search/optimization.
- `FR-ADP-006 P1`: Attribute validated feedback to the retrieval stages that produced it.
- `FR-ADP-007 P2`: Support contextual bandit or other online policy learning behind strict gates.
- `FR-ADP-008 P2`: Support safe policy canary and rollback.

### Mutation and evaluation

- `FR-EVL-001 P0`: Define versioned query evaluation suites.
- `FR-EVL-002 P0`: Support known-answer, expected-evidence, and retrieval relevance cases.
- `FR-EVL-003 P0`: Run corpus change regression tests.
- `FR-EVL-004 P1`: Add deterministic mutation operators.
- `FR-EVL-005 P1`: Add metamorphic test expectations.
- `FR-EVL-006 P1`: Evaluate evidence coverage, citation/source correctness, abstention, and access enforcement.
- `FR-EVL-007 P1`: Record raw measurements and evaluator versions.
- `FR-EVL-008 P2`: Support multiple generator judges and independent judge calibration.

### Release management

- `FR-REL-001 P0`: Build candidate index artifacts without overwriting active indexes.
- `FR-REL-002 P0`: Create immutable release manifests.
- `FR-REL-003 P0`: Compare candidate results against baseline.
- `FR-REL-004 P0`: Block release when required security/provenance gates fail.
- `FR-REL-005 P1`: Support promotion and rollback.
- `FR-REL-006 P1`: Support shadow replay and staged/canary promotion.
- `FR-REL-007 P1`: Provide release diff and machine-readable report.

## 4. Non-functional requirements

- `NFR-001 Reliability`: Failed ingestion, extraction, evaluation, or indexing jobs must be restartable and idempotent where practical.
- `NFR-002 Reproducibility`: Every experiment records input hashes, software versions, configuration, seeds, and nondeterministic dependencies.
- `NFR-003 Security`: Apply authorization before retrieval results are exposed or sent to model providers.
- `NFR-004 Privacy`: Raw source text, prompts, vectors, and answers are not placed in telemetry by default.
- `NFR-005 Explainability`: Every retrieval result can provide a machine-readable reason trace.
- `NFR-006 Portability`: The core runs as a single-node deployment without Kubernetes.
- `NFR-007 Extensibility`: Provider, source, vector-store, reranker, parser, and evaluator integrations use versioned contracts.
- `NFR-008 Performance`: Initial targets must be measured on a documented corpus and hardware profile; no unsubstantiated latency promise.
- `NFR-009 Cost control`: Model-assisted extraction and evaluation support explicit token/cost budgets and local-only modes.
- `NFR-010 Compatibility`: Integrations must not force downstream consumers to adopt the platform's internal database schema.

## 5. Explicitly deferred requirements

- Multi-tenant hosted SaaS billing.
- Kubernetes-native distributed worker orchestration.
- Automatic online learning on all production traffic.
- Full enterprise connector catalogue.
- Multimodal evidence compiler.
- Fine-tuning or model training.
- Full-featured visual workflow editor.

## 6. MVP exit criteria

The MVP is complete only when a clean installation can execute the end-to-end workflow described in `README.md`, with automated tests proving source immutability, provenance resolution, reproducible eval runs, blocked unsafe promotions, and rollback.
