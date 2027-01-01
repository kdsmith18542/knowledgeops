# ADR-0001 — Start as a Modular Monolith

- Status: Accepted
- Date: 2026-12-31

## Context

The project combines several engines but is being developed by a small team. Premature service decomposition adds operational and contract overhead.

## Decision

Start with a modular monolith and explicit module boundaries. Isolate only workloads that require different runtime dependencies, resource limits, or trust boundaries.

## Consequences

- Simpler single-node deployment and debugging.
- Clear boundaries make later process extraction possible.
- Module boundaries require architecture tests to prevent accidental coupling.
- Scale-out is postponed until measured needs justify it.
