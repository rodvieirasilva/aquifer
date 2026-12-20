# Security

## Reporting

Aquifer is a homelab/early-stage project. Report suspected vulnerabilities
privately to the maintainer before opening a public issue. Do not include real
secret values in a report; use redacted reproductions.

## Threat model

| Asset | Adversary | Control |
|---|---|---|
| Secret values | Stolen consumer token | Scoped tokens, expiry, revocation, per-path policy, audit |
| Secret values | Malicious agent | Agent principal kind, policy conditions, capability/tool design, proposals instead of writes |
| Secret values | Compromised source | Per-source credentials, health isolation, no cross-source fallback |
| Admin plane | Stolen admin token | High-entropy tokens hashed at rest, audit, revocation; SSO planned |
| Audit trail | Tampering | Append-only rows, hash chain (`prev_hash` + SHA-256) |
| Logs/events | Accidental leakage | `SecretValue` redacted `Debug`, no values in SSE, audit metadata only |
| Database file | Disk theft | File permissions; encrypted cache is planned. Values are not stored. |
| Peer instance | Impersonation | Peer token + path delegation + policy + hop limit + trace id; mTLS planned |
| Browser session | XSS/token theft | Token in memory only, no localStorage/sessionStorage, CSP planned |

## Secret handling

- Values are wrapped in `SecretValue`: redacted `Debug`, zeroized on drop,
  plaintext only through `expose()`/`into_exposed()`.
- SSE events carry paths and versions only.
- Audit `details` never contain values; source snapshots store SHA-256
  fingerprints, not values.
- `aquifer run` injects values into a child process environment and never
  prints them. A child can of course read its own environment.
- The WebUI masks sensitive values until an explicit per-row reveal.

## Tokens

- Format `aq_<8-char prefix>_<32 random bytes, base64url>`.
- Stored as SHA-256 hash plus prefix and last4. High entropy makes a slow KDF
  unnecessary for lookup; human passwords would need Argon2id.
- Scopes: `read`, `write`, `admin`, `peer:<name>`. Roles can also grant admin.
- Expiry and revocation are checked on every request; the hash comparison is
  constant-time.
- Tokens are shown exactly once.

## Policy pitfalls to guard against

- A grant with an empty or `*` resource is effectively global; review it.
- Empty condition lists mean "no extra restriction"; a policy with no
  conditions and `permit` is a broad allow.
- Deny wins, but only if the policy actually matches (IP missing fails CIDR).
- Admin bypass is intentional and audited; do not use it for agents.
- Federation requires both delegation and policy; do not collapse them.

## Web security

- Same-origin API; no third-party scripts in the bundle.
- Token kept in React state, not web storage.
- Values are rendered as text, never as raw HTML.
- Strict CSP, `X-Content-Type-Options`, and `Referrer-Policy` are planned for
  the static file handler.

## Known gaps (accepted for v0.1)

- Federation uses bearer tokens instead of mTLS + RFC 8693 (ADR 0003).
- No OIDC/SSO; local admin token only.
- No rate limiting on auth attempts or reads yet.
- No encrypted value cache; a source outage means no read.
- No CSP header yet.
- The master key file is created `0600` but is not yet used for encryption or
  signing; it is reserved for the federation upgrade.
- Audit hash chain detects alteration of a row, but there is no signed
  checkpoint yet.
