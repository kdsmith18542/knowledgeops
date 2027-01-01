# 12 — Research and Benchmark Plan

## 1. Research objective

Establish whether adaptive retrieval and claim-level knowledge evolution provide measurable benefits over conventional fixed RAG configurations, especially under changing corpora.

The goal is evidence-based differentiation, not a claim that every individual technique is novel.

## 2. Core research questions

### RQ-01 — Knowledge change impact

Can claim/evidence-level diffs identify affected queries more precisely than file-level change triggers?

Hypothesis: dependency-aware affected test selection reduces unnecessary evaluation work while retaining high regression detection recall.

### RQ-02 — Mutation-based robustness

Do controlled corpus mutations reveal failure modes missed by static benchmark evaluation?

Hypothesis: mutation suites detect stale-answer, contradiction, missing-evidence, metadata-loss, and permission regressions that ordinary answer benchmarks do not cover.

### RQ-03 — Query-conditioned retrieval

Can a bounded retrieval policy portfolio outperform a fixed hybrid baseline across heterogeneous query classes?

Hypothesis: query-conditioned strategy selection improves at least some classes without unacceptable regressions elsewhere.

### RQ-04 — Safe feedback learning

Can verified feedback improve retrieval strategy selection without training on noisy or self-confirming labels?

Hypothesis: separating verified, weak, and unverified feedback reduces harmful policy updates.

### RQ-05 — Release quality

Does combining evidence changes, mutation tests, benchmark replay, and release gates improve reproducibility and defect discovery compared with manually rebuilding indexes?

## 3. Baselines

Always compare adaptive candidates against:
- BM25/lexical only;
- dense vector only;
- static hybrid fusion;
- static hybrid + reranker if available;
- simple deterministic query-type routing;
- adaptive strategy selection.

Do not compare only against an intentionally weak baseline.

## 4. Experimental design

- Pin corpus snapshots and benchmark query versions.
- Split development and held-out query sets.
- Include domains with exact identifiers, prose, temporal facts, contradictory sources, and multi-hop questions.
- Use paired query comparisons whenever possible.
- Report aggregate and per-class metrics.
- Keep model/provider, index, chunker, reranker, and evaluator versions fixed within a comparison.
- Repeat stochastic generation/evaluation runs where variance matters.
- Record cost and latency as well as quality.
- Blind human evaluators to candidate identity where practical.

## 5. Metrics and statistical reporting

Report:
- absolute values and delta from baseline;
- confidence intervals or bootstrap intervals where sample size supports them;
- per-query-class results;
- worst-case regressions;
- failure counts and missing evaluations;
- latency and cost distribution;
- judge/human disagreement;
- corpus/mutation coverage.

A small benchmark with no uncertainty estimate must not be described as conclusive evidence.

## 6. Research implementation sequence

1. Validate deterministic corpus revision and evidence diff.
2. Establish baseline retrieval behavior.
3. Build metamorphic mutation suite.
4. Measure affected-query selection precision/recall.
5. Compare policy search algorithms: grid/random search, evolutionary search, Bayesian optimization, contextual bandit in offline simulation.
6. Evaluate feedback source quality and reward attribution.
7. Run shadow evaluation before any canary deployment.

## 7. Kill or pivot criteria

Reconsider the adaptive optimizer if:
- it cannot reliably outperform simple query-type routing on held-out workloads;
- apparent improvements vanish under repeated runs or human review;
- its operational cost exceeds the value of the quality improvement;
- mutation testing creates high false-positive burden without detecting meaningful regressions;
- claim extraction creates more ambiguity than it resolves in target domains.

If adaptive policy learning does not validate, retain the platform as evidence release engineering with configurable, non-learning retrieval policies. That remains a useful product.

## 8. Research honesty

Research novelty requires a separate literature and market review immediately before public claims or publication. The platform may combine existing methods in a useful engineering workflow without claiming a new retrieval algorithm. Benchmarks must publish corpus provenance, licenses, prompts, model versions, and evaluation limitations.
