# 02 — System Architecture

## 1. Architectural style

Start as a **modular monolith with isolated worker processes where resource or trust boundaries require them**. Keep module contracts explicit so extraction, embedding, evaluation, and retrieval workers can be separated later without redesigning the domain.

Do not begin with microservices, Kubernetes, Kafka, or a distributed graph database.

## 2. Logical architecture

```mermaid
flowchart TB
    CLI[CLI / REST API / Minimal Console] --> CP[.NET KnowledgeOps Control Plane]
    CP --> SRC[Source & Snapshot Manager]
    CP --> EVC[Evidence Compiler]
    CP --> RET[Retrieval Runtime]
    CP --> LAB[Mutation & Evaluation Lab]
    CP --> ADP[Adaptive Policy Engine]
    CP --> REL[Knowledge Release Controller]
    SRC --> REG[Artifact & Evidence Registry]
    EVC --> REG
    RET --> REG
    LAB --> REG
    ADP --> REG
    REL --> REG
    RET --> VEC[Vector / Lexical Adapters]
    RET --> MODEL[Model / Reranker Adapters]
    EVC --> EMB[Embedding Adapter]
    SRC --> CON[Source Connectors]
    REL --> ENV[Target Runtime / External RAG Adapter]
    REG --> DB[(PostgreSQL + pgvector)]
    REG --> OBJ[(Content-addressed Blob Store)]
    CP --> OBS[OpenTelemetry]
```

## 3. Main components

### 3.1 Control plane

Responsibilities:
- project/workspace configuration;
- API, CLI command dispatch, authorization, job lifecycle;
- versioned configuration and policy management;
- orchestration of compiler, evaluation, optimization, and release jobs;
- audit events and operational status.

The control plane does not implement the embedding model or a foundation-model inference engine.

### 3.2 Source and snapshot manager

Responsibilities:
- source connector registry;
- source discovery and incremental change detection;
- content-addressed snapshots;
- source metadata, authority, classification, retention, and access policy;
- tombstone/erasure handling.

Initial connector: local filesystem. Next: Git repository pinned to commit/tree identity.

### 3.3 Evidence compiler

Responsibilities:
- parse supported formats;
- normalize text and source locations;
- create retrieval units;
- extract candidate claims and evidence references;
- record parser/extractor versions, confidence, completeness, and limitations;
- emit a compiler artifact manifest.

Deterministic extraction must remain usable without an LLM. Model-assisted extraction is an optional provider call subject to an explicit egress policy and budget.

### 3.4 Knowledge registry

Responsibilities:
- source revisions and evidence records;
- claims, claim relationships, conflict/supersession records;
- retrieval units and index manifests;
- evaluation suites, test cases, run results;
- policy versions, experiments, and release manifests;
- content-addressed artifact references.

Use PostgreSQL relational tables for core entities and relationships initially. A graph database is not required. Graph traversal can be implemented with relational edge tables and indexed queries.

### 3.5 Retrieval runtime

Responsibilities:
- query normalization and feature extraction;
- policy resolution;
- lexical/vector/hybrid retrieval;
- optional reranking and evidence expansion;
- permission filtering;
- evidence packaging and provenance trace;
- optional generation adapter call after evidence selection.

Retrieval and generation are separate stages. A caller may request evidence-only results without invoking a generator.

### 3.6 Adaptive policy engine

Responsibilities:
- maintain a portfolio of retrieval strategies;
- classify workloads using explainable query features;
- execute offline comparisons;
- optimize multi-objective policy candidates;
- record reward/feedback attribution;
- propose policy candidates for release.

The optimizer does not mutate source claims or production indexes directly.

### 3.7 Mutation and evaluation lab

Responsibilities:
- fixed benchmark datasets;
- expected evidence and answer assertions;
- mutation operators and deterministic seeds;
- baseline/candidate replay;
- metric calculations and calibrated model-assisted judging;
- reports and gate results.

### 3.8 Release controller

Responsibilities:
- build and pin candidate artifacts;
- evaluate required gates;
- produce immutable release manifests;
- promotion/rollback state transitions;
- shadow/canary query routing in later phases.

## 4. Proposed technology choices

| Area | Initial choice | Rationale / boundary |
|---|---|---|
| Main platform | .NET 10, C# | Familiar ecosystem, strong API/worker/runtime support |
| Domain/policy functions | C# first; F# for pure policy/optimization modules where useful | Avoid splitting code without measurable benefit |
| ML/research workers | Python, optional and isolated | Mature ML/evaluation ecosystem; not required for deterministic core |
| Metadata and relational graph | PostgreSQL | Transactions, JSONB, full-text search, relational lineage |
| Vector extension | pgvector adapter | Practical initial backend; remains replaceable |
| Lexical search | PostgreSQL full-text initially | Avoid adding a separate search service at MVP |
| Artifact storage | Local filesystem content-addressed store initially; S3-compatible adapter later | Keep large blobs outside relational rows |
| Background jobs | PostgreSQL-backed job table + .NET BackgroundService | Single-node simplicity and durable jobs |
| Observability | OpenTelemetry | Standard traces/metrics/logs; redact content |
| Interface | CLI + REST first; minimal console after workflows stabilize | Avoid spending early effort on UI |
| Deployment | Single-node Linux service + PostgreSQL | No container orchestrator required |

