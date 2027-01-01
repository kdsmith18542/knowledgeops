# Changelog

## [Unreleased]

### Added

- The project is licensed under Apache 2.0.
- `knowledgeops check` runs the same tests against both versions of an
  application, reports lost evidence, outdated evidence and permission leaks, and
  returns pass, fail or incomplete. It can ask a local command or an HTTP
  address, replay saved responses, or use a small built-in keyword search. See
  [Checking an update](docs/checking-an-update.md).
- The report lists answers whose quoted text changed before answers with edits
  elsewhere in the same section.
- `knowledgeops compare` shows which sections changed between two document
  folders, and `knowledgeops sections` lists the sections of one. Both can print
  JSON.
- `KnowledgeOps.Core` reads Markdown and text, aligns sections, and marks each
  test stable, evolved, added, removed or in need of review.
- CI builds and tests the code on Linux, macOS and Windows.
- Repository landing page, security policy, development guide, changelog,
  `.gitattributes`, `.gitignore`, Dependabot configuration and specification
  validation CI.

## [0.2.0] — 2026-12-31

- Specification pack 0.2.0: smaller first version, corrected test-label and
  test-selection design, related work, and default gate numbers. Full list in
  [docs/CHANGELOG.md](docs/CHANGELOG.md).
- `scripts/build-spec-pack.py` rebuilds the hash list and zip.
- The repository check also covers links in every specification file and refuses
  tracked files from the local-only notes folder.
- The 0.2.0 zip replaces the 0.1.0 zip. The 0.1.0 files remain in Git history at
  commit `a2e572f`.

## [0.1.0] — 2026-12-31

- Initial planning and specification pack.
- Defined four owned engines: Knowledge Evolution, Adaptive Retrieval,
  Mutation & Evaluation, and Knowledge Release.
- Recorded repository overlap boundaries and initial integration plan.
- Added initial domain, architecture, product, security, roadmap and backlog
  documents.
- Added illustrative example contracts; these are not yet frozen production
  schemas.
