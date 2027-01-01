# 14 — Related Work and How This Differs

Checked on 31 December 2026 from public pages and papers. The tools were not installed or tested.

## 1. How KnowledgeOps differs

Each part of KnowledgeOps already exists in some other tool. The review found no single tool that joins all of them, which is a search result and not proof.

KnowledgeOps is meant to:

1. **Check the RAG application you already have.** Nothing needs to be rebuilt on a new platform.
2. **Keep test labels valid as documents change.** Scores are compared only where the comparison is fair.
3. **Report how often it misses a regression,** measured on real document revisions.

None of these is proven yet. Point 3 depends on the results of Phase 2.

## 2. Closest tools

| Tool | What it does | How KnowledgeOps is meant to differ |
|---|---|---|
| [OpenKnowledge](https://github.com/openknowledge-sh/openknowledge) | The closest match. Manages Markdown knowledge in Git, with typed claims, [claim replay, affected questions, a regression gate](https://openknowledge.sh/wiki/features/commands/eval.html) and rollback | Connect to an existing RAG application and its own retrieval; re-check labels at each revision; publish a miss rate |
| [Knowledge Reliability CI](https://github.com/virinchisai/knowledge-reliability-ci) | Checks claims for source changes, dates, contradictions and access before they reach a RAG system | Test what the RAG application actually returns |
| [kb-rag](https://github.com/liulangjietou/kb-rag) | A complete RAG system with an evaluation gate, frozen snapshots, release and rollback | Work beside a system the team already runs |
| [LambdaDB versioning](https://lambdadb.ai/blog/introducing-data-versioning) | Branches, fixed tags and an alias for switching or rolling back data | Supply the evaluation that decides whether to switch; work with other databases |
| [AI Change Impact](https://pypi.org/project/ai-change-impact-prototype) (alpha) | Finds recorded questions that retrieved a changed passage | Also cover newly relevant documents and retrieval changes, which its page lists as limits |
| [RAG Regression Gate](https://github.com/MatthewPaver/rag-retrieval-gate), [Memora Checks](https://github.com/danielfullsite/memora-checks) | Compare retrieval before and after a change, and fail CI on a regression | Handle the case where the documents and therefore the labels changed |
| [RAGFailBench](https://github.com/taixingbi/RAGFailBench) | Generates labelled failure cases with a regression gate per failure type | Use real revisions to decide, with generated failures as a supplement |
| [AutoRAG](https://github.com/Marker-Inc-Korea/AutoRAG) | Searches for the best RAG configuration for a dataset | A different job. Retrieval tuning here is a late, conditional feature |

If you keep knowledge as Markdown in Git and can adopt its format, OpenKnowledge may already cover your needs.

## 3. Papers that shaped the design

| Paper | Finding used here | Where |
|---|---|---|
| [Longitudinal-aware Evaluation of RAG](https://aclanthology.org/2026.emnlp-industry.40.pdf) | Labels tests stable, evolved, added or removed. A frozen test set would have shown nearly 26 points of false decline over two versions | `03`, `07` |
| [Exact Request Reuse](https://arxiv.org/html/2612.14597v1) | Rebuilding every request and reusing answers only on an exact match skipped 81 of 172 generations and kept all 11 regressions on software docs; it skipped 9.4% on Wikipedia questions | `07` |
| [When Knowledge Changes](https://arxiv.org/html/2607.26843) (ASE 2026) | 11 mutation operators and expected-behaviour rules for RAG, with [public code](https://github.com/dbr7/RAG-metamorphic-mutation) | `07` |
| [Synthetic and Authentic Query Distributions](https://arxiv.org/html/2609.14579) | Synthetic questions overstated retrieval quality and picked a different best setup | `12` |
| [Conflict-Aware RAG](https://arxiv.org/html/2611.41367) | A conflict detector with 95.0% F1 on simple sentence pairs found 67.4% of real Wikipedia contradictions | `05` |
| [Beyond the Reranker](https://arxiv.org/html/2606.28367) | No usable per-query router beat the best fixed setup on three benchmarks with a strong reranker | `06` |
| [RCT-MARS](https://link.springer.com/article/10.1007/s10844-026-01080-5) | No router that picks one method beat the strongest fixed method; weighted combinations did better | `06` |
| [RAGRouter-Bench](https://arxiv.org/html/2602.00296) | Points the other way: the best router reached 43.7% correct against 39.3% for the best fixed method | `06` |

The mutation paper's repository showed no licence when checked. Do not copy its code without permission.
