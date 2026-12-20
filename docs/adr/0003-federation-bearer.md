# ADR 0003: federation v0.1 uses bearer peer tokens

**Status:** accepted for v0.1 (2026-12-20)

## Context

The plan specified HTTPS + mTLS + RFC 8693 token exchange + signed bundles.
Those are the right production mechanisms but add certificate lifecycle,
token exchange and signing infrastructure before the federation data path
is proven.

## Decision

For v0.1, a peer authenticates with a normal Aquifer bearer token carrying
`peer:<name>`. Path delegation requires both the `FederationPeer.paths` list
and a policy grant for the peer principal. Hop limit is 2 and a trace id is
propagated into both audits.

## Consequences

- The delegation and audit semantics can be tested end-to-end now.
- Transport trust is only as strong as the bearer token; mTLS and token
  exchange remain required before calling this production-grade.
- The read endpoint and response shape are designed to survive the transport
  upgrade.
