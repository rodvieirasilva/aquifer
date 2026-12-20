# ADR 0002: policy v0.1 without Cedar

**Status:** accepted for v0.1 (2026-12-20)

## Context

The plan proposed Cedar as the embedded policy language, with Aquifer policy
documents compiling to Cedar. The v0.1 goal is a working decision path for
secrets/config delivery: grants plus conditions (IP, time, consumer kind,
attributes, source, sensitivity).

## Decision

Implement the decision engine directly over typed condition clauses
(`Condition` enum) for v0.1. Keep the evaluation input document stable so a
Cedar backend can be added as a third tier later without changing callers.

## Consequences

- No parser or new language to maintain now; conditions are data, validated by
  serde and covered by unit tests.
- Expressiveness is limited to the built-in condition types.
- Adding Cedar later means compiling grant/policy tiers into Cedar entities and
  policies, and keeping `check/test/explain` API-compatible.
