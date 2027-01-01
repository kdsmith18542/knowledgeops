# ADR-0007 — The First Version Checks Updates to an Existing RAG Application

- Status: Accepted
- Date: 2026-12-31
- Amends: ADR-0002, ADR-0003

## Context

Specification 0.1.0 built a complete retrieval system and claim model before connecting to an application a team already runs. The primary users already have such an application. The individual capabilities also exist in other tools, listed in `14-related-work.md`.

## Decision

The MVP is one command that checks a document update against an existing RAG application. The maintainer is the first user, with public documentation history as the first real test data. Models, when needed later, are reached through standard endpoints. Built-in retrieval is limited to a reference search for tests and demonstrations. Release switching, mutations, claims and retrieval optimization follow in that order. Claims and optimization are conditional on recorded decision tests.

## Consequences

- Target users can try the product without replacing anything.
- One unrelated application and, later, one unrelated model server must also work, so the product does not become specific to one person's setup.
- The MVP checks what retrieval returned and does not judge final answers.
- Claims stay in the domain model as an optional layer and are no longer required by other modules.
- Adaptive retrieval is no longer a defining part of the product.
- Product value depends on applications exposing enough source information through the adapter.
