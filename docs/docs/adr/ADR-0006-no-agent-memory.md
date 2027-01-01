# ADR-0006 — Do Not Become an Agent Memory Platform

- Status: Accepted
- Date: 2026-12-31

## Context

VibeCosystem and other existing tools already cover agent memory, cross-session learning, and agent retrieval patterns. VibeCosystem in the user's repository is a fork of `vibeeval/vibecosystem` and is MIT licensed.

## Decision

This product focuses on versioned external knowledge and retrieval-system behavior, not personal/agent memory or multi-agent context management. VibeCosystem is not a runtime dependency. Any copied/adapted code requires exact upstream and license review with MIT notices retained.

## Consequences

- Product identity stays distinct.
- Agent-memory systems may act as clients or sources, not the primary domain.
- No shared memory database or agent hooks are required.
