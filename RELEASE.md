# Releasing Aquifer

Semantic versioning (`MAJOR.MINOR.PATCH`), changelog from Conventional Commits.

## Checklist

1. `mise run check` is green.
2. `mise run coverage` meets the gates (Rust >= 80% lines, WebUI >= 80% lines).
3. `mise run build` produces `target/release/aquifer` and `web/dist`.
4. Run a migration dry-run against a copy of a populated database.
5. `gitleaks git --no-banner --redact` is clean.
6. Bump the version in `Cargo.toml`, `Cargo.lock`, `web/package.json` and `README.md`.
7. Update `CHANGELOG.md` (or the release notes) and `docs/PLAN.md` if scope changed.
8. Commit, tag `vX.Y.Z`, push `--tags`.
9. CI publishes the release artifacts (binary, checksums, container image).
10. Post-release smoke test: `aquifer --version`, `aquifer doctor`, `/healthz`, `/version`,
    a login with a fresh bootstrap token, and one read through an `env` source.

## Rollback

- Keep the previous binary and container image tag.
- The database is forward-only in v0.1: migrations are additive and idempotent, so a
  rollback is running the previous binary against the same database. If a migration is
  not backward compatible, document it here and take a backup first.
- Revoke any token created during the failed release (`aquifer token revoke <prefix>`).
