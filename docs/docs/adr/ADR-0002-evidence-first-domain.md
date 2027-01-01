# ADR-0002 — Evidence and Claims Are First-Class Domain Objects

- Status: Accepted; amended by ADR-0007 (claims are optional and conditional)
- Date: 2026-12-31

## Context

A chunk-only representation loses explicit claim identity, temporal scope, source authority, contradiction, and provenance semantics.

## Decision

Model source revisions, evidence records, claims, claim-evidence links, temporal validity, and conflicts as first-class objects. Retrieval chunks and indexes are derived artifacts.

## Consequences

- Knowledge changes can be compared at evidence/claim level.
- Rechunking does not redefine the identity of a fact.
- Extraction must preserve source locators and uncertainty.
- Domain is more expressive than basic document stores and requires careful schemas.
