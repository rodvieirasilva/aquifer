# Federation demo

Two Aquifer instances:

- **edge** (`:8841`) owns the secret in an `env` source and delegates
  `edge/*` to the peer named `hub`.
- **hub** (`:8842`) has an `aquifer` source pointed at edge, authenticated with
  a `peer:hub` token, and reads `edge/app/token` as `federated/edge/app/token`.

Both sides write an audit record: edge logs `federation.read` with the peer and
a trace id, hub logs the `read` against source `federated-edge`.

## Scripted test

```bash
cargo build
./examples/simple-federation/test.sh
```

It starts both instances on temp databases, creates the peer token and a
consumer token, reads through the hub, and asserts the value plus both audit
records.

## Manual demo

```bash
mise r examples:simple-federation
# use the curl command it prints
mise r examples:simple-federation:down
```

## Files

- `edge/aquifer.yaml` - source, peer consumer, grant and `FederationPeer`.
- `hub/aquifer.yaml` - federated source, consumer and grant.
- `verify.mjs` - asserts the edge and hub audit records.
