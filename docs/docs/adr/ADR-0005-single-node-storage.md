# ADR-0005 — Files First, PostgreSQL When Releases Need It

- Status: Proposed
- Date: 2026-12-31
- Revised in 0.2.0. The 0.1.0 version proposed PostgreSQL from the start.

## Context

The MVP is one command that reads two folders and writes a report. It has no concurrent users, live release or jobs to coordinate. Requiring a database would make it harder to try and to run in CI. Release switching in Phase 3 does need transactions.

## Decision

Store MVP records as JSON and content as files named by hash. Introduce PostgreSQL in Phase 3 for projects, jobs, approvals and the active release. Keep large content in the file store, with an interface for later S3-compatible storage. Use pgvector as the first optional vector backend. Do not require a graph database or a separate queue.

## Consequences

- The MVP runs without installing a service.
- The same JSON records are imported into PostgreSQL later, so contracts must be stable and versioned.
- Searching across many past runs is limited until Phase 3.
- PostgreSQL's built-in ranking is not BM25. Compare `pg_textsearch` or an in-process index if keyword search moves into the database.
- Starting with PostgreSQL remains possible if the maintainer prefers it; it changes setup and not the checks.
