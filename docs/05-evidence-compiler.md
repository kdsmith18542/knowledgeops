# 05 — Evidence Compiler Specification

## 1. Purpose

Transform source revisions into traceable evidence, candidate claims, and retrieval units. The compiler is not a truth engine. It creates versioned interpretations with explicit limitations.

## 2. Compiler pipeline

```mermaid
flowchart TD
    A[Pinned Source Revision] --> B[Format Detection]
    B --> C[Parsing / Extraction]
    C --> D[Canonical Text + Source Map]
    D --> E[Section / Structure Detection]
    E --> F[Retrieval Unit Generation]
    E --> G[Claim Candidate Extraction]
    G --> H[Claim Normalization]
    H --> I[Evidence Linking + Confidence]
    F --> J[Compiler Manifest]
    I --> J
    J --> K[Validation / Completeness Report]
```

## 3. Input contract

A compile request must pin:
- project ID;
- source ID and source revision ID;
- source artifact digest;
- connector and connector version;
- parser profile/version;
- extraction profile/version;
- chunking profile/version;
- language/locale hints;
- data classification and access policy;
- optional model provider/model revision and egress authorization;
- resource/time/token budgets.

## 4. Initial supported formats

P0:
- Markdown;
- plain text;
- HTML.

P1:
- PDF with text extraction and page locators;
- JSON and YAML structured records;
- CSV/TSV with row/column locators;
- Git repository documentation exports;
- source adapters importing PCARA exports.

P2:
- DOCX, XLSX, PPTX;
- email and ticket exports;
- image/PDF OCR;
- audio/video transcripts;
- database/API structured snapshots.

OCR and multimodal extraction must be separate opt-in capabilities with their own quality and provenance limitations.

## 5. Canonical text and source maps

Each extracted document should include:
- normalized text artifact;
- original source revision reference;
- mapping from normalized character/byte ranges to source-native locations;
- extraction warnings and skipped sections;
- parser version and configuration digest;
- raw content digest and normalized content digest.

Normalization must not erase meaning. Preserve original text or a reference to it. Unicode normalization, whitespace normalization, HTML cleanup, table conversion, and boilerplate removal must each be versioned transformations.

## 6. Retrieval units

A retrieval unit is a downstream search representation. It may be a paragraph, section, row, table segment, code excerpt supplied by PCARA, or semantic grouping. Each unit records:
- retrieval unit ID;
- parent document and source revision;
- source location map;
- text content digest;
- section/heading path;
- chunking algorithm/version and parameters;
- token count by the selected tokenizer, if known;
- linked evidence records/claims;
- ACL/classification metadata.

Never treat chunk IDs as permanent knowledge identities. Rechunking may produce different retrieval units while the source evidence and claims remain stable.

## 7. Claim extraction modes

### Deterministic extraction

- structured schemas and records;
- dates, quantities, identifiers and key/value facts;
- explicit headings, tables, metadata and version declarations;
- source-specific extractors.

### Model-assisted extraction

- candidate subject/predicate/object extraction;
- relation and scope extraction;
- temporal expression candidates;
- candidate duplicate/conflict detection;
- claim normalization suggestions.

Requirements for model-assisted mode:
- schema-constrained output;
- exact evidence span references;
- reject or quarantine claims with unsupported span references;
- provider/model/prompt/template version recorded;
- explicit egress classification and budget;
- no secret or sensitive source content sent without explicit policy authorization;
- model output remains `candidate` unless separate validation rules elevate it.

## 8. Evidence quality and completeness

Track at least:
- `parsed`, `partial`, `failed`, `skipped` status;
- source coverage (bytes/pages/rows/items discovered and processed);
- parser diagnostics;
- claims extracted and rejected;
- orphan claims with no valid evidence link;
- unsupported content types;
- truncated/over-limit sections;
- ambiguous entity references;
- model-assisted extraction call failures and budget exhaustion.

A successful process exit must not imply complete extraction. Reports must state what was not examined.

## 9. Semantic source diff

Compare two compiled source revisions in layers:

1. **Byte/content diff:** exact source changes.
2. **Structure diff:** changed sections, tables, records, headings, metadata.
3. **Evidence diff:** added, removed, modified, relocated, or unresolvable evidence spans.
4. **Claim diff:** added, withdrawn, materially modified, unchanged, superseded, or uncertain claims.
5. **Relationship diff:** conflict added/resolved, claim dependency changed, source authority/access changed.

A semantic diff result must retain links to both old and new evidence. LLM-based similarity can suggest a match but must not silently declare equivalence.

### Diff result categories

- `cosmetic`: content changed but normalized evidence/claims appear unchanged.
- `added`: new evidence/claim candidate.
- `modified`: same logical claim with changed object/qualifier/scope.
- `withdrawn`: prior evidence no longer exists or source is removed.
- `superseded`: new source/claim explicitly replaces an older one.
- `conflict_introduced`: a new candidate is inconsistent with an existing claim.
- `conflict_resolved`: evidence or scope now explains/removes a conflict.
- `authority_changed`: source trust or precedence metadata changed.
- `access_changed`: effective permission changed.
- `unknown`: no defensible mapping between old/new claim.

## 10. Impact graph

The platform may maintain relational dependency edges:

`SourceRevision → Evidence → Claim → RetrievalUnit → IndexArtifact → QueryCase → EvaluationRun → Release`

Edges must identify the derivation method and be removable/recomputable. Do not claim causal impact merely because two objects share a source. Impact analysis means “potentially affected,” not “proven answer regression.”

## 11. Acceptance tests

- Recompiling the same pinned input with deterministic mode yields identical normalized outputs and manifest, excluding explicitly nondeterministic metadata.
- Every claim links to at least one valid evidence reference or is rejected/quarantined.
- Source ranges resolve within the source revision.
- Changing a numerical value produces a claim diff with old and new supporting evidence.
- Removing a source produces a withdrawal/tombstone and impact report.
- Moving a paragraph without changing meaning is not automatically treated as a new truth.
- Incomplete extraction is surfaced and blocks strict release profiles when completeness is required.
