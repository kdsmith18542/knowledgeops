# ADR-0004 — Integrate Existing Ecosystem Capabilities

- Status: Accepted
- Date: 2026-12-31

## Context

The developer has existing projects covering code analysis, task orchestration, agent memory, embeddings, inference, research tooling, portfolio intelligence, and egress security.

## Decision

The new platform owns knowledge evolution, adaptive retrieval policy, mutation/evaluation, and knowledge release engineering. Existing projects are integrated through stable versioned interfaces where suitable. Internal source coupling is avoided initially.

## Consequences

- Less duplicated work and clearer product identity.
- External adapter compatibility becomes a key engineering task.
- Some integrations may remain optional or unavailable until upstream contracts stabilize.
- Code reuse requires separate provenance/license review.
