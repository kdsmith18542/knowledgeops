# 10 — Implementation Roadmap

## 1. Delivery strategy

Build the hybrid architecture from the beginning, but release value in dependency order. The adaptive engine is a first-class subsystem with versioned interfaces in Phase 0; autonomous production learning is not an MVP requirement.

## 2. Phases

### Phase 0 — Repository and contract lock

Deliverables:
- final project name/repository/license decision;
- domain glossary and frozen v1 draft schemas;
- adapter boundary definitions;
- threat model and deployment assumptions;
- architecture tests preventing dependencies on PCARA internals, QuiltMesh internals, VibeCosystem, rnd, PIE, or agent frameworks;
- seed benchmark plan.

Exit gate:
- every new feature maps to one of the four owned engines;
- every overlap has an owner/integration decision;
- no unresolved decision blocks the first vertical slice.

### Phase 1 — Evidence and source vertical slice

Deliverables:
- .NET solution skeleton;
- project/source registration;
- local filesystem connector;
- immutable source revisions and content-addressed blob store;
- Markdown/plain-text/HTML extraction;
- source maps and retrieval units;
- candidate claim and evidence record model;
- basic CLI and REST endpoints;
- schema and golden tests.

Exit gate:
- re-ingestion is idempotent;
- source locators resolve;
- incomplete extraction is explicit;
- no model provider required.

### Phase 2 — Native retrieval and baseline evaluation

Deliverables:
- lexical search;
- embedding adapter contract and one working provider adapter;
- pgvector adapter;
- hybrid retrieval;
- query trace with evidence IDs and permissions context;
- fixed query suite and baseline metrics;
- evidence-only query API.

Exit gate:
- same pinned corpus/policy/benchmark can be replayed;
- access filtering happens before content egress;
- result provenance is inspectable.

### Phase 3 — Knowledge evolution and regression

Deliverables:
- source revision comparison;
- semantic evidence/claim diff;
- temporal claim fields;
- conflict/supersession candidates;
- impact traversal to retrieval units, index artifacts, and tests;
- automatic affected test-case selection;
- candidate index builds.

Exit gate:
- controlled changes generate expected diffs;
- uncertain mappings are marked unknown;
- candidate index does not overwrite active index.

### Phase 4 — Mutation and robust evaluation lab

Deliverables:
- deterministic mutation framework;
- initial mutation operator set;
- metamorphic assertions;
- retrieval, citation, temporal, conflict, abstention, and access metrics;
- baseline/candidate comparison reports;
- human-label import and LLM-judge calibration harness.

Exit gate:
- mutation tests reproduce from pinned seeds;
- test reports separate retrieval, generation, and evaluator failures;
- security gates cannot be overridden by aggregate scores.

### Phase 5 — Knowledge release controller

Deliverables:
- immutable release manifest;
- release state machine;
- hard/quality/operational gates;
- manual approval and promotion;
- active release pointer;
- rollback;
- release diff.

Exit gate:
- a complete release can be rebuilt or accurately labelled by reproducibility tier;
- rollback is tested;
- failed candidate is never activated.

### Phase 6 — Adaptive retrieval optimizer

Deliverables:
- workload feature extractor;
- candidate retrieval policy generator;
- offline search/optimization methods;
- multi-objective comparison and Pareto reporting;
- policy explanation and reproducible experiment records;
- retrieval-policy release integration.

Exit gate:
- optimizer beats or usefully trades off against static baselines on at least one held-out workload without violating critical query-class gates;
- no unbounded online changes.

### Phase 7 — Shadow/canary adaptation and ecosystem adapters

Deliverables:
- shadow policy execution;
- controlled canary routing;
- automatic rollback thresholds;
- PCARA adapter;
- QuiltMesh/GoEdgeInfer/Skippy embedding or inference adapters as appropriate;
- external RAG instrumentation contract;
- API/database/source connectors based on validated demand.

Exit gate:
- integration conformance tests pass;
- canary cannot bypass permissions/egress/release gates;
- failed adapters degrade safely.

### Phase 8 — Production hardening

Deliverables:
- operational backup/restore;
- load and storage benchmarks;
- retention/deletion verification;
- authentication/authorization hardening;
- cross-platform packaging where required;
- migration/upgrade strategy;
- documentation and reproducible installation.

Exit gate:
- restore drill succeeds;
- data deletion and permission revocation tests pass;
- performance/resource envelope is documented;
- threat model reviewed.

## 3. Dependencies

```mermaid
flowchart TD
    P0[Phase 0: Contracts] --> P1[Phase 1: Evidence]
    P1 --> P2[Phase 2: Retrieval + Baseline Eval]
    P2 --> P3[Phase 3: Knowledge Evolution]
    P3 --> P4[Phase 4: Mutation Lab]
    P4 --> P5[Phase 5: Release Controller]
    P5 --> P6[Phase 6: Offline Adaptive Optimizer]
    P6 --> P7[Phase 7: Shadow / Canary + Adapters]
    P7 --> P8[Phase 8: Hardening]
```

Some foundational interfaces for later phases are defined during Phase 0/1, but implementation order should respect the dependency chain.

## 4. Scope controls

Do not start a new phase while the previous phase has unresolved hard-gate failures. Research spikes can run in parallel, but they must not expand product scope without an ADR and acceptance criteria.

## 5. Suggested first milestone

**M1: Reproducible evidence-backed local RAG**

A local filesystem corpus can be ingested, compiled, queried, changed, diffed, evaluated, and promoted as a new release. A developer can inspect exactly which evidence changed and which benchmark cases were affected.

This is the first meaningful product demonstration. It is intentionally narrower than the full vision.
