# ADR 0001: one crate for v0.1

**Status:** accepted (2026-12-20)

## Context

The plan proposed a seven-crate workspace (`core`, `protocol`, `store`,
`sources`, `server`, `cli`, `mcp`). The project is starting from an empty
repository and needs fast iteration with a single `cargo test` and no
cross-crate visibility friction.

## Decision

Use one library crate with strict module boundaries that mirror the planned
crates. The binary is a thin shell over the library (`src/lib.rs`).

## Consequences

- Faster builds and easier refactors now.
- Splitting into workspace crates later is mechanical: modules already have
  one-way dependencies (domain <- store/policy/flags/sources <- server/cli/mcp).
- The rule stays: domain logic has no HTTP, SQL or filesystem.
