# 08 — Knowledge Release Engineering

## 1. Purpose

Treat source/evidence/index/retrieval changes as a versioned release process. A release is an immutable bundle of the knowledge and retrieval configuration that is allowed to serve queries.

## 2. Release contents

A release manifest should pin:
- project and release ID;
- source snapshot IDs and digests;
- connector versions and native source revisions;
- compiler/parser/extractor versions and configuration digests;
- evidence and claim set digest;
- retrieval unit/chunking profile;
- embedding provider/model/revision, tokenizer, pooling, normalization, and dimensions;
- lexical/vector index artifact identifiers and digests;
- vector backend and index parameters;
- retrieval policy ID/version and optimizer provenance;
- generator provider/model and prompt/template digest, if generation is included;
- evaluation suite IDs/versions and mutation suite/operator versions;
- evaluation run IDs and gate results;
- software build version and dependency lock digest;
- security/access policy digest;
- artifact storage locators and encryption metadata;
- completeness/limitations and reproducibility status.

## 3. Release state machine

```mermaid
stateDiagram-v2
    [*] --> Draft
    Draft --> Building
    Building --> Evaluating
    Evaluating --> Rejected
    Evaluating --> Candidate
    Candidate --> Approved
    Approved --> Shadow
    Shadow --> Canary
    Canary --> Promoted
    Canary --> RolledBack
    Promoted --> RolledBack
    Rejected --> [*]
    RolledBack --> [*]
```

For the initial MVP, `Shadow`, `Canary`, and automated promotion may be represented as planned states but not implemented. Manual single-node promotion and pointer rollback are sufficient.

## 4. Candidate build process

1. Pin inputs and configuration.
2. Build candidate evidence set.
3. Build candidate retrieval units and indexes in isolation.
4. Run candidate validation and integrity checks.
5. Execute fixed baseline and candidate query workloads.
6. Run affected regression tests and required mutation tests.
7. Calculate quality, cost, latency, completeness, and security gates.
8. Generate immutable release manifest and report.
9. Require approval according to project policy.

Candidate artifacts must never overwrite the active release while building or evaluating.

## 5. Gate model

Gates have severity and policy scope.

### Hard gates
- source/artifact digest mismatch;
- schema validation failure;
- missing provenance where required;
- unauthorized evidence exposure;
- prohibited provider egress;
- required security/mutation test failure;
- index/model metadata incompatibility;
- critical query class below its minimum threshold;
- artifact not available or manifest not verifiable.

### Quality gates
- aggregate retrieval/answer metrics;
- per-query-class metrics;
- temporal/conflict/abstention performance;
- evidence coverage;
- regression delta compared with baseline.

### Operational gates
- latency and cost limits;
- worker resource budgets;
- timeout/error rates;
- availability of configured adapters.

A weighted overall score must never override a hard gate.

## 6. Promotion and active pointer

Promotion is a separate explicit operation that updates the active release pointer. It must:
- verify approved release state;
- verify artifact digests before activation;
- write an immutable promotion event;
- record actor, time, target environment, old release and new release;
- retain the old active pointer for rollback;
- prevent a concurrent stale promotion from overwriting a newer release (optimistic concurrency/version check).

## 7. Rollback

Rollback sets the active pointer to a previously approved release. It does not edit the previous manifest. Rollback may be blocked if a release's source content has been legally erased or a security revocation applies; in that case show the exact reason and require a new safe build.

## 8. Shadow and canary behavior

P1/P2:
- Shadow candidate policies on a sampled workload without changing user-visible responses.
- Store candidate metrics and policy traces with privacy-safe identifiers.
- Canary only on eligible traffic after hard security gates pass.
- Limit traffic percentage, duration, and data classes.
- Automatically roll back if hard thresholds fail.
- Keep exploration disabled for sensitive or regulated projects unless explicitly allowed.

## 9. Reproducibility tiers

- `bitwise_reproducible`: all relevant outputs deterministic under pinned environment.
- `artifact_reproducible`: exact artifacts are retained and verifiable, but rebuild may differ.
- `procedurally_reproducible`: inputs/configuration are pinned and re-execution is possible, but external model/provider nondeterminism may differ.
- `partially_reproducible`: one or more required inputs have been erased or are unavailable.
- `not_reproducible`: insufficient metadata/artifacts.

Do not claim bitwise reproducibility for stochastic hosted model APIs.

## 10. Release diff

Compare releases by dimensions:
- source revision changes;
- evidence/claim additions, withdrawals, modifications, conflicts;
- extraction/chunking changes;
- embedding model/index changes;
- retrieval policy changes;
- generator/prompt changes;
- test suite/evaluator changes;
- metrics deltas and gate status;
- permissions/egress/retention changes.

## 11. MVP release scope

Implement immutable manifest, isolated candidate index, baseline/candidate evaluation, hard gates, manual promote, active pointer, and pointer rollback. Defer automated canary routing until runtime instrumentation and access-control tests are proven.
