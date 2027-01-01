# 00 — Project Charter

## 1. Working title

**Evidence-Driven KnowledgeOps Platform**. “KnowledgeOps” describes the category, not a final brand or repository name.

## 2. Vision

Let a team change the documents behind a RAG system as safely as it changes code: see what changed, see which answers that change put at risk, and decide whether the update goes live.

## 3. Problem statement

Most RAG workflows focus on ingesting data, generating embeddings, retrieving context and producing answers. Once a system is in use, the documents keep changing, and that raises problems those workflows do not cover:

- A changed document can silently alter or invalidate answers that used to be right.
- Test labels stop matching when documents change, so a falling score may mean the documents moved on and not that the system got worse.
- A new document can contradict an old one that existing tests already rely on.
- An index can keep serving text that no longer exists in the current documents.
- A retriever may regress for one kind of question even when the average improves.
- Knowledge has versions, authority, time validity, permissions and provenance.
- Teams need to approve, switch and roll back document updates.

The product addresses this lifecycle and does not compete on document chat.

## 4. Product principles

1. **Work with the RAG system a team already runs.** Adopting the product must not require replacing a retriever, database or framework.
2. **Evidence before generated certainty.** Model-generated claims are hypotheses until supported by source evidence or explicit validation.
3. **Knowledge is versioned.** Sources, test suites, retrieval configurations and releases have explicit identities.
4. **Test labels are versioned too.** Every label is re-checked against each new revision before it is used for a score.
5. **Time is part of meaning.** Current truth and historical truth must not be collapsed.
6. **Real changes decide, synthetic changes illustrate.** Synthetic mutations show that a failure can happen. Only real revisions are used to estimate how often failures are caught.
7. **Every result has provenance.** Findings, scores and releases can be traced to their inputs and versions.
8. **Reversible by default.** Candidate changes are isolated; releases can be rejected or rolled back.
9. **Honest uncertainty.** Missing evidence, incomplete parsing, unclear labels and unchecked tests are reported, never counted as passes.
10. **Local-first.** The first version runs as one command, without a server, database, GPU or hosted service.
11. **No duplicated portfolio infrastructure.** Reuse or integrate existing ecosystem capabilities where a stable contract exists.
12. **Optional parts must earn their place.** Claims and adaptive retrieval are built only after they beat a simpler method in a recorded test.

## 5. Target users

### First user: the maintainer

The maintainer runs their own inference servers, search tools and projects whose documentation changes often. The product is tried there first, on real document history.

It must not turn into a private tool. Anything specific to one setup sits behind a documented adapter or a standard endpoint, and the product works without any of the maintainer's other projects.

### Public users

- Developers and small engineering teams operating production RAG applications.
- Platform/ML engineers responsible for knowledge ingestion, retrieval quality and releases.
- Teams with frequently changing technical documentation, product catalogs, policies, support material or operational knowledge.

The first version serves these users directly by connecting to the application they already run.

### Secondary

- Researchers studying retrieval under changing documents.
- Teams integrating code repositories or structured technical assets as knowledge sources.

### Not initially targeted

- Non-technical consumers looking for a chatbot builder.
- Enterprises requiring a complete managed cloud SaaS on day one.
- Teams without a RAG application who want a complete one.

## 6. Product goals

First version:

- Compare two versions of a document set, section by section.
- Keep test labels valid across revisions, and say which tests are still comparable.
- Run the same tests against the old and new versions of an existing RAG application.
- Report lost evidence, outdated evidence and permission leaks with the old and new text side by side.
- Return pass, fail or incomplete for CI, and save a fixed release record.

Later, in this order:

- Switch the live version and roll it back.
- Generate controlled mutations to show specific failure modes.
- Represent claims with provenance, temporal validity, authority and conflict, if the claim decision test passes.
- Optimize retrieval policies, if the optimizer passes its kill criteria.

## 7. Non-goals

The platform will not initially:

- Train or fine-tune foundation or embedding models.
- Operate a proprietary inference server or model catalogue.
- Become a vector database or graph database product.
- Provide a general agent framework, agent memory manager or multi-agent orchestration suite.
- Replace LangChain, LlamaIndex, Haystack, RAGFlow or an existing application runtime. The built-in retrieval exists for tests and demonstrations.
- Replace PCARA's code analysis or PolyForge's build/task orchestration.
- Replace rnd's scholarly search and literature-management workflows.
- Replace Agent Egress Guard's process-level network and credential enforcement.
- Promise that an LLM judge can establish factual truth.
- Automatically delete historical knowledge merely because it is old.

## 8. Product success measures

Targets are hypotheses to validate, not guaranteed performance claims. Numeric thresholds are in `12-research-and-benchmark-plan.md` and are fixed before a run.

| Dimension | Success criterion |
|---|---|
| Label validity | After each revision, every test is marked stable, evolved, removed or needs review; none is scored against a label that no longer matches its source |
| Missed regressions | The miss rate is measured on real document revisions and published with the sample size |
| Attribution | Scores are compared across releases only on stable tests, so document changes and system changes are not confused |
| Adoption | An existing RAG application can be connected without changing its retriever, index or framework |
| Independence | The same build works with an application and model server that the maintainer did not write |
| Reproducibility | The same inputs and recorded application responses produce the same report |
| Provenance | Every finding shows its source version and location, or an explicit limitation |
| Safety | No release passes when a required permission test fails or was not run |
| Operational usability | The first version runs as one command on an ordinary computer |

## 9. Positioning

**A release check for the documents behind a RAG system: it shows which answers a document change put at risk, and how often that list misses something.**

The individual techniques exist in other tools, which `14-related-work.md` names and compares. The intended difference is:

1. it works on a RAG application the team already runs;
2. it keeps test labels valid as documents change;
3. it publishes a miss rate measured on real revisions.

## 10. Initial product language

Prefer:
- document update
- update check
- stable, evolved, added and removed tests
- lost evidence
- outdated evidence
- miss rate
- candidate release
- provenance

Avoid vague product claims such as “self-healing RAG,” “fully autonomous truth,” or “hallucination-free.”
