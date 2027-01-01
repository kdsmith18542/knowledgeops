# 06 — Adaptive Retrieval Engine Specification

## 1. Purpose

Provide a native retrieval runtime and a controlled mechanism for discovering which retrieval strategy works best for different query workloads, knowledge states, and constraints.

The engine optimizes **retrieval policy**, not authoritative knowledge. It does not autonomously rewrite claims or source documents.

## 2. Retrieval request/result separation

A query request contains:
- project and active/candidate release ID;
- query text and optional structured filters;
- caller identity and permission context;
- temporal scope (`current`, `as_of`, `valid_during`, or explicit interval);
- requested response mode (`evidence_only` or `generate`);
- latency/cost/context budget;
- optional trace/retention preferences.

A retrieval response contains:
- selected evidence IDs and source locators;
- candidate list and retrieval stage scores where permitted;
- retrieval policy/version and selected strategy;
- temporal/authority/access filters applied;
- evidence coverage and conflict/uncertainty flags;
- latency and resource measurements;
- optional generator output and citations;
- explicit abstention reason where no supported answer is available.

## 3. Baseline retrieval strategies

P0:
- lexical/full-text search;
- vector dense retrieval via adapter;
- hybrid fusion (e.g., reciprocal-rank fusion or calibrated weighted fusion).

P1:
- reranking adapter;
- query rewriting;
- temporal filtering;
- authority-aware ranking;
- parent/section expansion;
- iterative evidence expansion with bounded steps.

P2:
- graph traversal and multi-hop retrieval;
- multi-vector or late-interaction retrieval;
- query decomposition and parallel hypotheses;
- modality-specific retrieval.

Each strategy is versioned and testable in isolation.

## 4. Query feature extraction

The initial feature extractor should be explainable and bounded. Candidate features:
- exact identifier/quoted phrase presence;
- query length and token count;
- presence of dates/time phrases;
- named entity/identifier patterns;
- numeric/unit patterns;
- question form (definition, lookup, comparison, multi-hop, historical, procedural);
- detected domain/project tags;
- whether the query requests evidence/citations;
- user-supplied filters and budget.

LLM-based classification may be offered as an optional feature, but its provider, model, prompt version, output schema, and cost must be recorded. A deterministic fallback must exist.

## 5. Retrieval policy descriptor

A policy includes:
- policy ID/version and parent policy;
- allowed strategy candidates;
- query feature rules/model;
- candidate counts per stage;
- fusion configuration;
- reranker identity/version;
- temporal/authority/conflict rules;
- max context and evidence diversity settings;
- per-stage timeout and budget;
- access-control mode;
- fallback behavior;
- exploration mode (`off`, `shadow`, `canary`);
- deterministic seed where applicable.

The policy must be serializable and schema-versioned. Dynamic executable code/plugins are out of scope for the first release; use declarative configurations and approved built-in strategies.

## 6. Adaptive optimization loop

```mermaid
flowchart TD
    A[Pin Corpus + Query Workload] --> B[Generate Candidate Policies]
    B --> C[Run Offline Evaluations]
    C --> D[Compute Quality / Cost / Latency]
    D --> E[Compare Against Baseline]
    E --> F{Meets Constraints?}
    F -- No --> G[Reject / Record Failure]
    F -- Yes --> H[Create Policy Candidate]
    H --> I[Mutation + Regression Gates]
    I --> J{All Gates Pass?}
    J -- No --> G
    J -- Yes --> K[Candidate Release]
```

Candidate generation can begin with grid/search over parameters and later incorporate evolutionary search, Bayesian optimization, contextual bandits, or other algorithms. Do not pick an algorithm by fashion; benchmark it against simple baselines.

## 7. Optimization objective

Treat retrieval selection as a constrained multi-objective problem, not a single opaque score.

Quality dimensions:
- expected evidence recall/coverage;
- ranking quality (MRR, nDCG, Recall@K);
- source/citation correctness;
- temporal correctness;
- conflict recognition;
- access-control correctness;
- answer faithfulness/correctness when generation is enabled;
- abstention quality.

Operational dimensions:
- p50/p95 latency;
- tokens consumed;
- provider cost;
- vector/CPU/memory usage;
- failure and timeout rate.

Hard constraints include zero known permission leakage, supported evidence requirement for strict answer modes, and minimum test coverage. Weighted objectives may be used only after constraints are satisfied. Present Pareto frontiers when quality/cost tradeoffs are real.

## 8. Feedback model

Separate feedback classes:
- `human_verified_correct`;
- `human_corrected`;
- `human_rejected`;
- `source_owner_confirmed`;
- `automated_assertion_passed`;
- `automated_judge_only`;
- `implicit_behavioral_signal`;
- `unverified`.

Only configured high-confidence feedback can influence persistent policy training. Clicks, dwell time, raw thumbs-up, and generated self-evaluations are weak signals. They must not be treated as factual verification.

Feedback records must identify the query run, release, policy, user/actor class, evidence items, timestamp, and validation provenance, while respecting privacy/retention settings.

## 9. Learning modes and gates

### Mode 0 — static

Fixed policy, no learning. Default safe mode.

### Mode 1 — offline optimizer

Generate and evaluate candidate policies on pinned datasets. This is the first adaptive capability to ship.

### Mode 2 — shadow adaptation

Evaluate alternate policies in parallel without changing user-visible results. Compare outcomes against the active policy.

### Mode 3 — bounded canary

Route a controlled fraction of eligible, non-sensitive workload to a candidate policy. Roll back automatically on configured regression, latency, permission, or failure thresholds.

### Mode 4 — contextual/online learning

Deferred until data quality, reward attribution, and canary safety are demonstrated. Exploration remains bounded; sensitive projects may forbid it entirely.

## 10. Safety invariants

- The adaptive engine cannot create or edit source claims.
- No candidate policy can broaden source permissions or provider egress scope.
- Access filtering occurs before evidence is returned or sent to a generator.
- Historical and current evidence are not merged without explicit temporal rules.
- No policy promotion is allowed on average quality alone if a critical query class regresses beyond its gate.
- Candidate policy changes are immutable and reversible.
- Offline benchmarks are pinned; changing the benchmark creates a new experiment, not an overwrite.
- The active baseline remains selectable.

## 11. External runtime mode

For third-party RAG systems, the platform may receive trace events through an adapter:
- query ID;
- source/revision and chunk/evidence identifiers when available;
- retrieval strategy and configuration;
- model/provider IDs;
- selected evidence IDs and rank;
- timing/cost metrics;
- final citations/answer metadata;
- permission decision.

If an external system cannot provide source lineage or evidence IDs, the adapter must label that limitation. Do not fabricate complete provenance from plain text traces.

## 12. MVP acceptance

- Two or more policies can be compared against the same fixed query suite.
- Policy config and results can be replayed from pinned artifacts.
- A policy candidate can be rejected for class-specific regression even when aggregate score improves.
- Static mode works without learning providers.
- Offline optimization can run without modifying the active release.
