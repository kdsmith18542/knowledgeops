# 02 — System Architecture

## 1. Architectural style

The MVP is **one .NET command that reads files and writes files**. It needs no server, database, GPU or model provider.

Later phases grow into a modular monolith, with isolated worker processes only where resource or trust boundaries require them. Keep module contracts explicit so parts can be separated later without redesigning the domain.

Do not begin with microservices, Kubernetes, Kafka or a distributed graph database.

## 2. Logical architecture

### MVP

```mermaid
flowchart LR
    OLD[Old documents] --> SRC[Read + hash]
    NEW[New documents] --> SRC
    SRC --> ALIGN[Section aligner]
    SUITE[Test suite] --> LABEL[Label matcher]
    ALIGN --> LABEL
    LABEL --> RUN[Test runner]
    RUN --> TGT[Target adapter]
    TGT --> APP[Existing RAG app: old and new versions]
    TGT --> SAVED[Saved responses]
    TGT --> BM25[Built-in BM25 search]
    RUN --> FIND[Findings + gates]
    ALIGN --> FIND
    FIND --> OUT[Report, release record, exit code]
    SRC --> STORE[(Content-addressed files)]
    OUT --> STORE
```

### Later phases

```mermaid
flowchart TB
    CLI[CLI / REST API] --> CP[Control plane]
    CP --> CHECK[Update check]
    CP --> REL[Release controller: Phase 3]
    CP --> LAB[Mutation lab: Phase 4]
    CP -. conditional .-> CLM[Claims: Phase 5]
    CP -. conditional .-> ADP[Retrieval optimizer: Phase 6]
    CHECK --> REG[Registry]
    REL --> REG
    LAB --> REG
    REG --> DB[(PostgreSQL)]
    REG --> OBJ[(Content-addressed files)]
    CHECK --> TGT[Target adapters]
    LAB --> TGT
    LAB --> MODEL[Model adapters: standard HTTP endpoints]
```

## 3. Main components

### 3.1 Source reader (MVP)

- reads two local folders, and later Git commits;
- records hashes, sizes, media types and a read status for every file;
- extracts Markdown, plain text and HTML with source locations.

### 3.2 Section aligner (MVP)

Pairs sections between two versions with a deterministic, versioned rule. See `05-evidence-compiler.md`, section 9.

### 3.3 Label matcher (MVP)

Matches each test's evidence anchors to both versions and assigns its change class. See `07-mutation-and-evaluation.md`, section 3.

### 3.4 Target adapters (MVP)

A target is the application being checked. An adapter takes a question, a persona and a document version, and returns the ranked text that the application retrieved, with whatever source information it has.

| Adapter | Use |
|---|---|
| Local command | Runs a configured program for each question and reads JSON from its output |
| HTTP | Calls a configured address |
| Saved responses | Replays responses recorded earlier |
| Built-in BM25 | Small in-process keyword search for tests and demonstrations |
| MCP over stdio | After the MVP: calls a configured search tool on a Model Context Protocol server |

Rules:
- The two versions must be separate instances, indexes or databases. The adapter never changes the live one.
- Missing source information is reported as a limitation and never invented.
- Returned text is matched to sections by document path and quoted text. Text that matches neither version is reported as unmatched.
- Target output is untrusted data.

### 3.5 Findings, gates and release record (MVP)

Combines section changes, label classes and target responses into findings, applies gates and writes the files described in `08-knowledge-release.md`.

### 3.6 Registry and control plane (Phase 3)

Adds persistent projects, jobs, approvals, an active release and rollback. This is where a database and API first appear.

### 3.7 Mutation lab (Phase 4), claims (Phase 5), optimizer (Phase 6)

See `07-mutation-and-evaluation.md`, `05-evidence-compiler.md` and `06-adaptive-retrieval.md`. Phases 5 and 6 are conditional.

## 4. Technology choices

