# 08 — Knowledge Release Engineering

## 1. Purpose

Treat document, index and retrieval changes as a versioned release process. The MVP records and checks a candidate. Phase 3 adds switching the live version and rollback.

## 2. Three separate records

| Record | Contents | Can change? |
|---|---|---|
| **Release manifest** | What the candidate is made of | Never |
| **Check result** | One run of the checks on a manifest, with findings and gate results | Never; a new run adds a new result |
| **Release event** | Approval, promotion, replacement, rollback or withdrawal | Append-only |

A manifest contains no status, scores or gate results, because those arrive after it is written. Current status is worked out from the events.

## 3. Release manifest

MVP:
- schema version and release ID;
- old and new document revision digests, and Git commits if known;
- reader and section-alignment versions;
- target adapter, and the target's own version and configuration as it reports them;
- test suite ID, version and digest;
- software version;
- completeness and limitations.

When the platform builds the index itself (later), also pin:
- chunking profile;
- embedding provider, model revision, tokenizer, pooling, normalization and dimensions;
- a digest of the stored vectors and the index settings;
- retrieval configuration, and generator and prompt digests if used;
- access-policy digest.

An approximate vector index can differ between builds from the same input. Hash the vectors and settings, not the index file. Use exact search first, and measure an approximate index against it before relying on it.

If the target cannot report its version or configuration, record that as a limitation. The result then applies only to the responses that were recorded.

## 4. Check result

- manifest digest;
- time, actor and run ID;
- outcome;
- gate results with the measured value, threshold and number of tests;
- test counts by class;
- findings;
- digest of the saved target responses.

| Outcome | Exit code | Meaning |
|---|---|---|
| `pass` | 0 | Every required check ran and passed |
| `fail` | 1 | At least one gate failed |
| `incomplete` | 2 | No gate failed, but a required check or label review is missing |
| `error` | 3 | The run could not be completed |

## 5. Gate model

### Hard gates
- permission leak;
- critical stable test lost its evidence;
- outdated evidence returned for a critical test;
- digest mismatch or invalid schema.

A required check that did not run makes the result incomplete.

### Quality gates
- drop in recall@K on stable tests;
- number of tests waiting for review.

### Later gates
- answer, temporal, conflict and abstention results;
- latency, cost and error limits;
- prohibited provider egress;
- incompatible index or model metadata.

Default numbers are in `12-research-and-benchmark-plan.md`, section 6. A project can change them, and the values used are stored with the result. An average score never overrides a hard gate.

## 6. Release states (Phase 3)

```mermaid
stateDiagram-v2
    [*] --> Candidate
    Candidate --> Rejected
    Candidate --> Approved
    Approved --> Active: promote
    Active --> Superseded: newer release promoted
    Active --> RolledBack: rolled back
    Superseded --> Active: roll back to this release
    RolledBack --> Approved: new check and approval
    Superseded --> Withdrawn
    RolledBack --> Withdrawn
    Approved --> Withdrawn
    Rejected --> [*]
    Withdrawn --> [*]
```

- Only one release is active in an environment.
- A rolled-back release is not a dead end. It needs a new check and approval before it can be active again.
- `Withdrawn` means the release may not be used again, for example after required erasure.
- Shadow and canary are rollout modes of an approved release in Phase 7, not extra lifecycle states.

## 7. Promotion (Phase 3)

Promotion is an explicit operation that changes the active version. It must:
- require an approval and a passing check result for the same manifest;
- verify digests first;
- record actor, time, environment, and old and new release;
- keep the old release available;
- reject a stale promotion when another release became active in the meantime.

The platform can only switch a target that offers a way to do so, such as an index alias. For other targets it records the decision and the user performs the switch.

## 8. Rollback (Phase 3)

Rollback makes an earlier approved release active. It never edits a manifest. It is blocked when that release's content was erased or its access was revoked. In that case show the reason and require a new build.

## 9. Shadow and canary (Phase 7)

- Run candidates on sampled questions without changing what users see.
- Use canary only after hard gates pass, with limits on traffic, duration and data classes.
- Roll back automatically when a hard threshold fails.
- Keep both off for sensitive projects unless explicitly allowed.

## 10. Reproducibility levels

- `bitwise_reproducible`: all relevant outputs are identical in a pinned environment.
- `artifact_reproducible`: exact artifacts are kept and verifiable, but a rebuild may differ.
- `procedurally_reproducible`: inputs and configuration are pinned, but external behavior may differ.
- `partially_reproducible`: some required inputs were erased or are unavailable.
- `not_reproducible`: information is missing.

With saved responses, the report is reproducible even when the live application is not. Do not claim bitwise reproducibility for hosted model APIs.

## 11. Comparing releases (Phase 3)

Compare documents, sections, test classes, target configuration, suites, evaluator versions, findings, metrics and permissions. Later add embedding, index, prompt and claim changes.

## 12. MVP scope

Implement the manifest, check result, gates, exit codes and reports. Live switching, approval, rollback and canary are later phases.
