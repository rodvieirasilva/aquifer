# Example manifests

Everything is a manifest:

```bash
aquifer apply -f aquifer/          # create/update
aquifer plan  -f aquifer/          # dry run
aquifer export -f out/            # round-trip
aquifer validate -f aquifer/      # no database touch
```

These examples expect a `.env` file for the `env` source and a running
Vaultwarden-compatible machine API at `127.0.0.1:8081`. Neither is required to
apply the manifests; sources just report unhealthy until reachable.

No file here contains a secret value: sources are referenced and credentials use
`env:`/`file:` references.

`90-x-tags.yaml` shows metadata extensions: any extra metadata key must start
with `x-` (for example `x-owner` or `x-cost-center`). Extensions are stored with
the resource and come back out on `aquifer export`.
