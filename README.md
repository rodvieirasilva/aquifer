# Aquifer

**One vault for humans, services and agents.**

Aquifer is a secrets and configuration hub: a single source of truth
where a person, a running service and an AI agent all read the same data -
each one seeing only what it is allowed to see - and changes propagate to the
consumers live, without a redeploy.

> Status: idea / design. Nothing is implemented yet.

## Why

Homelabs and small teams end up with three disconnected worlds:

- humans keep passwords in a password manager (Bitwarden, Dashlane, 1Password...)
- services keep their own `.env` files scattered on each host
- agents get handed yet another copy as environment variables or plain files

The same secret ends up in five places, nobody knows which copy is current,
and revoking it means touching every host. Aquifer collapses that into
one vault with many faces.

## The idea

```text
  humans            services                agents
  (web UI,          (SDKs, CLI,             (MCP: tools,
   mobile, CLI)      hot reload)             resources, prompts)
        \               |                     /
         \              v                    /
          +------- Aquifer -------+
          |  protocol + policy engine    |
          |  (who may read what, when)   |
          +-------+------+------+--------+
                  |      |      |
              Bitwarden Vaultwarden Dashlane    <- source adapters
              1Password  OpenBao/Vault  SOPS        ("vault connectors")
              .env file  ...  Aquifer itself <- source = anything
```

- **Pluggable sources.** A secret can come from any vault: Bitwarden /
  Vaultwarden (e.g. via [vaultwarden-secrets-api](https://github.com/Turbootzz/vaultwarden-secrets-api)),
  Dashlane, 1Password, OpenBao/Vault, SOPS, a plain `.env`, or Aquifer's
  own store. The source is an adapter; the consumer never knows which one it is.
- **Its own protocol.** Sources and consumers speak a small, versioned
  protocol, so anything can be a source - an Aquifer instance
  itself (chained or federated vaults).
- **One identity model.** Every consumer (human, service, agent) gets an
  identity and a policy: which secrets, read or write, from which IP/CIDR or
  workload identity, with an audit trail.

## Features

### Config delivery, LaunchDarkly-style
- targeting and per-consumer overrides
- gradual rollout of a config change (staged, canaried, or percentage-based)
- hot reload: consumers are notified/subscribe and re-read without a restart
  where the runtime allows it; otherwise the hub triggers a supervised restart
- kill switch / rollback to the previous value
- audit log: who changed what, when, and which consumers saw it

### A "super vault" for every audience
- humans: web UI, mobile app, CLI
- services: SDKs for many languages, CLI, sidecar/agent mode
- agents: an MCP server (tools, resources, prompts) so LLM agents can read and
  propose changes under policy, never bypassing it

### Access control
- per-secret, per-consumer policies
- identity by token/AppRole/mTLS, optionally bound to source IP or CIDR
- short-lived credentials for machines, longer sessions for people
- full audit log

### Sources ("vault connectors")
Bitwarden, Vaultwarden, Dashlane, 1Password, OpenBao/Vault, SOPS+age, `.env`
files, AWS/GCP/Azure Secret Manager, and Aquifer itself.

## Non-goals (for now)

- replacing your password manager's UI - it can keep being the human front-end
- storing secrets in git

## Name

An aquifer is the underground layer that every well, spring and river draws
from: one hidden source, many outlets. That is the model - a single vault
feeding people, services and agents, each drawing only what its policy allows.

It also keeps the LaunchDarkly contrast that started this ("launch into the
dark" vs. bringing configuration into the open), without being a pun.

## Related

- [vaultwarden-secrets-api](https://github.com/Turbootzz/vaultwarden-secrets-api) -
  a machine API on top of Vaultwarden, a model for a Vaultwarden source adapter
- [LaunchDarkly](https://launchdarkly.com/) - the delivery model being borrowed
