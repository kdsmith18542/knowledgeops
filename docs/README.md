# KnowledgeOps Specification Pack

**Specification pack:** 0.2.0  
**Date:** 2026-12-31  
**Status:** Phase 1 in progress; see the repository README for what works  
**Product name:** Not selected (“KnowledgeOps” is a working name)

## What this project is

A release check for the documents behind a RAG system. It compares two versions of a document set, runs the same tests against both versions of an application you already run, and reports which answers the change put at risk.

The first version is one command. It:

1. compares the old and new documents section by section;
2. re-checks every test label, so a changed document is not mistaken for a worse system;
3. runs every test on both versions;
4. reports lost evidence, outdated evidence and permission leaks with the old and new text;
5. writes a release record and returns pass, fail or incomplete for CI.

It needs no server, database, GPU or model provider. It is not a chatbot builder, agent framework, vector database, model server or observability dashboard.

## How it differs from other tools

Each part already exists in some other tool. The closest match found is [OpenKnowledge](https://github.com/openknowledge-sh/openknowledge), which replays claims across Git versions, lists affected questions and gates regressions. KnowledgeOps is meant to work with the RAG application you already have, keep test labels valid as documents change, and publish how often it misses a regression. None of that is proven yet. See [14-related-work.md](14-related-work.md).

## What comes later

| Phase | Adds | Condition |
|---|---|---|
| 1–2 | The update check, tested on real document revisions | First version |
| 3 | Switching the live version and rolling back | |
| 4 | Mutation tests and answer checks | |
| 5 | Claims, conflicts and supersession | Only if they beat a simpler method |
| 6 | Retrieval optimizer | Only if it beats the best fixed setup |
| 7–8 | Shadow/canary, more adapters, hardening | |

## Documents

| File | Purpose |
|---|---|
| [00-project-charter.md](00-project-charter.md) | Vision, users, goals, non-goals, success measures |
| [01-product-requirements.md](01-product-requirements.md) | Workflows, requirements, MVP exit criteria |
| [02-system-architecture.md](02-system-architecture.md) | Components, target adapters, technology choices, flows |
| [03-domain-model.md](03-domain-model.md) | Entities, evidence anchors, identity, time, deletion |
| [04-integration-and-reuse.md](04-integration-and-reuse.md) | Boundaries with related projects, model servers, licences |
| [05-evidence-compiler.md](05-evidence-compiler.md) | Text extraction, section alignment, conditional claims |
| [06-adaptive-retrieval.md](06-adaptive-retrieval.md) | Conditional retrieval optimizer |
| [07-mutation-and-evaluation.md](07-mutation-and-evaluation.md) | Test labels, findings, metrics, later mutation tests |
| [08-knowledge-release.md](08-knowledge-release.md) | Release manifest, check result, gates, later promotion and rollback |
| [09-security-and-privacy.md](09-security-and-privacy.md) | Threat model, permissions, retention |
| [10-implementation-roadmap.md](10-implementation-roadmap.md) | Phases and exit gates |
| [11-mvp-backlog.md](11-mvp-backlog.md) | MVP work packages and acceptance |
| [12-research-and-benchmark-plan.md](12-research-and-benchmark-plan.md) | Data, thresholds, decision tests, stop criteria |
| [13-agent-implementation-rules.md](13-agent-implementation-rules.md) | Rules for coding agents |
| [14-related-work.md](14-related-work.md) | Closest tools and papers |
| `docs/adr/` | Architecture decision records |
| `schemas/` | Illustrative JSON examples; not frozen |

Start with 00, 11 and 07 to understand the first version.

## Review basis

Statements about related repositories come from reading public code and documentation, not from a full audit. Recheck the current branch, licence and behavior before reusing or depending on any of them.

## Status words

- **Specified:** a proposed requirement is documented.
- **Implemented:** code exists and has passed its stated tests.
- **Verified:** an acceptance test or experiment has been run and recorded.
- **Conditional:** built only if its decision test passes.
- **Deferred:** outside the current milestone.
- **Open:** requires a decision before implementation.
