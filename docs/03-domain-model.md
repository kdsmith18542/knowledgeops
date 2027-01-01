# 03 — Domain Model and Evidence Semantics

## 1. Modeling rule

The platform models **source-backed evidence and claims**, not universal truth. A claim is a normalized assertion extracted from a source or supplied by a trusted structured source. Its status, authority, confidence, and time validity are separate dimensions.

Do not collapse all evidence about the same subject/predicate into one mutable “truth” record.

## 2. Core entities

### Project

A tenant/workspace boundary for sources, policies, retrieval workloads, tests, and releases.

### Source

A configured origin such as a directory, Git repository, database, API, or document store. Has stable source ID, source type, owner, classification, authority profile, access policy, and retention policy.

### SourceRevision

An immutable revision of a source. References a provider-native revision when possible (Git commit/tree, API ETag, database watermark) plus a platform snapshot digest. A source can have many revisions.

### SourceDocument

A logical document/file within a source. Document identity is stable across revisions when reliably detectable. Path/name alone is not a durable identity.

### EvidenceRecord

A source-backed span or structured record. Includes source revision, document, source location, extraction method/version, content hash, sensitivity label, and optional normalized text. Evidence identity is deterministic from the pinned source revision, location, and canonical extraction inputs where possible.

### Claim

A candidate normalized assertion with:
- subject;
- predicate;
- object/value;
- optional unit, qualifiers, scope, polarity, and language;
- temporal validity;
- claim provenance links;
- extraction confidence;
- validation state;
- authority metadata;
- conflict/supersession relationships.

### ClaimEvidence

A many-to-many relation between claims and evidence records. One claim may have multiple supporting or contradicting evidence records; one evidence record may support multiple claims.

### RetrievalUnit

A versioned text or structured unit produced for retrieval. It references the evidence and source revision from which it was derived. Chunking is a downstream representation, not the canonical fact model.

### IndexArtifact

An immutable manifest for a lexical/vector/graph index build. Records backend, model, dimensions, normalization, chunk profile, content digest, and source/evidence inputs.

### QueryCase

A versioned evaluation case with query, query class/features, expected claims/evidence, expected temporal scope, permissions context, and expected answer/abstention behavior.

### QueryRun

A single execution against a pinned release/policy. Records retrieval plan, candidate evidence IDs, selected evidence IDs, scores, filters, model/provider calls, timing/cost metrics, and final result metadata.

### RetrievalPolicy

An immutable configuration and/or executable policy descriptor defining query feature extraction, allowed strategies, candidate generation, fusion, reranking, evidence limits, constraints, and fallback behavior.

### Experiment

A reproducible comparison of one or more candidate policies/configurations against a pinned workload and corpus snapshot.

### Mutation

A reproducible transformation applied to an isolated corpus snapshot, with operator, version, parameters, seed, parent revision, and generated artifact digest.

### Release

An immutable manifest binding source snapshots, compiler outputs, claims/evidence set, indexes, retrieval policy, evaluator versions, test suite, results, and deployment metadata.

## 3. Claim states

Suggested states:
- `candidate`: machine-extracted, not reviewed.
- `supported`: has one or more configured supporting evidence records but is not manually or independently verified.
- `verified`: validation process has met the project's configured criteria.
- `disputed`: credible conflicting evidence exists.
- `superseded`: a later claim or source revision explicitly supersedes it.
- `withdrawn`: originating evidence/source was withdrawn or deleted.
- `rejected`: reviewer or deterministic rule rejected the extraction.
- `unknown`: evidence is insufficient or extraction is incomplete.

A claim can be `supported` and still conflict with another supported claim. Do not define `verified` as merely “an LLM agrees.”

## 4. Temporal model

Use at least two separate time axes:

- **Valid time:** when the claim is asserted to be true in the modeled world (`valid_from`, `valid_to`, possibly unknown).
- **Transaction/recorded time:** when the platform learned or stored the claim (`recorded_at`, `withdrawn_at`).

A historical query should be able to ask what was believed/recorded at a past time and what the evidence says was valid at that past time. Keep those questions distinct.

Do not infer valid time from ingestion time. If a source says “effective 2025-04-01,” preserve that date as source-backed metadata; otherwise leave validity unknown.

## 5. Provenance model

Every evidence link should identify:
- source ID and source revision ID;
- logical document ID;
- source-native locator (path, URL, row/key, page, section, or record key);
- byte/line/page range when available;
- normalized content hash;
- extraction method and parser/model version;
- transformation lineage (OCR, HTML extraction, chunking, etc.);
- completeness and diagnostics.

The platform must distinguish a direct source assertion from a model-derived inference. Derived claims carry links to all input evidence and the derivation method.

## 6. Authority and confidence are separate

- **Authority:** project-configured trust level of a source for a particular domain/scope.
- **Confidence:** confidence in extraction or resolution, not a guarantee that the source is true.
- **Validation state:** whether a defined validation criterion has been met.

A source can be authoritative but extraction confidence low. A claim can be extracted confidently from an unreliable source. Do not combine these into one score.

## 7. Conflict and supersession

Conflict records should include:
- claims involved;
- conflicting dimensions (value, scope, time, entity identity, policy interpretation);
- evidence for each side;
- detection method and confidence;
- resolution state (`unresolved`, `explained_by_scope`, `resolved_by_authority`, `resolved_by_time`, `human_resolved`).

Supersession is not the same as contradiction. A new policy version may supersede an old policy without making the old policy historically false.

## 8. Identity and hashing

Use stable opaque IDs plus content digests. Suggested ID prefixes are descriptive but not normative:

- `proj_`, `src_`, `srev_`, `doc_`, `ev_`, `clm_`, `runit_`, `idx_`, `qcase_`, `qrun_`, `pol_`, `exp_`, `mut_`, `rel_`.

Canonical serialization must define field ordering, Unicode normalization policy, timestamp representation, and numeric formatting before deterministic IDs are treated as stable public contracts.

## 9. Deletion and tombstones

Immutability must not override lawful deletion or retention requirements. Model a source/document tombstone, restrict access immediately, and apply configured content erasure. Where legal/policy requirements mandate deletion, encrypt content blobs with per-artifact data keys and support cryptographic erasure of those keys. Keep only minimal tombstone/audit metadata permitted by policy.

A historical release may become non-replayable after required source erasure. It must then be marked as such rather than claiming full reproducibility.

## 10. Example claim record

Illustrative only; schema is not frozen:

```json
{
  "claim_id": "clm_example",
  "subject": { "type": "product", "id": "product-x" },
  "predicate": "maximum_operating_temperature",
  "object": { "type": "quantity", "value": 95, "unit": "degree_celsius" },
  "scope": { "region": "global", "product_version": "3" },
  "valid_time": { "from": "2026-10-01", "to": null },
  "recorded_at": "2026-12-31T00:00:00Z",
  "state": "candidate",
  "extraction_confidence": 0.91,
  "authority_profile": "manufacturer-specification",
  "evidence_ids": ["ev_example"],
  "limitations": []
}
```
