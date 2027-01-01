# 05 — Evidence Compiler Specification

## 1. Purpose

Turn document revisions into sections with source locations, and compare those sections between revisions. This is the MVP. Retrieval units and candidate claims are later additions. The compiler is not a truth engine.

## 2. Compiler pipeline

```mermaid
flowchart TD
    A[Pinned Source Revision] --> B[Format Detection]
    B --> C[Parsing / Extraction]
    C --> D[Canonical Text + Source Map]
    D --> E[Section / Structure Detection]
    E --> S[Section Alignment + Comparison]
    S --> J
    E -. later .-> F[Retrieval Unit Generation]
    E -. conditional .-> G[Claim Candidate Extraction]
    G --> H[Claim Normalization]
    H --> I[Evidence Linking + Confidence]
    F --> J[Compiler Manifest]
    I --> J
    J --> K[Validation / Completeness Report]
```

## 3. Input contract

The MVP pins the source revision, file hashes, and reader and alignment versions. The full request, as later features need it, pins:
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

MVP:
- Markdown;
- plain text;
- HTML.

After the MVP:
- PDF with text extraction and page locators;
- JSON and YAML structured records;
- CSV/TSV with row/column locators;
- Git repository documentation exports;
- source adapters importing PCARA exports.

Later:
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

## 7. Claim extraction modes (conditional)

Build this only if claims pass the decision test in `12-research-and-benchmark-plan.md`, section 7. Extraction and conflict detection are weaker on real text than on simple examples: a [published detector](https://arxiv.org/html/2611.41367) with 95.0% F1 on a sentence benchmark found 67.4% of real Wikipedia contradictions. Candidates therefore need review, and a missing conflict is never reported as “no conflict”.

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

## 9. Comparing two revisions

### Section alignment (MVP)

Alignment uses fixed rules and no model. A document with the same path and bytes in both versions is `unchanged` throughout. For the rest, apply the rules in this order, and record the rule that matched:

1. Same document, heading path and normalized text: `unchanged`.
2. Same normalized text elsewhere, with exactly one possible match on each side: `moved`.
3. Same document and heading path, different text: `edited`.
4. Remaining sections whose text similarity is above a fixed threshold, with one clear best match: `edited`, with the new heading or document recorded.
5. Several possible matches, or a score too close to the threshold: `unclear`.
6. Remaining old sections: `removed`. Remaining new sections: `added`.

Repeated headings and repeated text are common. If a rule gives more than one match, use `unclear` and never pick the first. The similarity measure, threshold and normalization are versioned, and are set on development data before held-out data is used.

Normalization may ignore line wrapping and repeated spaces. It may not ignore numbers, units, negation, letter case in identifiers, or code.

In `align-v1`, similarity is the share of words two sections have in common, counting repeats. The threshold is 0.60, and a score within 0.05 of it, or within 0.05 of another match, is `unclear`.

Each changed section shows the old and new text. Alignment says that text changed, not that its meaning did.

### Claim comparison (conditional)

If claims are built, they add `claim_added`, `claim_modified`, `claim_withdrawn`, `superseded`, `conflict_introduced`, `conflict_resolved` and `unknown` on top of section changes. Every result links to old and new evidence. A model can suggest a match but may not silently declare two claims equal.

## 10. Links that explain a finding

Keep links between:

- a changed section and the tests whose anchors point to it;
- a test and the text returned for it;
- returned text and the sections it came from.

These links explain findings and list uncovered changes. **They do not choose which tests to run**, for two reasons:

- Every test uses the index, so following links through the index selects every test.
- A new document has no link to any test yet, so leaving the index out would miss it.

A link means “potentially affected,” not “proven regression.”

## 11. Acceptance tests

MVP:
- Reading the same input twice gives the same sections and hashes.
- Source ranges resolve within the source revision.
- Moving a paragraph without changing it is reported as `moved`, not `edited`.
- Changing one number is reported as `edited`, with both values shown.
- Two identical sections that cannot be told apart are `unclear`.
- A new document is listed as `added` even though no test refers to it.
- Incomplete reading is reported and prevents a pass where the affected text is required.

If claims are built:
- Every claim links to valid evidence or is rejected.
- Removing a source withdraws its claims.
