# Changelog

## 0.2.0 — 2026-12-31

### Scope

- The first version is now one command that checks a document update against an existing RAG application. It needs no database, server or model.
- Claims and the retrieval optimizer are conditional on recorded decision tests (ADR-0007).
- One MVP definition replaces the two in 0.1.0. Phases and work packages are renumbered.
- The first real test data is public documentation history from the maintainer's own projects, then VersionQA.
- The project is licensed under Apache 2.0.

### Fixed

- Test labels use evidence anchors that are matched to every revision, not revision-bound evidence IDs (ADR-0008).
- Every test runs on both versions. Impact links explain findings and no longer select tests.
- MVP acceptance covers what retrieval returned, and no longer promises answer checks that nothing in the MVP could produce.
- Real revisions decide how well the product works. Synthetic changes never provide a catch rate.
- Section comparison is the base for finding changes, in place of extracted claims.
- Connecting an existing application moves from Phase 7 to the first version.

### Changed

- Release manifest, check result and release events are separate records. Superseded and rolled-back releases can be used again under stated rules.
- Claim review, lifecycle and conflict are separate properties.
- Permission filters run inside the search.
- PostgreSQL moves to Phase 3 (ADR-0005, still proposed). Its built-in ranking is no longer called BM25.
- Stored content is shared only within one project and retention policy, so erasure works.
- Gates have default numbers and minimum sample sizes.
- Model servers are reached through standard endpoints, and their current support is listed.

### Added

- `14-related-work.md`, ADR-0007, ADR-0008, and examples for a test case, target response and check result.

## 0.1.0 — 2026-12-31

- Initial planning and specification pack.
- Defined four owned engines: Knowledge Evolution, Adaptive Retrieval, Mutation & Evaluation, and Knowledge Release.
- Recorded repository overlap boundaries and initial integration plan.
- Added initial domain, architecture, product, security, roadmap, and backlog documents.
- Added illustrative example contracts; these are not yet frozen production schemas.
