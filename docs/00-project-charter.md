# 00 — Project Charter

## 1. Working title

**Evidence-Driven KnowledgeOps Platform**. “KnowledgeOps” describes the category, not a final brand or repository name.

## 2. Vision

Provide the engineering infrastructure required to evolve knowledge-dependent AI systems safely. The platform should make knowledge changes, retrieval decisions, evaluation results, and production releases observable, reproducible, explainable, and reversible.

## 3. Problem statement

Most RAG development workflows focus on ingesting data, generating embeddings, retrieving context, and producing answers. Production reliability requires additional capabilities:

- Knowledge has versions, authority, time validity, permissions, and provenance.
- A changed document may alter or invalidate multiple claims and downstream answers.
- A retrieval configuration that works for one query class may fail for another.
- Evaluation datasets become stale when the corpus changes.
- A retriever may regress even when an average score improves.
- Feedback is noisy and should not silently rewrite facts or retrieval behavior.
- Teams need to reproduce, approve, promote, and roll back knowledge and retrieval changes.

The product addresses this lifecycle rather than competing on generic document chat.

## 4. Product principles

1. **Evidence before generated certainty.** Model-generated claims are hypotheses until supported by source evidence or explicit validation.
2. **Knowledge is versioned.** Sources, extracted evidence, indexes, test suites, retrieval policies, and releases have explicit identities.
3. **Time is part of meaning.** Current truth and historical truth must not be collapsed.
4. **Learning is controlled.** Unverified feedback cannot directly change authoritative knowledge or silently promote production policies.
5. **Every result has provenance.** Queries, evidence selections, scores, tests, and releases can be traced to their inputs and versions.
6. **Reversible by default.** Candidate changes are isolated; releases can be rejected or rolled back.
7. **Provider and framework independence.** Integrations are adapters; the core domain does not import a specific RAG framework or model SDK.
8. **Honest uncertainty.** Missing evidence, incomplete parsing, ambiguous conflicts, and unsupported formats are represented explicitly.
9. **Local-first deployment.** A useful single-node deployment must not require Kubernetes, Kafka, or a hosted control plane.
10. **No duplicated portfolio infrastructure.** Reuse or integrate existing ecosystem capabilities where a stable contract exists.

## 5. Target users

### Primary

- Developers and small engineering teams operating production RAG applications.
- Platform/ML engineers responsible for knowledge ingestion, retrieval quality, and releases.
- Teams with frequently changing technical documentation, product catalogs, policies, support material, or operational knowledge.

### Secondary

- Researchers experimenting with retrieval strategies and knowledge evolution.
- Teams integrating code repositories or structured technical assets as knowledge sources.

### Not initially targeted

- Non-technical consumers looking for a chatbot builder.
- Enterprises requiring a complete managed cloud SaaS on day one.
- Foundation-model training teams seeking a full training orchestration platform.

## 6. Product goals

- Maintain immutable source revisions and traceable evidence.
- Detect and explain material knowledge changes.
- Represent claims with provenance, temporal validity, authority, confidence, and conflict state.
- Execute multiple retrieval strategies through a common runtime.
- Optimize retrieval policies against reproducible workload benchmarks.
- Generate and run mutation-based tests against knowledge corpora.
- Make candidate knowledge releases and retrieval policies independently testable.
- Support controlled promotion, canary evaluation, and rollback.
- Interoperate with existing model, embedding, code-analysis, and security tools.

## 7. Non-goals

The platform will not initially:

- Train or fine-tune foundation or embedding models.
- Operate a proprietary inference server or model catalogue.
- Become a vector database or graph database product.
- Provide a general agent framework, agent memory manager, or multi-agent orchestration suite.
- Replace LangChain, LlamaIndex, Haystack, RAGFlow, or an existing application runtime.
- Replace PCARA's code analysis or PolyForge's build/task orchestration.
- Replace rnd's scholarly search and literature-management workflows.
- Replace Agent Egress Guard's process-level network and credential enforcement.
- Promise that an LLM judge can establish factual truth.
- Automatically delete historical knowledge merely because it is old.

## 8. Product success measures

Initial targets are hypotheses to validate, not guaranteed performance claims.

| Dimension | Initial success criterion |
|---|---|
| Reproducibility | Same pinned inputs and versions produce the same release manifest and deterministic artifacts where deterministic generation is technically feasible |
| Provenance | Every returned evidence item has a source revision and resolvable source location or an explicit limitation |
| Change detection | Synthetic and curated material changes are classified with measurable precision/recall; uncertain cases remain uncertain |
| Regression | A changed source triggers tests for affected claims and queries without requiring a full manually authored suite |
| Retrieval quality | Adaptive policy candidates are compared against a fixed baseline across multiple query classes, not only aggregate averages |
| Safety | No release can pass when required permission tests fail or critical evidence-integrity invariants fail |
| Operational usability | A single-node installation can ingest, evaluate, build, promote, inspect, and roll back without external orchestration infrastructure |
| Integration | At least one external embedding/inference adapter and one external knowledge-source adapter work without importing their implementation into the domain core |

## 9. Positioning

**A release engineering and experimental optimization platform for knowledge-dependent AI systems.**

It is differentiated by the combination of claim-level knowledge evolution, controlled mutation testing, adaptive retrieval policy optimization, and reproducible knowledge releases—not by owning embeddings or adding another chat interface.

## 10. Initial product language

Prefer:
- knowledge revision
- evidence record
- claim
- temporal validity
- retrieval policy
- mutation experiment
- candidate release
- evidence coverage
- provenance

Avoid vague product claims such as “self-healing RAG,” “fully autonomous truth,” or “hallucination-free.”
