# Evidence-Driven KnowledgeOps Platform

[![CI](https://github.com/kdsmith18542/knowledgeops/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/kdsmith18542/knowledgeops/actions/workflows/ci.yml)
[![Status: specification pack 0.1.0](https://img.shields.io/badge/status-specification%20pack%200.1.0-yellow)](docs/README.md)

An evidence-first MLOps platform for knowledge-dependent AI systems. KnowledgeOps
brings four capabilities into one engineering lifecycle:

1. **Knowledge evolution** — immutable source revisions, evidence extraction,
   claim-level changes, temporal validity, provenance, conflicts and supersession.
2. **Adaptive retrieval** — a native retrieval runtime and policy optimizer for
   different query classes and knowledge states.
3. **Mutation and evaluation** — controlled corpus mutations, metamorphic tests,
   query replay, retrieval/answer evaluation and security regression tests.
4. **Knowledge release engineering** — reproducible candidate builds, quality
   gates, shadow/canary promotion, rollback and release manifests.

The platform is not a chatbot builder, general-purpose agent framework, vector
database, model-serving platform or generic observability dashboard. It owns the
knowledge-evolution, retrieval-evaluation and release lifecycle, and integrates
existing projects through adapters.

## Status

- Current revision: **specification pack 0.1.0** (2026-12-31).
- Implementation has not started and is not yet authorized; see
  [docs/10-implementation-roadmap.md](docs/10-implementation-roadmap.md).
- Product name and license are open Phase 0 decisions; “KnowledgeOps” is the
  working descriptor and repository name.
- Planned stack: .NET 10/C# core, optional Python ML/research workers,
  PostgreSQL + pgvector, content-addressed local artifact storage, CLI and REST;
  see [docs/02-system-architecture.md](docs/02-system-architecture.md).

## Documentation

The full specification pack starts at [docs/README.md](docs/README.md), with a
verified manifest at [docs/MANIFEST.sha256](docs/MANIFEST.sha256).

| Document | Purpose |
| --- | --- |
| [Specification pack index](docs/README.md) | Reading order, scope, status vocabulary and integration boundaries |
| [Project charter](docs/00-project-charter.md) | Vision, users, goals, non-goals and success measures |
| [Product requirements](docs/01-product-requirements.md) | Functional/non-functional requirements and acceptance criteria |
| [System architecture](docs/02-system-architecture.md) | Logical architecture, technology choices, module boundaries and runtime flows |
| [Domain model](docs/03-domain-model.md) | Core entities, identity and temporal semantics |
| [Integration and reuse](docs/04-integration-and-reuse.md) | Boundaries with Polyglot.Guru/PCARA, QuiltMesh, GoEdgeInfer and other projects |
| [Evidence compiler](docs/05-evidence-compiler.md) | Evidence extraction, claims and semantic knowledge model |
| [Adaptive retrieval](docs/06-adaptive-retrieval.md) | Native retrieval runtime and policy optimization |
| [Mutation and evaluation](docs/07-mutation-and-evaluation.md) | Mutation operators, metamorphic tests and evaluation metrics |
| [Knowledge release](docs/08-knowledge-release.md) | Reproducible releases, gates, promotion and rollback |
| [Security and privacy](docs/09-security-and-privacy.md) | Threat model, trust boundaries, egress and retention |
| [Implementation roadmap](docs/10-implementation-roadmap.md) | Phases, dependencies and exit gates |
| [MVP backlog](docs/11-mvp-backlog.md) | Initial epics and work packages |
| [Research and benchmark plan](docs/12-research-and-benchmark-plan.md) | Experimental questions, datasets and kill criteria |
| [Coding agent rules](docs/13-agent-implementation-rules.md) | Product boundaries, architecture, evidence and testing guardrails |
| [Development](docs/development.md) | Repository layout, checks, CI and planned implementation structure |
| [Security policy](SECURITY.md) | Private vulnerability reporting and current scope |
| [Changelog](CHANGELOG.md) | Repository and specification-pack history |

## Development

The repository currently contains the specification pack and repository checks.
There is no application code, build or release artifact yet; see
[docs/development.md](docs/development.md) for how to run the checks and what
CI validates.

## Security

Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md).
Until implementation starts, source content, prompts, credentials and project
data must not be committed to this repository.
