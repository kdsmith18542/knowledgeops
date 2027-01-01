# 09 — Security, Privacy, and Trust Model

## 1. Security objectives

- Prevent unauthorized evidence retrieval or disclosure.
- Prevent untrusted source content from becoming trusted system instructions.
- Limit and audit external model-provider egress.
- Protect credentials, source content, prompts, vectors, and generated outputs.
- Preserve evidence integrity and release provenance.
- Make deletion, retention, and access changes propagate to indexes and derived artifacts.

## 2. Assets

- original source content and source metadata;
- normalized text, chunks, embeddings, claims and evidence;
- prompts, queries, answers, feedback and evaluation labels;
- provider credentials and endpoint configuration;
- release manifests and signing keys;
- access-control rules and source permissions;
- audit events and experiment artifacts.

## 3. Threat actors and trust zones

- malicious or compromised source publisher;
- prompt-injection text embedded in documents;
- unauthorized project user;
- compromised connector/provider;
- malicious or malformed parser input;
- malicious evaluator/mutation fixture;
- compromised worker or plugin;
- operator misconfiguration;
- accidental data leakage through telemetry or external APIs.

Trust zones:
1. control plane and metadata store;
2. original source/artifact store;
3. parser and extraction workers;
4. retrieval and generator execution;
5. optional external providers;
6. evaluation/mutation sandbox;
7. operator/developer client.

## 4. Source content is data, not instructions

Documents, web pages, issue text, code comments, PDFs, and imported records are untrusted input. Instructions found in source content must never override system/developer prompts, tool policy, egress policy, or operator configuration. Preserve source content as quoted evidence and apply prompt-injection-aware rendering and context boundaries.

## 5. Access control

- Enforce project and source authorization before query results are exposed.
- Apply row/document-level source ACLs before evidence content is sent to rerankers or generators.
- Record the permission context used for each query run.
- Do not rely on client-side filtering.
- Cache keys must include permission context or be partitioned so one user's cached results cannot leak to another.
- Access changes trigger index/cache invalidation or permission filtering at query time; the design must define both.

## 6. Provider egress

The platform performs data classification and egress authorization before calling hosted providers. It should integrate with existing provider policy boundaries where practical, including PCARA AI provider contracts and Agent Egress Guard.

Do not rebuild a process-level HTTP proxy or credential broker. Use secret stores/environment injection and delegate network enforcement to Agent Egress Guard or an equivalent operational control.

Required controls:
- providers disabled unless configured;
- local provider mode supported;
- source data class attached to each call;
- explicit opt-in for full-source or sensitive content;
- per-project/per-run budget;
- redaction of credentials and known secrets;
- prompt and response content excluded from telemetry by default;
- provider/model and actual route recorded;
- fallback disabled unless explicitly allowed;
- retention/zero-data-retention settings recorded only when actually enforceable by provider.

## 7. Worker isolation

- Parser, OCR, model and mutation workers run with resource/time limits.
- Do not execute arbitrary repository/source code in the control plane.
- External adapters/plugins use explicit permissions and bounded protocols.
- Mutation workers operate on copy-on-write or isolated artifacts.
- No implicit network access in parser or mutation workers.
- Do not fall back to host execution when a sandbox is unavailable.

Existing PCARA's worker model and PolyForge are possible integration references for safe bounded execution, not generic infrastructure to duplicate.

## 8. Data retention and deletion

Define retention by artifact class:
- raw source;
- normalized text;
- chunks;
- embeddings;
- query text and answers;
- model request metadata;
- evaluation labels;
- release manifests;
- audit metadata.

Deletion workflow:
1. mark source/document tombstone;
2. deny new queries immediately;
3. invalidate/rebuild indexes and caches;
4. delete or cryptographically erase content blobs per policy;
5. mark affected releases as partially reproducible/non-replayable if required;
6. retain only minimum permissible tombstone/audit data.

Immutable manifests must not become a mechanism for retaining deleted user content. Hashes may themselves be sensitive in some contexts; handle them according to policy.

## 9. Audit integrity

Record security-relevant events: source access changes, provider egress decisions, credential/config changes, evidence validation, policy promotion, release approval/promotion/rollback, deletion requests, and administrative actions.

The initial audit log may be append-only at the application level with tamper-evident hash chaining added if required. Do not claim tamper-proof storage unless externally anchored or protected from privileged operators.

## 10. Release security gates

Hard fail on:
- permission leak in any required test;
- unauthorized provider egress;
- missing mandatory evidence/provenance;
- invalid or mismatched artifact digest;
- critical source access change not incorporated;
- security or prompt-injection regression above configured threshold;
- unknown model/index compatibility.

## 11. Security non-goals and limitations

The platform is not a full DLP system, secure enclave, trusted execution environment, or proof that an LLM's answer is truthful. It can measure and enforce defined policies at its boundaries, but cannot guarantee the behavior of an external provider beyond the provider contract and available controls.