These are defaults, not hard dependencies in domain contracts. Local development may use a packaged Postgres/pgvector environment, but the product itself should not require Docker at runtime.

## 5. Module boundaries

Suggested solution layout:

```text
src/
  KnowledgeOps.Domain/          # IDs, entities, value objects, domain events
  KnowledgeOps.Contracts/       # Versioned public DTOs and adapter interfaces
  KnowledgeOps.Application/     # Use cases, orchestration, release workflows
  KnowledgeOps.Infrastructure/  # PostgreSQL, blob store, job runner, OTel
  KnowledgeOps.Sources/         # Filesystem, Git and later source adapters
  KnowledgeOps.Compiler/        # Parsers, text normalization, claims, evidence
  KnowledgeOps.Retrieval/        # Query pipeline and strategy implementations
  KnowledgeOps.Adaptive/         # Features, experiment design, policy optimizer
  KnowledgeOps.Evaluation/       # Datasets, metrics, mutation operators, judges
  KnowledgeOps.Release/          # Artifacts, gates, promotion and rollback
  KnowledgeOps.Api/              # ASP.NET Core API
  KnowledgeOps.Cli/              # CLI
workers/
  KnowledgeOps.PythonWorker/     # Optional ML algorithms only; versioned protocol
schemas/
  v1/
tests/
  KnowledgeOps.UnitTests/
  KnowledgeOps.ContractTests/
  KnowledgeOps.IntegrationTests/
  KnowledgeOps.GoldenTests/
  KnowledgeOps.Benchmarks/
docs/
```

Do not create one project per tiny feature. These are logical boundaries; some may initially share assemblies.

## 6. Runtime flow: source change to release

```mermaid
sequenceDiagram
    participant User
    participant API
    participant Source as Source Manager
    participant Compiler as Evidence Compiler
    participant Registry
    participant Lab as Eval/Mutation Lab
    participant Retrieval
    participant Release
    User->>API: ingest changed source
    API->>Source: create new source revision
    Source->>Registry: snapshot + manifest
    Source->>Compiler: compile revision
    Compiler->>Registry: evidence + claims + compiler manifest
    API->>Registry: compute semantic diff and impact set
    API->>Lab: generate affected regression/mutation plan
    Lab->>Retrieval: replay baseline and candidate policies
    Retrieval->>Registry: store query traces and measurements
    Lab->>Registry: store eval report and gate results
    API->>Release: assemble candidate release
    Release->>Registry: write immutable manifest
    Release-->>User: candidate status and explanation
```

## 7. Runtime query flow

1. Authenticate request and determine caller identity/tenant/project.
2. Resolve the active release and its retrieval policy.
3. Extract bounded, explainable query features.
4. Select a retrieval plan from the policy.
5. Retrieve candidates from enabled stores.
6. Apply source and evidence permissions before exposing content.
7. Apply temporal, authority, and status filters.
8. Rerank/expand if configured.
9. Return evidence with provenance and a structured trace.
10. Only if requested, call the generator adapter with approved context.
11. Store metadata trace; store content only under explicit retention/telemetry policy.

## 8. Job model

Jobs are durable state machines: `queued → running → succeeded | failed | cancelled | timed_out`.

Each job must have:
- stable ID and idempotency key;
- project and actor identity;
- input artifact references;
- software/configuration versions;
- resource/time/token limits;
- progress and cancellation state;
- output artifact references;
- normalized error/diagnostic data.

A retry creates an attempt record; it does not overwrite the failed attempt.

## 9. Scaling path

Single node first. Scale only when measured load requires it:
- Move CPU/LLM-heavy jobs into isolated worker processes.
- Add independent worker pools by job type.
- Replace PostgreSQL job polling with a queue only after throughput/locking measurements justify it.
- Add partitioning or external blob storage when artifact size/retention requires it.
- Add multiple control-plane instances only after distributed locking and release consistency are designed.

## 10. Architecture quality gates

- Domain has no dependency on provider SDKs or database packages.
- All adapters have versioned contracts and conformance tests.
- Production index writes are only performed by release-controlled build/promote paths.
- Query access control is tested before any generator egress.
- An experiment can be replayed from its manifest and pinned inputs.
- A release can be rolled back without rebuilding old artifacts, subject to retention/deletion policy.
