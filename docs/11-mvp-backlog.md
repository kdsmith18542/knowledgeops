# 11 — MVP Backlog and Acceptance Plan

## 1. MVP definition

The MVP is the update check: one command that compares two versions of a document set, runs the same tests against both, and says whether the update is safe to release.

It checks what retrieval returned. It does not generate answers and does not claim that a final answer is right or wrong. A result such as “outdated evidence was returned” is in scope; “the answer is wrong” is not.

## 2. Epics and work packages

### EPIC-00 — Foundation and contracts

- `KOP-001`: Create solution, CI, coding standards, dependency policy and test projects.
- `KOP-002`: Define IDs, timestamps, canonical serialization and schema versioning.
- `KOP-003`: Implement file-based, content-addressed run storage.
- `KOP-004`: Define default gate thresholds and configuration.
- `KOP-005`: Add architecture tests that prevent forbidden project dependencies.

Acceptance: build and tests pass; no business logic references a provider SDK or another repository's internal packages.

### EPIC-01 — Read two versions

- `KOP-010`: Discover files with explicit include/exclude rules and size limits.
- `KOP-011`: Create an immutable revision manifest for each folder.
- `KOP-012`: Extract Markdown and plain text with source locations.
- `KOP-013`: Extract HTML text safely with source locations.
- `KOP-014`: Report read, partly read, skipped and failed files.

Acceptance: reading unchanged files twice gives the same manifest; paths stay inside the chosen folders; parser limits are visible.

### EPIC-02 — Compare sections

- `KOP-020`: Split documents into sections with heading paths.
- `KOP-021`: Align sections between versions with a deterministic rule.
- `KOP-022`: Classify unchanged, moved, edited, added, removed and unclear sections.
- `KOP-023`: Produce an old/new text comparison for each changed section.

Acceptance: a moved but unchanged paragraph is not reported as edited; a changed number is reported with old and new text; ambiguous matches are `unclear`.

### EPIC-03 — Keep test labels valid

- `KOP-030`: Define QueryCase and EvaluationSuite with evidence anchors.
- `KOP-031`: Import and export suites as JSONL.
- `KOP-032`: Match anchors to each revision and assign stable, evolved, added, removed or `needs_review`.
- `KOP-033`: Write a review file with the old label and proposed new label; import confirmed changes as a new suite version.
- `KOP-034`: List changed sections that no test covers.

Acceptance: no unconfirmed label affects a score; a test with several evidence anchors is stable only if all of them are unchanged.

### EPIC-04 — Connect a RAG application

- `KOP-040`: Define the target request/response contract.
- `KOP-041`: Implement the HTTP adapter.
- `KOP-042`: Implement the local-command adapter.
- `KOP-043`: Implement saved-response replay.
- `KOP-044`: Implement the built-in BM25 reference search.
- `KOP-045`: Add request limits, timeouts and an adapter conformance test.

Acceptance: the maintainer's own search application and one unrelated application are connected without changing either retriever; missing source information in a response is reported as a limitation, never invented.

### EPIC-05 — Evaluate both versions

- `KOP-050`: Run every test on both versions.
- `KOP-051`: Detect lost evidence and outdated evidence.
- `KOP-052`: Run persona-based permission tests.
- `KOP-053`: Calculate recall@K and MRR for each query class, with sample sizes.
- `KOP-054`: Compare stable tests in pairs, with bootstrap intervals.
- `KOP-055`: Explain each finding by linking the changed section, returned text and test.

Acceptance: a stable test that loses its evidence is reported as a regression; text that exists only in the old version is reported as outdated when the new version returns it; the links explain findings and are not used to skip tests.

### EPIC-06 — Decide and record

- `KOP-060`: Apply hard and quality gates.
- `KOP-061`: Return pass, fail, incomplete or error.
- `KOP-062`: Write Markdown and JSON reports.
- `KOP-063`: Write the immutable manifest and separate check result.
- `KOP-064`: Publish a CI example.

Acceptance: a skipped required check gives incomplete, never pass; an average score cannot override a hard gate.

### EPIC-07 — Prove it on real revisions

- `KOP-070`: Select real document revisions, starting with the maintainer's public projects, and record their licences and commits.
- `KOP-071`: Mark source evidence for a sample of questions, with a second check of unclear cases.
- `KOP-072`: Measure missed regressions and false alarms against a full human-checked comparison.
- `KOP-073`: Run the claim decision test.
- `KOP-074`: Publish the results, sample sizes and limits.

Acceptance: held-out revisions were not used for tuning; results are published whether they are good or bad.

## 3. Not MVP work

- Answer generation or automated answer grading.
- Claims, conflict detection and a knowledge graph.
- Live switching, promotion and rollback.
- Mutation operators.
- Embedding or hybrid search in the reference retrieval.
- Retrieval optimization or online learning.
- A server, database, dashboard or multi-tenant service.
- Git, SaaS, PDF and office-format connectors. Two Git commits can still be checked by exporting them to folders.
- An MCP target adapter.
- General agent memory.

## 4. Test fixtures

**Synthetic fixtures** check that the code behaves as specified. They contain:
- an unchanged, edited, moved, renamed, added and removed section;
- a changed number and a cosmetic edit;
- a new document that contradicts an older one;
- a deleted supporting document;
- documents with different access labels;
- an instruction embedded as quoted source text;
- a file that cannot be fully read.

**Real revisions** decide whether the product works. Fixtures in this repository come only from public sources. Tests on private documents stay on the owner's computer, and only results the owner approves are published. Start with the candidates in `12-research-and-benchmark-plan.md`, section 5.

Synthetic results must never be presented as the product's catch rate.

## 5. MVP demo script

1. Take two real commits of a public documentation set.
2. Index each version separately in an existing search application, or use its saved responses.
3. Run the check.
4. Show the changed sections and which tests are stable, evolved, added, removed or need review.
5. Show any lost or outdated evidence with the old and new text. If this real update has none, say so.
6. Repeat with a deliberately stale index, clearly labelled as a staged example, and show the check fail.
7. Confirm one evolved label and rerun.
8. Show the release record and the CI exit code.

## 6. Definition of done

A work package is done only when:
- code and contract tests pass;
- errors and limitations are documented;
- security/privacy impact is reviewed;
- no duplicate capability was introduced against `04-integration-and-reuse.md`;
- acceptance evidence is attached to the issue/PR or implementation log.
