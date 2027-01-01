# 10 — Implementation Roadmap

## 1. Delivery strategy

Ship one useful command first, prove it on real document changes, then add capabilities in order. Later phases are not commitments: Phases 5 and 6 start only if their decision tests pass.

## 2. Phases

### Phase 0 — Repository and contract lock

Deliverables:
- final project name decision (the license is Apache 2.0);
- domain glossary and v1 draft schemas for test cases, target responses, check results and release manifests;
- section alignment rule and label change classes written down with worked examples;
- target adapter contract;
- threat model for the update check;
- architecture tests preventing dependencies on PCARA internals, QuiltMesh internals, VibeCosystem, rnd, PIE or agent frameworks.

Exit gate:
- every MVP requirement maps to a work package in `11-mvp-backlog.md`;
- every overlap has an owner/integration decision;
- default thresholds in `12-research-and-benchmark-plan.md` are fixed.

### Phase 1 — Update check (MVP build)

Deliverables:
- one .NET command that compares two document folders;
- Markdown, plain-text and HTML extraction with source locations;
- section alignment and label matching;
- HTTP, local-command and saved-response target adapters;
- built-in BM25 reference search;
- lost-evidence, outdated-evidence and permission checks;
- Markdown/JSON report, release manifest, check result and exit codes.

Exit gate:
- the same inputs and saved responses give the same report;
- labels that no longer match are never scored;
- a skipped or failed required check cannot produce a pass;
- the maintainer's own search application is connected without changing its retriever;
- a target that the maintainer did not write is connected through the same contract.

### Phase 2 — Real-revision validation and claim decision (completes the MVP)

Deliverables:
- a prepared set of real document revisions with marked evidence, from the maintainer's public projects first and VersionQA second;
- measured miss rate, false alarms and sample sizes for the update check;
- the claim decision test in `12-research-and-benchmark-plan.md`, section 7;

Exit gate:
- results are published, including failures;
- a recorded decision says whether claims become Phase 5 or stay out.

### Phase 3 — Release switching and rollback

Deliverables:
- persistent registry and job records;
- MCP target adapter;
- approval, promotion, active version and rollback;
- release comparison;
- Git source adapter.

Exit gate:
- rollback is tested;
- a failed or incomplete candidate cannot be activated;
- a concurrent stale promotion is rejected.

### Phase 4 — Mutation lab and answer checks

Deliverables:
- deterministic mutation framework and initial operators;
- metamorphic assertions;
- checks on answers returned by the target application;
- human-label import and judge calibration;
- model access through standard endpoints, tested first with the maintainer's own inference server and then with an unrelated one.

Exit gate:
- mutation tests reproduce from pinned seeds;
- mutation results are reported apart from real-revision results;
- reports separate retrieval, generation and evaluator failures.

### Phase 5 — Claims (conditional)

Starts only if the claim decision test passes.

Deliverables:
- candidate claim extraction with evidence spans;
- claim comparison, temporal validity, conflict and supersession candidates;
- review workflow.

Exit gate:
- uncertain mappings are marked unknown;
- claims still meet the decision test's pass mark on held-out revisions.

### Phase 6 — Retrieval optimizer (conditional)

Starts only after the best fixed setup, including a reranker, has been measured.

Deliverables:
- versioned retrieval policies and offline search;
- quality, cost and latency comparison;
- reproducible experiment records.

Exit gate:
- the optimizer beats the best fixed setup on held-out workloads without breaking a critical query class;
- no unbounded online changes.

### Phase 7 — Shadow/canary and ecosystem adapters

Deliverables:
- shadow execution and controlled canary routing with automatic rollback;
- PCARA adapter;
- further embedding, inference and source adapters based on demand.

Exit gate:
- conformance tests pass;
- canary cannot bypass permission, egress or release gates.

### Phase 8 — Production hardening

Deliverables:
- backup/restore, load and storage benchmarks;
- retention/deletion verification;
- authentication/authorization hardening;
- packaging, migration and upgrade strategy.

Exit gate:
- restore drill succeeds;
- deletion and permission revocation tests pass;
- threat model reviewed.

## 3. Dependencies

```mermaid
flowchart TD
    P0[Phase 0: Contracts] --> P1[Phase 1: Update check]
    P1 --> P2[Phase 2: Real revisions + claim decision]
    P2 --> P3[Phase 3: Switch and roll back]
    P3 --> P4[Phase 4: Mutation lab + answers]
    P2 -. only if the test passes .-> P5[Phase 5: Claims]
    P4 -. only after a fixed baseline .-> P6[Phase 6: Optimizer]
    P4 --> P7[Phase 7: Shadow / canary + adapters]
    P7 --> P8[Phase 8: Hardening]
```

## 4. Scope controls

Do not start a new phase while the previous phase has unresolved hard-gate failures. Research spikes can run in parallel, but they must not expand product scope without an ADR and acceptance criteria.

## 5. First milestone

**M1: Check one real document update**

Take two real versions of one of the maintainer's public documentation sets and their own search application. Show which tests are still comparable, which evidence was lost, and which answers could now rest on outdated text.
