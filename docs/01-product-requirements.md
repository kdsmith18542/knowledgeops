# 01 — Product Requirements Specification

## 1. Scope

This specification defines the externally observable behavior of the product. Detailed internal contracts are in the architecture and subsystem specifications.

There is one MVP: the **update check** in WF-01. Everything else is later work.

## 2. User workflows

### WF-01 — Check a document update (MVP)

1. Point the command at the old documents, the new documents and a test suite.
2. Choose a target: an existing RAG application for each version, or the built-in reference search.
3. Extract text and compare the two versions section by section.
4. Re-check every test label against the new version.
5. Run every test on both versions.
6. Report the findings, write a release record and return an exit code.

Acceptance:
- Unsupported or partly read files are reported, not silently dropped.
- Every test ends as stable, evolved, added, removed or `needs_review`.
- No test is scored against a label that has not been matched to the version being tested.
- Every finding shows the old and new source text and location.
- Required permission tests always run. If one could not run, the result is not a pass.
- The user's documents and live index are never changed.
- No model provider, database or GPU is required by the product itself.

### WF-02 — Maintain the test suite across revisions (MVP)

1. Open the list of tests marked evolved, removed or `needs_review`.
2. See the old label beside the proposed new one.
3. Confirm, correct or retire the test.
4. Save a new version of the suite.

Acceptance:
- A proposed label is never used for scoring until a person confirms it.
- The previous suite version is kept.

### WF-03 — Release and roll back (later)

1. Promote a checked candidate with an explicit approval.
2. Switch the active version.
3. Roll back to an earlier version if needed.

Acceptance:
- Promotion is an explicit event with an audit record.
- Rollback changes the active version and never edits an old release record.
- Failed or incomplete required checks block promotion regardless of the average score.

### WF-04 — Run mutation tests (later)

1. Select a document set, mutation operators and seeds.
2. Create isolated mutated copies.
3. Run the affected tests on the original and mutated copies.
4. Report failures and known limits.

Acceptance:
- Mutated content cannot be written into production sources or indexes.
- Every mutation is reproducible from operator version, seed and source revision.
- Mutation results are reported separately from real-revision results and never as a catch rate.

### WF-05 — Inspect claims (later, conditional)

1. Extract candidate claims with evidence spans.
2. Compare claims between revisions.
3. Let a reviewer validate, reject or amend a candidate.

Starts only if claims pass the decision test in `12-research-and-benchmark-plan.md`.

Acceptance:
- Candidate claims are never silently marked verified.
- Uncertain comparisons remain `unknown` or `needs_review`.

### WF-06 — Optimize retrieval policy (later, conditional)

1. Define eligible strategies and query classes.
2. Run offline experiments against a pinned benchmark.
3. Compare quality, latency and cost with the best fixed setup.
4. Promote a candidate only through release gates.

Acceptance:
- The baseline policy remains available.
- The optimizer cannot add an unapproved provider or data-egress route.
- Online exploration is disabled by default.

## 3. Functional requirements

Priority: `P0` is the MVP. `P1` is planned after the MVP. `P2` is conditional or later still. A P1 or P2 item is never required for the MVP.

### Sources

- `FR-SRC-001 P0`: Read two local folders as the old and new versions.
- `FR-SRC-002 P0`: Record an immutable revision for each, with content hashes.
- `FR-SRC-003 P0`: Report every file as read, partly read, skipped or failed, with a reason.
- `FR-SRC-004 P1`: Read versions from a Git repository by commit.
- `FR-SRC-005 P1`: Support tombstones and configurable retention/erasure.
- `FR-SRC-006 P2`: Add API, database, object-storage and SaaS connectors.

### Comparison

- `FR-CMP-001 P0`: Extract text from Markdown, plain text and HTML with source locations.
- `FR-CMP-002 P0`: Align sections between versions with a deterministic, versioned rule.
- `FR-CMP-003 P0`: Classify sections as unchanged, moved, edited, added, removed or unclear.
- `FR-CMP-004 P1`: Add PDF with page locations.
- `FR-CMP-005 P2`: Extract and compare claims, if the claim decision test passes.
- `FR-CMP-006 P2`: Represent valid time, authority, conflict and supersession for claims.

### Test suites and labels

