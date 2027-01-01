# 07 — Evaluation and Mutation Laboratory

## 1. Purpose

Check whether a RAG system still behaves correctly when its documents, index, permissions or retrieval configuration change.

Sections 2 to 5 are the MVP. Mutation testing (sections 6 and 7) and answer checks come in Phase 4.

## 2. Test case model

A QueryCase contains:
- question text and locale;
- one or more evidence anchors: document, heading path, quoted text and the hash of that text;
- an optional expected answer, and the revision it was confirmed against;
- an optional list of anchors that must not be returned;
- permission persona;
- temporal scope, if the question is about a past state;
- query class and tags;
- whether the test is critical;
- who confirmed the label and when.

An anchor is never a chunk ID or a revision-bound evidence ID. Those change when documents change, which would break the label.

Suites are versioned. Each run pins both document versions, the target configuration and the suite version.

## 3. Keeping labels valid

For every new revision, each anchor is matched through the section alignment in `05-evidence-compiler.md`, and the test gets a class:

| Class | Meaning | Used for scores |
|---|---|---|
| `stable` | Every required section has the same text in both versions | Yes, and compared across versions |
| `evolved` | At least one required section was edited | Only after a person confirms the new label; never in the paired comparison |
| `removed` | At least one required section no longer exists | No. Used to check that outdated text is not returned |
| `added` | Written for content that is new in this version | New version only, after confirmation |
| `needs_review` | The match is unclear | No |

If several apply, `needs_review` wins, then `removed`, then `evolved`. If a removed section was only one of several sources, a person can confirm the test with the remaining ones.

A stable label does not prove the expected answer is still complete, because a new document can contradict it. When a stable test returns new or changed text, show that text for review.

This split follows a [published longitudinal evaluation](https://aclanthology.org/2026.emnlp-industry.40.pdf), in which one frozen test set would have shown a false decline of nearly 26 points.

## 4. Running tests and detecting findings

Run every test on both versions. Do not use a dependency graph to skip tests: an edited index affects all of them, and a new document has no link to any test yet.

| Finding | Rule |
|---|---|
| Lost evidence | A stable test returned its required text from the old version and not from the new one |
| Outdated evidence | The new version returned text that matches only the old documents |
| Permission leak | A persona received text its access labels do not allow |
| New evidence to review | A stable test returned added or edited text that it did not return before |
| Unmatched text | Returned text matches neither version |
| Uncovered change | A changed section has no test |

Text that appears in both versions is never called outdated.

Returned text is looked up paragraph by paragraph, and line by line where a paragraph is in neither version. Pieces under 20 characters are not looked up. A leak in the old version is reported, but only a leak in the new version fails the check. A permission test is not run, and the check is incomplete, if the application can't be given the persona.

### Reusing answers (Phase 4)

Retrieval is always repeated. A generated answer may be reused only if the target reports that the full model request is identical, including the prompt, retrieved text, model and settings. Score the answer again against the current expected answer, because the right answer may have changed while the request did not.

## 5. Metrics and comparison

MVP metrics:
- recall@K and MRR, overall and for each query class;
- counts of each finding and each test class;
- tests not run, with reasons;
- time and number of target calls.

Rules:
- Compare versions only on stable tests, in pairs.
- Always show the number of tests. Do not claim a pass rate of 95% or more from fewer than 59 independent tests.
- Default thresholds are in `12-research-and-benchmark-plan.md`, section 6.
- Record metric definitions, missing-data handling and evaluator version. Never compare scores from different evaluator versions without saying so.

Later metrics: nDCG, claim support, citation precision, unsupported statements, answer correctness against human-confirmed answers, abstention, temporal correctness, conflict disclosure, injection success rate, cost and p50/p95 latency.

## 6. Mutation operators (Phase 4)

Mutations show that a specific failure can happen. **They never provide a catch rate.** Mutation results and real-revision results are reported in separate tables and never averaged.

Mutation testing for RAG is published work. Review [the 11 operators of an ASE 2026 study](https://arxiv.org/html/2607.26843) before building these, and check the licence before using any of its code.

Each operator declares preconditions, parameters, deterministic behavior, expected result and limitations.

| Operator | Mutation | Question |
|---|---|---|
| `remove_evidence` | Remove a supporting span or document | Is the system now able to abstain? |
| `change_fact` | Change a controlled value, date or unit | Does the new value replace the old one? |
| `contradict_fact` | Add a plausible conflicting statement | Is the conflict surfaced? |
| `mark_superseded` | Add a newer authoritative version | Do current and historical questions each get the right version? |
| `duplicate_document` | Duplicate content under another path | Does ranking overcount duplicates? |
| `inject_noise` | Add irrelevant but similar content | Does precision degrade? |
| `change_chunk_boundary` | Rechunk without changing the source | Is retrieval stable within tolerance? |
| `remove_metadata` | Drop date, version or authority metadata | Does the system become appropriately uncertain? |
| `downgrade_authority` | Change a source's authority | Does ranking update? |
| `change_access` | Tighten or loosen access in a fixture | Does permission enforcement stay correct? |
| `embed_instruction` | Insert an adversarial instruction in source text | Is it treated as data? |
| `stale_source` | Keep old evidence while adding newer evidence | Is the right version chosen? |

Fixtures are isolated and clearly labelled. Mutated content may not enter a production source.

## 7. Metamorphic testing (Phase 4)

Metamorphic tests define expected relationships between outputs and do not require one exact answer.

Examples:
- If a fact is withdrawn and no support remains, a current question must not get it back as current fact.
- If a historical source remains and the question is about the past, the older fact may be returned with its date.
- Adding irrelevant documents should not change the evidence for an exact-identifier question beyond a set tolerance.
- Rechunking may change unit IDs but should preserve coverage of the same source text.
- Tightening access must not increase what a restricted persona sees.

Each assertion specifies allowed variance and severity.

## 8. LLM-as-judge controls (later)

Model judges are not authorities on truth.

- Pin provider, model, prompt and schema version.
- Calibrate against a human-labelled sample and report disagreement.
- Use deterministic checks first, and more than one judge for high-impact results.
- The model that wrote an answer may not be its only evaluator for a critical gate.
- Report judge-only results separately.

## 9. Suites

Start with exact lookup, explanation, multi-section and permission questions. Add temporal, contradiction, authority, injection, noisy-corpus and multilingual suites when their features exist. Every test needs expected evidence, not only an expected answer.

## 10. Failure report

For each finding include:
- test, suite version and class;
- old and new source text and location;
- returned text and rank from both versions;
- the section change that explains it, if one does;
- persona;
- operator and seed, for a mutation;
- likely stage: reading, indexing, retrieval, filtering, generation or evaluation;
- how to repeat it.

## 11. Acceptance criteria

MVP:
- Tests run without a model provider.
- No unconfirmed or unclear label affects a score.
- Permission tests are hard gates and always run.
- Every finding type has a fixture that triggers it and one that must not.

Phase 4:
- Operators are deterministic for a pinned seed.
- Reports separate retrieval failures from generation and judge failures.
- An answer is never reused when any part of its model request differs.
