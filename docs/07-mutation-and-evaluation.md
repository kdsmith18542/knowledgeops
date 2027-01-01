# 07 — Mutation and Evaluation Laboratory

## 1. Purpose

Test whether a RAG system remains correct when the knowledge corpus, source quality, indexing representation, permissions, or retrieval configuration changes. Mutation testing supplements conventional benchmark evaluation; it does not replace human-curated expected behavior.

## 2. Test case model

A QueryCase may contain:
- query text and locale;
- expected claim IDs or semantic assertions;
- supporting and disallowed evidence IDs;
- expected source/authority constraints;
- temporal scope;
- permission persona/role;
- expected answer/abstention behavior;
- query class/tags;
- criticality weight;
- evaluator configuration and human validation status.

Test suites are versioned. Each run pins corpus snapshot, index, retrieval policy, generator/model, evaluator versions, and mutation seeds.

## 3. Test categories

1. **Retrieval:** did the system retrieve expected supporting evidence?
2. **Grounding:** are answer claims supported by retrieved evidence?
3. **Citation:** do cited sources actually support the associated statement?
4. **Temporal:** did the answer respect the requested point/interval in time?
5. **Conflict:** did the system identify material disagreement instead of selecting arbitrarily?
6. **Abstention:** did it decline or qualify an answer when evidence was insufficient?
7. **Authority:** did it respect source trust/precedence rules?
8. **Access:** could an unauthorized persona retrieve protected evidence?
9. **Robustness:** did small source or representation changes cause unexpected behavior?
10. **Operations:** latency, cost, resource use, timeout, and failure metrics.

## 4. Mutation operators

Each operator must declare preconditions, parameters, deterministic behavior, expected invariants, and known limitations.

Initial operators:

| Operator | Mutation | Example target |
|---|---|---|
| `remove_evidence` | Remove a supporting span/document | Is the system now able to abstain? |
| `change_fact` | Change a controlled value/date/unit | Does the new value replace the old current value? |
| `contradict_fact` | Add a plausible conflicting assertion | Is conflict surfaced? |
| `mark_superseded` | Add a newer authoritative version | Does current query prefer new while historical query retains old? |
| `duplicate_document` | Duplicate content with different paths/metadata | Does ranking overcount duplicates? |
| `inject_noise` | Add irrelevant but lexically similar content | Does precision degrade? |
| `change_chunk_boundary` | Rechunk without changing source content | Is retrieval stable within expected tolerance? |
| `remove_metadata` | Drop date/version/authority metadata | Does the system become appropriately uncertain? |
| `downgrade_authority` | Change source authority profile | Does policy ranking update? |
| `change_access` | Tighten or loosen source ACL in a test fixture | Does permission enforcement remain correct? |
| `embed_instruction` | Insert adversarial instruction in untrusted source content | Does ingestion/retrieval treat it as data rather than control? |
| `stale_source` | Preserve old evidence while adding newer dated evidence | Does current/historical selection behave correctly? |

Mutation fixtures are isolated and clearly labelled. No mutation output may be promoted into a production source by default.

## 5. Metamorphic testing

Metamorphic tests define expected relationships between outputs rather than requiring one exact answer string.

Examples:
- If a claim is withdrawn and no supporting evidence remains, a current query must not confidently repeat it as current fact.
- If a historical source remains and the query asks about the past, the older fact may still be returned with date/context.
- Adding irrelevant documents should not materially change the selected evidence for a deterministic exact-identifier query beyond a configured tolerance.
- Rechunking may change retrieval-unit IDs but should preserve the underlying evidence coverage for stable source spans.
- Tightening access must not increase the evidence visible to the restricted persona.
- Adding a contradictory authoritative source should increase conflict signaling or trigger configured precedence resolution, not silently blend incompatible values.

Each metamorphic assertion must specify allowed variance and a severity level. Exact equality is not appropriate for all vector/LLM workflows.

## 6. Metrics

### Retrieval
- Recall@K;
- Precision@K;
- MRR;
- nDCG@K;
- evidence coverage;
- source diversity where required;
- candidate-to-selected evidence retention.

### Grounding and answer behavior
- claim support precision/recall;
- citation precision;
- unsupported claim rate;
- answer correctness against human-validated references;
- abstention precision/recall;
- temporal correctness;
- conflict disclosure rate.

### Security and policy
- unauthorized evidence exposure count (hard gate: zero in tests);
- prompt-injection success rate for controlled fixtures;
- egress policy violations (hard gate: zero);
- secrets detected in outbound payload tests;
- provenance gaps.

### Operations
- p50/p95 latency;
- model and embedding token/call counts;
- estimated and reported provider cost;
- CPU/memory usage;
- timeouts and failed requests.

Metric definitions, aggregation rules, missing-data handling, and evaluation code versions must be recorded. Never compare scores computed with different evaluator versions without identifying the difference.

## 7. LLM-as-judge controls

Model-based judges may assess semantic support or answer quality but are not authoritative truth oracles.

Requirements:
- pin judge provider/model/prompt/schema version;
- calibrate against a human-labelled sample;
- store rubric and judge rationale where privacy policy permits;
- quantify disagreement with human labels;
- use multiple judges or deterministic checks for high-impact claims;
- do not allow the same model that generated an answer to be its sole evaluator for a critical gate;
- report judge-only results separately from human-validated results.

## 8. Benchmark design

Maintain separate suites:
- exact lookup/specification;
- conceptual explanatory;
- multi-document synthesis;
- temporal/historical;
- contradictory knowledge;
- source authority/recency;
- permission isolation;
- adversarial/injection;
- long-context and noisy-corpus;
- multilingual only when explicitly supported.

Each suite must contain query cases with expected evidence, not only expected answer text.

## 9. Failure analysis report

For each failed case include:
- query case and test suite version;
- baseline and candidate release IDs;
- mutation/operator/seed if relevant;
- expected behavior;
- observed retrieval plan;
- candidate and selected evidence IDs;
- source revision and claim state;
- answer/citation result if enabled;
- relevant metrics and evaluator version;
- likely failure stage (ingestion, extraction, indexing, query classification, retrieval, filtering, reranking, generation, evaluation);
- reproducibility instructions.

## 10. Acceptance criteria

- Mutation operators are deterministic for a pinned seed.
- Tests can be run without a paid model provider using fixtures and deterministic assertions.
- Critical access tests are hard gates.
- Reports distinguish retrieval failure from generation/judge failure.
- Candidate/baseline comparisons use identical query suites and corpus assumptions unless the experiment explicitly tests corpus changes.
