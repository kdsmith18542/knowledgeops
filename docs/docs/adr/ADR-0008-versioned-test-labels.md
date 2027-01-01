# ADR-0008 — Match Test Labels to Every Revision and Replay Every Test

- Status: Accepted
- Date: 2026-12-31

## Context

Specification 0.1.0 stored expected evidence IDs that depended on the source revision, so a document change broke the label. It also chose tests by following an impact graph through the index. Every test uses the index, so that path selects every test; leaving the index out misses new documents, which have no link to a test yet.

## Decision

Tests store evidence anchors: document, heading path and quoted text. Each revision re-matches the anchors with a deterministic rule and marks the test stable, evolved, added, removed or `needs_review`. A person confirms changed labels.

Every test's retrieval is run on both versions. Impact links explain findings and never decide which tests to skip. Later, a generated answer may be reused only when the full model request is identical, and every answer is still scored against the current expected answer.

## Consequences

- Scores are compared across versions only on stable tests.
- Cost grows with the number of tests, but retrieval is usually far cheaper than generation.
- Teams must spend time reviewing evolved tests.
- A stable label does not prove the expected answer is still complete: a new document can contradict it. Newly returned text on a stable test is therefore shown for review.
