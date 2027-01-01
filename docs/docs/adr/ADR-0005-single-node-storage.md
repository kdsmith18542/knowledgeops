# ADR-0005 — PostgreSQL and Content-Addressed Blob Storage First

- Status: Proposed
- Date: 2026-12-31

## Context

The platform needs transactional metadata, searchable claims, relational dependency edges, and potentially large immutable artifacts. The first target is a practical single-node deployment.

## Decision

Use PostgreSQL for metadata and relational records, pgvector as the first optional vector backend, PostgreSQL full-text search for lexical retrieval, and a content-addressed local filesystem blob store. Keep an object-store interface for future S3-compatible implementations. Do not require a separate graph database or queue in MVP.

## Consequences

- Minimal operational footprint for a single node.
- pgvector remains an adapter, not a domain dependency.
- Blob backup/restore and metadata consistency must be documented.
- Revisit if corpus size, concurrency, or query load exceed measured limits.
