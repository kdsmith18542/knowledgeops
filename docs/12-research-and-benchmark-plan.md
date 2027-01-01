# 12 — Research and Benchmark Plan

## 1. Research objective

Find out whether the update check catches real regressions after real document changes, how often it misses them, and whether claims or adaptive retrieval add anything over simpler methods.

Related work is in `14-related-work.md`.

## 2. Core research questions

### RQ-01 — Does the check work on real changes?

What share of real regressions does the update check miss, and how many false alarms does it raise?

### RQ-02 — Do claims add anything?

Can claim-level changes choose which tests need a fresh check better than “the retrieved text changed”?

Hypothesis: claims find at least as many real regressions with fewer checks. This decides whether Phase 5 happens.

### RQ-03 — Do mutations reveal failures real revisions miss?

Mutations are judged by the distinct failure modes they expose, not by a catch rate.

### RQ-04 — Can query-conditioned retrieval beat the best fixed setup?

Published evidence is mixed (see `14-related-work.md`), so the default assumption is that it does not.

### RQ-05 — Can verified feedback improve strategy selection safely?

Only relevant if RQ-04 succeeds.

## 3. Baselines

For choosing tests (RQ-02):
- check every test;
- tests linked to a changed file;
- tests whose retrieved text changed;
- tests picked by claim changes.

For retrieval (RQ-04):
- BM25 only;
- dense vector only;
- static hybrid fusion;
- static hybrid plus a strong reranker;
- simple deterministic query-type routing;
- adaptive strategy selection.

PostgreSQL's built-in `ts_rank` is not BM25 and must not be reported as a BM25 baseline. Do not compare only against an intentionally weak baseline.

## 4. Experimental design

- Pin corpus versions and test suites.
- Split development and held-out data by document family, so versions of one document do not appear in both.
- Use paired comparisons on stable tests.
- Treat questions from the same section as related, and resample by section or document when calculating intervals.
- Report aggregate and per-class results.
- Keep model/provider, index, chunker, reranker and evaluator versions fixed within a comparison.
- Repeat stochastic runs where variance matters.
- Record cost and latency as well as quality.
- Fix thresholds and pass marks before looking at held-out results.

## 5. Data

### Real revisions (used for decisions)

| Candidate | Contents | Note |
|---|---|---|
| [QuiltMesh documentation](https://github.com/kdsmith18542/quiltmesh) (first) | The maintainer's public project. On 31 December 2026 its main branch had 408 commits that changed Markdown files | Real edits, with Git history. No questions or marked evidence yet. AGPL-3.0 repository |
| [VersionQA-Software](https://huggingface.co/datasets/VersionRAG/VersionQA-Software) | 869 questions over 882 document versions | Several source licences; recorded per file |
| [VersionQA-Legal](https://huggingface.co/datasets/VersionRAG/VersionQA-Legal) | 547 questions over 355 versions of UK legislation | Open Government Licence v3.0; questions CC BY 4.0 |

For QuiltMesh, write the questions from the old version before looking at the changes, or they will favour the tool. Have unclear labels checked a second time. Record the commits used.

The VersionQA cards describe question–answer pairs with a category, and do not describe marked evidence passages. Confirm this, and expect to mark the evidence for a sample before use (`KOP-071`). The maintainer's own documents have one author and one style, so results on them alone do not support a general claim. Use at least two kinds of document from different owners first.

Tests on private documents stay on their owner's computer. This repository holds only public documents, questions and results.

### Synthetic changes (used for specific failures)

Synthetic tests can look better than reality. In a [university case study](https://arxiv.org/html/2609.14579), 0.82–0.90 of synthetic questions had the right source in the top five, against 0.53–0.55 of real ones. Report synthetic and real results in separate tables and never average them.

## 6. Default thresholds

These are starting values, to be confirmed in Phase 0 and then fixed for a run.

| Gate | Default |
|---|---|
| Permission leaks | 0 allowed |
| Required tests not run | 0 allowed; otherwise incomplete |
| Critical stable test loses its evidence | 0 allowed |
| Outdated evidence on a critical test | 0 allowed |
| Drop in recall@K on stable tests | Fail if more than 2 percentage points and the 95% paired interval excludes zero |
| Tests waiting for label review | Incomplete if any is critical, or if more than 10% of the suite |

Small samples say little. Five passes out of five only supports a true pass rate above about 55% at 95% confidence; 59 passes out of 59 supports 95%. For a class with fewer than 59 independent tests, report the counts and do not claim a rate of 95% or more.

## 7. Claim decision test

1. Use held-out real revisions with human-checked regressions.
2. Find all regressions by checking every test.
3. Run each of the three selection methods in section 3.
4. Count regressions found and tests checked.

**Pass mark:** claims find at least as many real regressions as “the retrieved text changed”, with at least 20% fewer checks.

**Inconclusive:** fewer than 30 real regressions in the held-out set. Collect more data; do not count this as a pass.

If claims do not pass, they stay out of the product's core. They may still be offered to explain a finding.

The 20% figure is a product judgement about what would justify the extra complexity, not a published standard.

## 8. Metrics and statistical reporting

Report:
- absolute values and change from baseline;
- confidence intervals where sample size supports them;
- per-query-class results and worst-case regressions;
- missed regressions, false alarms and tests not run;
- number of stable, evolved, added, removed and unreviewed tests;
- latency and cost distribution;
- judge/human disagreement, if a judge is used.

A small benchmark with no uncertainty estimate must not be described as conclusive evidence.

## 9. Research sequence

1. Validate section alignment and label matching.
2. Measure the update check on real revisions.
3. Run the claim decision test.
4. Build the mutation suite.
5. Measure the best fixed retrieval setup.
6. Only then test adaptive selection, starting with simple search methods.
7. Run shadow evaluation before any canary deployment.

The MVP runs no models. Keyword search and comparison run on an ordinary processor. Later model runs use a standard endpoint on a machine chosen for the work, and record the server, model revision and hardware.

## 10. Kill or pivot criteria

Reconsider the update check if:
- a full check of every test is already fast and cheap enough, and label maintenance adds nothing;
- label matching leaves so many tests for review that the suite is not maintained;
- the check misses real regressions more often than a plain before/after comparison of retrieved text.

Drop claims if they fail section 7.

Drop the adaptive optimizer if:
- it cannot beat the best fixed setup and simple routing on held-out workloads;
- improvements vanish under repeated runs or human review;
- its operating cost exceeds its value.

Without claims and the optimizer, the update check, label maintenance and release records remain a complete product.

## 11. Research honesty

Repeat the literature review before publication. Benchmarks must publish corpus provenance, licences, prompts, model versions and evaluation limitations. Negative results are published too.
