# Source adapters

A source is any system that can list keys and return values. Aquifer never
requires a source to change: adapters live on the Aquifer side.

## Trait

```rust
#[async_trait]
pub trait SourceAdapter: Send + Sync {
    fn kind(&self) -> &str;
    async fn probe(&self) -> SourceHealth;
    async fn list(&self, prefix: &str) -> Result<Vec<String>, SourceError>;
    async fn read(&self, key: &str) -> Result<SecretValue, SourceError>;
    async fn snapshot(&self) -> Result<BTreeMap<String, String>, SourceError>;
}
```

- Keys are relative to the source's configured `prefix`. The server strips the
  prefix before calling the adapter.
- `snapshot` returns fingerprints for change detection. The default implementation
  lists then reads every key; adapters that can fetch everything at once
  (env, Vaultwarden) override it to avoid N+1 calls.
- `SourceHealth` is `healthy` or `degraded` with a message. Errors map to
  `Unavailable`, `NotFound`, `Unauthorized`, `Config` or `Io`.

## Credentials

`credential_ref` is one of:

- `env:NAME` reads an environment variable.
- `file:PATH` reads a file (trimmed).

The resolved value is never logged. Manifests must not contain the value.

## `env`

```yaml
spec:
  type: env
  files: [".env", "apps/*/.env"]   # globs, directories are not special
  include_process_env: false
  prefix: apps                    # Aquifer path prefix
```

- Keys are lowercased and `__` becomes `/`:
  `BILLING__DB__PASSWORD` → `billing/db/password`.
- Later files override earlier ones; process env (when enabled) wins.
- Values are re-read on each access; the poller fingerprints them.
- Do not enable `include_process_env` on a shared server without thinking: it
  exposes everything in the server's environment as a source.

## `vaultwarden`

Two modes, because Vaultwarden's native API is a Bitwarden client API and
client-side crypto is out of scope for v0.1.

### `mode: http` (default)

```yaml
spec:
  type: vaultwarden
  endpoint: http://127.0.0.1:8081
  credential_ref: env:VW_CREDENTIALS
  prefix: shared
```

`GET {endpoint}/items` with `Authorization: Bearer <credential>`. Accepted JSON:

```json
{"items": [{"name": "Billing DB", "fields": {"Password": "x", "User": "y"}}]}
```

→ `billing-db/password`, `billing-db/user`

or a flat map:

```json
{"apps/billing/db_password": "x"}
```

This is the shape a machine API such as `vaultwarden-secrets-api` can provide.

### `mode: command`

```yaml
spec:
  type: vaultwarden
  mode: command
  command: ["bw", "list", "items"]
  credential_ref: env:BW_SESSION
```

The credential is passed as `BW_SESSION`. `bw list items` JSON is flattened:
item name → base path; `login.username`, `login.password`, `login.totp`, `notes`
and custom fields become child keys. Requires the Bitwarden CLI installed and
unlocked.

## `aquifer` (federation)

```yaml
spec:
  type: aquifer
  endpoint: https://edge.home.arpa:8766
  credential_ref: env:EDGE_TOKEN
  paths: ["edge/*"]      # used for list(); reads are exact paths
```

Calls `POST {endpoint}/v1/federation/read` with a `peer:<name>` token and
`X-Aquifer-Hop`. Configure the source with an **empty** `prefix` so paths are
forwarded unchanged; the remote path is the Aquifer path.

## Adding an adapter

1. Create `src/sources/<name>.rs` with a struct holding only what it needs.
2. Implement `SourceAdapter`; override `snapshot` if a single fetch is possible.
3. Add a variant to `registry::build`.
4. Add contract tests with a fake server or temp files. Never hit a real vault in tests.
5. Document the spec fields and credential shape here.
6. Update the source template in the WebUI and the example manifests.

## Roadmap

OpenBao/Vault (a thin HTTP client is preferred over a large client crate),
SOPS/age, 1Password, GitHub Actions secrets, and a native Bitwarden crypto mode.
