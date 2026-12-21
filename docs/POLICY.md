# Policy

Aquifer does not invent a fifth access-control model. It uses the four standard
ones where each is strongest, and exposes one decision point.

| Model | What it contributes | Where it lives in Aquifer |
|---|---|---|
| RBAC | Roles and grants (`reader`, `peer`, `admin`) | `Grant` resources, `Consumer.roles` |
| ABAC | Context and attributes (IP, time, kind, region, source) | `Policy.conditions` |
| ReBAC | Hierarchy and delegation (namespace → path prefix → item) | Path prefixes, federation path delegation |
| PBAC | Decisions are external policy, versioned like code | Manifests, `policy test`, audit |

## Decision input

```
principal: { id, name, kind, namespace, roles[], attributes{} }
action:    read | write | watch | admin ...
resource:  { path, namespace, source, sensitive }
context:   { source_ip, time, mfa, via, protocol }
```

The input shape is a stable contract: a future Cedar backend must produce the
same answer for the same document.

## Grants (baseline)

```yaml
kind: Grant
spec:
  consumer: billing-api      # or role: reader
  resource: apps/billing     # prefix
  actions: [read, watch]
```

- A grant matches when the subject matches (`consumer` name or one of the
  principal's `roles`), the action matches (`*` allowed), and the resource path
  is covered by the prefix.
- Prefix matching is boundary-aware: `apps/billing` covers
  `apps/billing/db` but not `apps/billing-other`.

## Policies (conditions)

```yaml
kind: Policy
spec:
  effect: permit           # or deny
  principal: { consumers: [], kinds: [agent], roles: [] }
  action: [read]
  resource: { path: "apps/ops/*" }
  conditions:
    - type: source_ip_cidr
      cidrs: ["10.0.0.0/8"]
  enabled: true
```

Empty selector lists mean "any". A policy matches when every condition passes.

### Condition reference

| Type | Fields | Passes when |
|---|---|---|
| `source_ip_cidr` | `cidrs: [..]` | The request IP is in one of the CIDRs. Missing IP fails. |
| `time_window` | `start`, `end`, `offset_minutes` | Local time (UTC + offset) is in `[start, end)`, wrapping midnight. |
| `consumer_kind` | `kinds: [..]` | The principal kind matches. |
| `attribute_equals` | `key`, `value` | The principal attribute equals the JSON value. |
| `source` | `sources: [..]` | The resolved source name matches. |
| `protocol` | `protocols: [..]` | The delivery protocol matches. A missing protocol fails closed unless the list is empty. |
| `sensitive` | `value: bool` | The resolved item sensitivity matches. |

`/v1/policy/check` accepts an optional `protocol` in the request body
(default `http`), so a policy can be tested for a specific transport.

## Per-resource protocol lists

Independent of policy conditions, three resources can narrow which transport is
usable at all: `Consumer.spec.protocols`, `Source.spec.protocols` and
`Item.spec.protocols`. Empty inherits `[protocols] enabled`; a non-empty list
must contain the protocol. The consumer check happens after authentication at
the entry point, and source/item checks happen after a read resolves its target
(the entry comes back `allowed: false` with a reason). Both layers must allow a
delivery. See [PROTOCOL.md](PROTOCOL.md).

### Evaluation order

1. `admin` role → allow (audited, obligations `["audit"]`).
2. Any matching `deny` policy → deny.
3. Any matching grant or `permit` policy → allow.
4. Otherwise → deny.

The result carries `reason`, `matched` (grant/policy names) and `obligations`.

## Federation principal

A peer is a principal of kind `peer` with its consumer roles. It needs:

- a token scope `peer:<name>`,
- a `FederationPeer` whose `paths` cover the requested path,
- a grant or permit policy for the requested path.

Both the delegation list and the policy must allow; neither alone is enough.

## Testing policies

```bash
aquifer policy check read apps/billing/db_password --consumer billing-api
aquifer policy test cases.yaml
```

```yaml
# cases.yaml
cases:
  - name: billing can read its own secret
    consumer: billing-api
    action: read
    path: apps/billing/db_password
    expect: true
  - name: billing cannot read another app
    consumer: billing-api
    action: read
    path: apps/other/token
    expect: false
```

The WebUI's Policies page runs the same check through `/v1/policy/check`.
Every check is audited.

## Limits and roadmap

- Conditions are typed clauses, not a general language (ADR 0002). A Cedar
  tier is the planned escape hatch for complex rules.
- Groups are not yet expanded; roles on the consumer are.
- `time_window` uses a fixed UTC offset, not IANA time zones.
- No attribute source (PIP) yet: attributes are whatever the consumer record
  carries plus request context.
