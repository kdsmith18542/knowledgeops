# ADR-0003 — Adaptive Retrieval Ships in Stages

- Status: Accepted; amended by ADR-0007 (adaptive retrieval is conditional and no longer a defining part)
- Date: 2026-12-31

## Context

Adaptive retrieval is a defining part of the product, but automatic live learning from noisy production feedback is risky and difficult to evaluate.

## Decision

Define adaptive policy interfaces and experiment records at the start. Implement offline optimization first. Add shadow and canary modes only after reproducible evaluation and security gates exist. Online/contextual learning remains opt-in and deferred.

## Consequences

- Adaptive retrieval is not an afterthought or a separate future product.
- Initial releases remain predictable and testable.
- Research claims require held-out evaluation and simple baselines.