| Area | MVP | Later |
|---|---|---|
| Main platform | .NET 10 (LTS), C# | Same |
| Storage | Files named by content hash | PostgreSQL for records from Phase 3; same file store for large content |
| Keyword search | In-process BM25, for the reference search only | Evaluate `pg_textsearch` if search moves into PostgreSQL |
| Vector search | None | pgvector adapter |
| Models | None | Any server with OpenAI-compatible endpoints; see section 5 |
| Model interfaces | None | Check `Microsoft.Extensions.AI` and its evaluation libraries before writing new ones |
| Jobs | Run to completion in one process | Database job table and a background service |
| ML/research workers | None | Python, optional and isolated |
| Telemetry | Local log without document text | OpenTelemetry, content redacted |
| Interface | CLI | CLI and REST; a console after workflows stabilize |

Notes:
- PostgreSQL's built-in full-text ranking is not BM25. Do not describe it as BM25.
- Filters must run inside the search, not after it. A vector index that filters afterwards can return fewer results than asked for. pgvector 1.0 turns [iterative index scans](https://pgvector.app/filtering) on by default; earlier versions need them enabled. Measure recall separately for each permission group.
- .NET 10 is supported until November 2028.

The MVP can move to PostgreSQL later without changing its contracts, because stored records are the same JSON documents.

## 5. Model endpoints

No model is needed for the MVP. Later phases reach models only through standard HTTP endpoints, so anyone can choose their own server:

| Need | Endpoint |
|---|---|
| Answers | `/v1/chat/completions` |
| Embeddings | `/v1/embeddings` |
| Reranking | `/v1/rerank` |

The maintainer's own inference projects are the first servers to be tested. Nothing in the product may require them. See `04-integration-and-reuse.md`, section 5.

## 6. Module boundaries

MVP layout:

```text
src/
  KnowledgeOps.Core/      # Documents, sections, alignment, labels, findings, gates
  KnowledgeOps.Targets/   # Command, HTTP, saved-response and BM25 adapters
  KnowledgeOps.Cli/       # Command, configuration, report writing
schemas/
  v1/
tests/
  KnowledgeOps.UnitTests/
  KnowledgeOps.ContractTests/
  KnowledgeOps.GoldenTests/
  KnowledgeOps.RealRevisions/
docs/
```

Add `KnowledgeOps.Registry`, `KnowledgeOps.Release`, `KnowledgeOps.Evaluation` and `KnowledgeOps.Api` when their phase starts, not before. `KnowledgeOps.Claims` and `KnowledgeOps.Adaptive` exist only if their decision tests pass.

## 7. Update check flow

```mermaid
sequenceDiagram
    participant User
    participant Check as Update check
    participant Target as RAG app
    User->>Check: old docs, new docs, tests, target settings
    Check->>Check: hash and read both versions
    Check->>Check: align sections
    Check->>Check: match labels, assign change classes
    loop every test
        Check->>Target: question + persona, old version
        Target-->>Check: retrieved text
        Check->>Target: question + persona, new version
        Target-->>Check: retrieved text
    end
    Check->>Check: findings and gates
    Check-->>User: report, release record, exit code
```

Every test runs on both versions. The links between changed sections, retrieved text and tests explain a finding. They are not used to skip tests.

## 8. Query flow of the later retrieval runtime

1. Authenticate the request and resolve identity and project.
2. Resolve the active release and its retrieval settings.
3. Search with permission, time and status filters applied inside the search.
4. Combine or rerank if configured.
5. Check permissions again on the final results.
6. Return evidence with provenance and a trace.
7. Call a generator only if asked, with approved context.
8. Store trace metadata; store content only under an explicit retention policy.

## 9. Runs and jobs

An MVP run writes to a temporary folder and renames it when complete, so an interrupted run never looks finished.

From Phase 3, jobs are durable state machines: `queued → running → succeeded | failed | cancelled | timed_out`. Each job records its ID, actor, inputs, versions, limits, progress, outputs and errors. A retry creates a new attempt and keeps the failed one.

## 10. Scaling path

Single node first. Scale only when measured load requires it:
- run target calls in parallel within a configured limit;
- move heavy jobs into isolated worker processes;
- replace database polling with a queue only after measurements justify it;
- add external object storage when size or retention requires it.

## 11. Architecture quality gates

- Core has no dependency on provider SDKs, HTTP or database packages.
- All adapters have versioned contracts and conformance tests.
- The command never writes to a source folder or a target's live index.
- A run can be repeated from its manifest and saved responses.
- From Phase 3, a release can be rolled back without rebuilding, subject to retention and deletion policy.