- `FR-LBL-001 P0`: Import and export versioned test suites as JSONL.
- `FR-LBL-002 P0`: Store expected evidence as an anchor (document, heading path and quoted text), not as a revision-bound evidence ID.
- `FR-LBL-003 P0`: Match every anchor to each new revision and assign a change class.
- `FR-LBL-004 P0`: Send unclear matches to a person and keep them out of pass/fail scores.
- `FR-LBL-005 P0`: List changed sections that no test covers.

### Target applications

- `FR-TGT-001 P0`: Call an existing RAG application over HTTP or as a local command, through a documented adapter contract.
- `FR-TGT-002 P0`: Accept saved responses in place of a live application, for replay and for a past baseline.
- `FR-TGT-003 P0`: Provide a small built-in BM25 reference search for tests and demonstrations.
- `FR-TGT-004 P0`: Pass a test persona to the target so that permission tests can run.
- `FR-TGT-005 P1`: Add embedding and hybrid search to the reference retrieval.
- `FR-TGT-006 P2`: Add reranking, graph, multi-hop and full-reading strategies where a test supports them.
- `FR-TGT-007 P1`: Call a search tool on a Model Context Protocol (MCP) server.

### Evaluation

- `FR-EVL-001 P0`: Run every test's retrieval on both versions.
- `FR-EVL-002 P0`: Detect lost evidence, outdated evidence and permission leaks.
- `FR-EVL-003 P0`: Compare scores across versions only on stable tests, using paired comparisons.
- `FR-EVL-004 P0`: Report recall@K, MRR, counts and sample sizes for each query class.
- `FR-EVL-005 P1`: Check answers returned by the target application, with deterministic assertions first.
- `FR-EVL-006 P1`: Reuse an earlier answer only when the target reports an identical full model request.
- `FR-EVL-007 P1`: Add deterministic mutation operators and metamorphic expectations.
- `FR-EVL-008 P2`: Support calibrated model judges.

### Release records

- `FR-REL-001 P0`: Write an immutable release manifest and a separate check result.
- `FR-REL-002 P0`: Return pass, fail, incomplete or error as an exit code.
- `FR-REL-003 P0`: Write the report as Markdown and JSON.
- `FR-REL-004 P1`: Support approval, promotion, an active version and rollback.
- `FR-REL-005 P1`: Compare two releases.
- `FR-REL-006 P2`: Support shadow replay and staged/canary promotion.

### Adaptive retrieval

- `FR-ADP-001 P2`: Represent retrieval strategies as versioned policies.
- `FR-ADP-002 P2`: Search for better policies offline against pinned workloads.
- `FR-ADP-003 P2`: Classify queries and attribute validated feedback.
- `FR-ADP-004 P2`: Support online policy learning behind strict gates.

## 4. Non-functional requirements

- `NFR-001 Reliability`: A failed run can be repeated safely and never leaves a partial result that looks complete.
- `NFR-002 Reproducibility`: Every run records input hashes, software versions, configuration, seeds and nondeterministic dependencies.
- `NFR-003 Security`: Permission tests cover what the target returns, not only what it displays.
- `NFR-004 Privacy`: Raw source text, prompts, vectors and answers are not placed in telemetry by default. Reports contain source text and must be treated like the source.
- `NFR-005 Explainability`: Every finding has a machine-readable reason.
- `NFR-006 Portability`: The MVP runs on Linux, macOS and Windows as one command.
- `NFR-007 Extensibility`: Target, source, parser and evaluator integrations use versioned contracts.
- `NFR-008 Performance`: Initial targets must be measured on a documented corpus and hardware profile; no unsubstantiated latency promise.
- `NFR-009 Cost control`: Calls to a target application have configurable limits. Optional model use has explicit budgets and a local-only mode.
- `NFR-010 Compatibility`: Integrations must not force users to adopt the platform's internal storage.
- `NFR-011 Independence`: No feature requires the maintainer's other projects. Models are reached only through standard, documented endpoints.

## 5. Explicitly deferred requirements

- Multi-tenant hosted SaaS billing.
- Kubernetes-native distributed worker orchestration.
- Automatic online learning on production traffic.
- Full enterprise connector catalogue.
- Multimodal evidence compiler.
- Fine-tuning or model training.
- Visual workflow editor.

## 6. MVP exit criteria

The MVP is complete only when:

- a clean installation can run WF-01 and WF-02 against one existing application of the maintainer's and against the built-in search;
- a second application that the maintainer did not write has been connected through the same adapter contract;
- automated tests prove source immutability, location resolution, label matching, repeatable reports and blocked unsafe results;
- the check has been run on real document revisions, and its miss rate and sample size are published.
