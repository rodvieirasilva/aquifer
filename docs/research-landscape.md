# Aquifer: landscape, alternatives and differentiation

**Date:** 2026-12-20
**Scope:** authorization models and products (RBAC, ABAC, ReBAC, PBAC, Permit.io and friends), configuration and feature flags, secrets management, GitHub and its alternatives, and where Aquifer fits or does not.

**How this was researched.** The web-search API was unavailable in this workspace, so this is built from direct fetches of official documentation (OpenFGA, Cerbos, Casbin, External Secrets Operator, OpenBao, Infisical, Unleash, Doppler, SOPS, OpenFeature, Permify, Permit.io, GitHub Docs, GitLab Docs) plus the author's prior knowledge of the space. Licenses, acquisitions and product packaging change quickly; verify any cell marked *(verify)* before depending on it.

---

## 0. Executive summary

1. **The authorization field is not a set of competing products called "RBAC", "ABAC", "ReBAC" and "PBAC".** They are four dimensions of one design: how subjects are grouped (RBAC), what context is evaluated (ABAC), how relationships are traversed (ReBAC), and whether decisions are expressed and managed as policy (PBAC). Every serious engine mixes at least three of them.
2. **The open-source authorization space has four clusters:** Zanzibar-style relationship engines (OpenFGA, SpiceDB, Ory Keto, Permify), policy engines (Cerbos, OPA, Cedar, Oso), embedded libraries (Casbin, Oso, Cedar), and identity providers that grew authorization features (Keycloak, Ory, Permify's new owner FusionAuth).
3. **Permit.io is a commercial control plane, not a model.** Its open-source footprint is mainly OPAL (policy/data distribution) plus SDKs. In 2026 it markets itself as "runtime access control for the AI era" with an MCP gateway and coding-agent gateways, so it is moving into the same agent-governance space Aquifer wants to occupy.
4. **Secrets management is the most crowded and most adjacent market.** Infisical (MIT core) now ships secrets, PKI, PAM, an "Agent Vault" forward proxy and an MCP server. Doppler has MCP and agent-scoped identities. Vault/OpenBao remain the self-hosted reference. External Secrets Operator already implements multi-source secret fetching for Kubernetes with 60+ providers.
5. **Configuration/feature flags is a separate mature market:** LaunchDarkly commercially, Unleash/Flagsmith/GrowthBook/Flipt in open source, and OpenFeature as the vendor-neutral SDK standard. None of them manages secrets.
6. **Almost nobody combines config + flags + secrets + per-consumer policy + hot delivery.** The closest are Infisical (secrets + agent access), GitLab (variables + external secrets + feature flags), Azure App Configuration (config + flags + Key Vault references) and AWS AppConfig (config + flags). The union is a real gap, but it is three products wide.
7. **Aquifer's genuinely defensible wedge is source-neutral brokerage with policy**, not storing secrets and not feature flags: be the one policy/audit/delivery point in front of the vaults a team already runs. That is the difference between "another vault" and "the broker in front of them".
8. **The agent angle is no longer differentiated by itself.** Every secret manager now has an MCP story. What is still less common is giving agents capabilities instead of raw secret values, and letting them propose changes under the same policy engine as humans.
9. **GitHub is a CI control plane, not a runtime config hub.** It has org/repo/environment secrets with required reviewers, variables, OIDC, rulesets and CODEOWNERS. GitLab goes further with protected/masked variables, environment scopes, external secrets and native feature flags (Unleash-backed). Forgejo/Gitea and Bitbucket are lighter.
10. **If Aquifer is only a multi-source secret fetcher, ESO and Infisical syncs already cover it. If it is only flags, Unleash covers it. If it is only policy, Cerbos/OpenFGA cover it.** The category only exists if the union removes real operational burden: one identity, one policy, one audit trail, one delivery semantics for secrets and config, across many sources and all three consumer types.

---

## 1. The four layers behind the idea

Most products in this space own one or two layers. Aquifer's thesis is owning policy and delivery across data sources.

| Layer | Question | Typical technology | Aquifer's intended role |
|---|---|---|---|
| Identity | Who is asking? | OIDC, Keycloak, mTLS, SPIFFE, AppRole, GitHub OIDC | One consumer identity for human, service and agent |
| Policy | May they? | OpenFGA, Cerbos, OPA, Cedar, Permit.io | Per-secret, per-config, per-consumer decision |
| Data | What is the value? | Vault/OpenBao, Infisical, Bitwarden, SOPS, `.env` | Adapters over existing sources |
| Delivery | How and when? | LaunchDarkly, Unleash, External Secrets, SDKs | Targeting, rollout, hot reload, kill switch |
| Audit | What happened? | Each product's own log | One trail across all sources and consumers |

The most useful insight from the landscape: **the authorization market is about the policy layer, the secrets market is about the data layer, and the feature-flag market is about the delivery layer.** Aquifer is trying to be a control plane across all three. That is exactly why the differentiation has to be argued carefully.

---

## 2. Access-control models: RBAC, ABAC, ReBAC, PBAC

### 2.1 The textbook definitions

- **ACL (Access Control List):** a per-object list of who may do what. Simple, but no hierarchy and no reuse.
- **RBAC (Role-Based Access Control):** subjects are assigned roles, roles carry permissions. Includes role hierarchies and sessions (the RBAC96 family, RBAC0–RBAC3; NIST INCITS 359). The question is "which role does the subject have?".
- **ABAC (Attribute-Based Access Control):** the decision evaluates attributes of the subject, resource, action and environment (department, clearance, owner, tenant, time, IP, device posture, risk). The question is "do the attributes satisfy the rule?".
- **ReBAC (Relationship-Based Access Control):** the decision is derived from relationships between subjects and objects and between objects themselves ("Alice is editor of folder F; F is parent of document D; therefore Alice may edit D"). The Google Zanzibar paper is the canonical design.
- **PBAC (Policy-Based Access Control):** decisions are expressed as policies managed centrally, outside application code. It is an architecture more than a data model; ABAC and ReBAC engines are both often "policy-based".
- **Others worth knowing:** MAC (mandatory labels, Bell–LaPadula/Biba), DAC (owner grants), capability-based (a signed token grants access), HABAC (history-based), UCON (usage control), OrBAC (organization-based), risk-adaptive access control.

### 2.2 What the labels hide

These are not alternatives to each other. They answer different questions:

| Model | Unit of decision | Example | Strength | Typical failure |
|---|---|---|---|---|
| ACL | object + subject | file owner list | trivial to reason about | does not scale, no hierarchy |
| RBAC | role | `editor` can edit documents | understandable and auditable | role explosion in multi-tenant or per-resource systems |
| ABAC | attributes | clearance ≥ classification AND IP in corp range | contextual and fine-grained | attribute quality and trust, policy sprawl |
| ReBAC | relationship | editor of folder can view its documents | sharing, hierarchy, ownership, tenancy | graph modeling and consistency |
| PBAC | policy | CEL/Rego over an input document | flexible, central, testable | needs good data, can become a programming language |
| MAC | label | `top_secret` vs `secret` | mandatory containment | rigid, hard to operationalize |
| Capability | token | signed `read:key/foo` until 22:00 | decentralized, short-lived | revocation and custody |

Modern engines deliberately compose them:

- **OpenFGA** is a ReBAC graph with a DSL, plus conditions and contextual tuples for ABAC-style context (its docs explicitly describe RBAC as a subset and ABAC as partly covered by conditions).
- **Cerbos** is policy-based (YAML resource/principal policies with CEL conditions) over roles and attributes.
- **OPA** is general policy over arbitrary JSON, so it can express any of the models.
- **Casbin** is model-driven: swap the model file and it does ACL, RBAC, ABAC, ReBAC or PBAC.
- **Keycloak** is identity-first: roles and groups, plus authorization services with resources, scopes and policy types (role, user, client, time, aggregate).

**Verdict for Aquifer:** do not build a new model taxonomy or a new policy language. Pick a PDP that already composes the models you need, and spend the innovation budget on the delivery and federation semantics.

### 2.3 The XACML-to-AuthZEN lineage

The old standard vocabulary is worth keeping because it describes the pieces accurately:

- **PEP** (policy enforcement point): the caller that asks and enforces.
- **PDP** (policy decision point): evaluates and answers.
- **PIP** (policy information point): supplies attributes.
- **PAP** (policy administration point): authoring and versioning.
- **PRP** (policy retrieval point): distribution.

XACML was the XML-era standard that defined these roles. **AuthZEN** (OpenID Foundation) is the modern interop effort for the same PDP API contract; Cerbos already describes itself as AuthZEN-compliant. Aquifer should expose an AuthZEN-shaped decision API and an OpenFeature-shaped flag API rather than inventing parallel standards for those.

### 2.4 Zanzibar, in one paragraph

Google's Zanzibar stores relation tuples of the form `object#relation@subject` (for example `doc:42#viewer@user:alice`, or `doc:42#parent@folder:7`). A schema (namespace configuration) defines which relations exist and how they compose (`viewer = direct or editor or viewer from parent`). The server answers `Check` (may this subject do this?), `Expand` (who has it?) and `Read` (list tuples). The hard problems are consistency (the "new enemy problem": a stale read after a revoke), scale (Leopard indexing), and change propagation (watch APIs, zookies/consistency tokens). OpenFGA, SpiceDB, Keto and Permify are all implementations of this shape.

---

## 3. Authorization alternatives

### 3.1 Open-source engines and libraries

| Project | Primary model | Shape | Policy language | Storage | License | Best fit |
|---|---|---|---|---|---|---|
| **OpenFGA** | ReBAC + conditions | Service (also Go library) | OpenFGA DSL | Postgres, MySQL, SQLite | Apache-2.0 | App-level FGA, sharing, multi-tenant SaaS |
| **SpiceDB** | ReBAC + caveats | Service | SpiceDB schema | Postgres, MySQL, CockroachDB, Spanner, MemDB | Apache-2.0 | Large-scale, consistency-sensitive authorization |
| **Ory Keto** | ReBAC | Service | OPL (Ory Permission Language) | Postgres, MySQL | Apache-2.0 | Ory stack, straightforward relation checks |
| **Permify** | ReBAC/RBAC/ABAC | Service | Permify schema | Postgres | Apache-2.0 *(verify)* | Multi-tenant FGA; now a FusionAuth company |
| **Casbin** | Any (model-driven) | Embedded library | `model.conf` + policy file | File or DB adapters | Apache-2.0 | Polyglot embedding, small services, homelab |
| **Cerbos** | RBAC/ABAC/PBAC | Stateless PDP | YAML + CEL | None (policies from disk or Hub) | Apache-2.0 | Service authorization, query plans, GitOps |
| **OPA** | PBAC/ABAC | PDP daemon or library | Rego | Bundles + external data | Apache-2.0 | Infrastructure policy, admission, Envoy, Terraform |
| **Cedar** | PBAC/ABAC | Library or agent | Cedar | Entity store | Apache-2.0 | Formally analyzable app authz; AWS Verified Permissions |
| **Oso** | PBAC | Embedded library | Polar | Your application data | Apache-2.0 | App authz inside the process |
| **Topaz** | ReBAC + policy | Service | OPA/Rego + directory | Embedded | Apache-2.0 *(verify)* | OPA decision engine with a Zanzibar-style directory |
| **Keycloak AuthZ** | RBAC/ABAC/UMA | Identity provider | UI-configured policies | Keycloak DB | Apache-2.0 | Homelab/enterprise SSO plus simple permissions |
| **OPAL** | Policy distribution | Control plane | n/a | n/a | Apache-2.0 | Pushing policy and data to OPA/PDPs at runtime |

Also relevant: **Ory** (Kratos identity + Keto permissions + Oathkeeper proxy), **AuthZEN** (the interop standard, not an engine), and the newer **cedar-agent** (a local Cedar PDP).

### 3.2 Commercial control planes and hosted services

| Product | Category | Models | Notes |
|---|---|---|---|
| **Permit.io** | Authorization control plane | RBAC, ABAC, ReBAC, PBAC | UI, PDP ("Nexus"), SDKs, audit; OSS OPAL; now MCP/agent gateways |
| **Authzed** | Hosted SpiceDB | ReBAC | Managed Zanzibar-style service |
| **Okta FGA** | Hosted FGA | ReBAC | Formerly Auth0 FGA |
| **WorkOS FGA** | Hosted FGA | ReBAC | Fits WorkOS's enterprise auth suite |
| **Stytch** | Auth platform | RBAC | B2B auth plus permissions |
| **Descope** | Auth platform | RBAC/ReBAC | Flows, SSO, authorization features |
| **Oso Cloud** | Hosted authz | PBAC | Commercial counterpart of the Oso library |
| **Cerbos Hub** | Control plane | RBAC/ABAC | Policy authoring, testing, distribution, audit for Cerbos PDPs |
| **Styra DAS** | OPA control plane | PBAC | Policy-as-code management for OPA |
| **AWS Verified Permissions** | Authorization service | ABAC/PBAC | Cedar-based |
| **Axiomatics, NextLabs, PlainID, PingAuthorize** | Enterprise ABAC/PBAC | XACML-ish | Large-enterprise and regulated environments |
| **Keycloak, Auth0, Entra ID, FusionAuth** | Identity-first | RBAC, groups, app roles | Authentication plus coarse authorization, not app FGA |

### 3.3 Permit.io in detail

- **What it is:** a commercial SaaS control plane and PDP for application permissions, with a UI for authoring, audit logs, SDKs, and a policy engine. It advertises support for RBAC, ABAC, ReBAC and PBAC.
- **What is open source:** OPAL (Open Policy Administration Layer), which distributes policy and data to OPA-style PDPs, plus SDKs and examples. The core product is proprietary.
- **What is not different:** the models. Permit does not invent a new one; the value is packaging, UI and time-to-market.
- **The 2026 twist:** its homepage now leads with "Runtime Access Control for the AI Era" and sells an MCP Gateway, a Coding Agents Gateway, Software Factory Security and AI Access Control. So Permit is now a competitor in the **agent governance** layer, which Aquifer also targets.
- **Implication for Aquifer:** do not position against Permit on "we do RBAC/ABAC/ReBAC better". Position on the data-delivery layer Permit does not own (secrets/config across sources) and on being open/self-hostable.

### 3.4 Which authorization should Aquifer use?

Recommended shape:

1. **Do not write a policy language.** For an MVP, embed **Casbin** (multi-language, simple, no service to run) or run **Cerbos** as a stateless PDP (YAML policies, CEL conditions, query plans, AuthZEN API).
2. **If relationships dominate** (org → project → environment → secret path, sharing, ownership), use **OpenFGA**. Its tuple model maps naturally to hierarchical secret namespaces and per-secret grants.
3. **Expose a standard decision API** (AuthZEN) and a standard flag API (OpenFeature). That keeps the PDP replaceable, which matters because this market moves fast.
4. **Use Keycloak/Ory for human identity** and OIDC/mTLS/SPIFFE for workloads; do not build an IdP.
5. **Model the decision input explicitly:** consumer (human/service/agent), secret/config path, environment, action (read/write/propose/approve), IP/CIDR, workload identity, time window, and whether the value will be returned or brokered. That input document is more valuable than the policy syntax.

---

## 4. Configuration and feature flags

### 4.1 Categories

- **Static configuration:** environment-scoped key/values (URLs, timeouts, limits).
- **Dynamic configuration / remote config:** values changed at runtime.
- **Feature flag:** boolean or variant with targeting.
- **Gradual rollout:** percentage or ring-based exposure.
- **Experiment:** a flag plus statistical analysis.
- **Kill switch:** the emergency off switch.
- **Targeting/segments:** rules over user or request attributes.

The evaluation pipeline is always: **context → targeting rules → variant/value → SDK → update channel (streaming, SSE, polling) → audit**. The hard parts are flag debt, evaluation consistency, percentage bucketing stability, offline evaluation, approvals and audit.

### 4.2 Feature-flag and config landscape

| Product | Model | Deployment | Notes |
|---|---|---|---|
| **LaunchDarkly** | Commercial | SaaS | The category creator: targeting, experiments, edge, approvals, audit |
| **Unleash** | OSS core | Self-host or cloud | Strategies, constraints, variants, gradual rollout, Edge, enterprise RBAC/SSO |
| **Flagsmith** | OSS core | Self-host or cloud | Flags plus remote config, segments, identity overrides |
| **GrowthBook** | OSS | Self-host or cloud | Flags plus experimentation, warehouse-native statistics |
| **Flipt** | OSS | Self-host | Declarative/GitOps flags, OpenFeature provider, edge-ready |
| **Flagr** | OSS | Self-host | Go service, tags, evaluation contexts, A/B testing |
| **GO Feature Flag** | OSS | Self-host | File-based config, OpenFeature-native, relay proxy |
| **OpenFeature** | Standard | Library/SDK | CNCF vendor-neutral API, providers and hooks; not a backend |
| **ConfigCat** | Commercial | SaaS | Simple config and flags, many SDKs |
| **Split (Harness)** | Commercial | SaaS | Experimentation and release management |
| **Statsig** | Commercial | SaaS | Gates, experiments, analytics |
| **PostHog** | OSS core | Self-host or cloud | Product analytics plus feature flags |
| **Optimizely** | Commercial | SaaS | Experimentation and feature management |
| **AWS AppConfig** | Cloud service | AWS | Config + feature flags + validators + deployment strategies |
| **Azure App Configuration** | Cloud service | Azure | Config + feature flags + Key Vault references |
| **Firebase Remote Config** | Cloud service | Google | Mobile remote config |
| **Consul / etcd / Apollo / Nacos / Spring Cloud Config** | Config stores | Self-host | KV, watch, service discovery; no flag semantics |

**OpenFeature** is the most important standard here: it lets an application keep one SDK while switching flag backends. Aquifer should probably *be an OpenFeature provider* rather than define its own flag SDK surface.

### 4.3 Config stores vs flag services

Consul, etcd, Apollo and Nacos are generic KV/config distribution systems with watch semantics and ACLs. They are used for infrastructure configuration, not for product targeting. AWS AppConfig and Azure App Configuration are the managed middle ground: they add validation, deployment strategies, feature flags and (in Azure's case) references to Key Vault.

**Where Aquifer can fit:** a config/secret delivery plane with targeting and rollout semantics sits between a generic KV store and a product flag service. That is a real but narrow position.

---

## 5. Secrets management

### 5.1 The lifecycle, and why it is four markets

Create → store → distribute → consume → rotate → revoke → audit.

- **Storage/encryption:** Vault, OpenBao, cloud KMS, Infisical.
- **Delivery/injection:** External Secrets Operator, Secrets Store CSI, sidecars, SDKs, Aquifer.
- **Lifecycle/rotation/dynamic secrets:** Vault, Infisical, Doppler, cloud secret managers.
- **Brokerage over sources:** External Secrets Operator, 1Password Connect, Aquifer.

Most products do storage plus some delivery. Very few do brokerage across sources with consumer-level policy.

### 5.2 Landscape

| Product | Type | Deployment / license | Notes |
|---|---|---|---|
| **HashiCorp Vault** | Secrets platform | Self-host/managed; BUSL-1.1 since 2023 | KV, dynamic secrets, PKI, transit, auth methods, path policies, leases, audit |
| **OpenBao** | Vault fork | Self-host; MPL-2.0; Linux Foundation/OpenSSF | The open Vault replacement; same concepts, 2.x in 2026 |
| **Infisical** | Secrets platform | SaaS or self-host; MIT core | Secrets, PKI, PAM, Agent Vault, syncs, MCP server, RBAC/ABAC |
| **Doppler** | Secrets SaaS | SaaS or on-prem; proprietary | Environments/configs, service tokens, dynamic secrets, MCP, agent identities |
| **1Password / Bitwarden Secrets Manager** | Machine secrets from a password manager | Proprietary | Developer-facing machine identities on top of human vaults |
| **SOPS** | File encryption | Local/CI; MPL-2.0; CNCF sandbox | Encrypts values in YAML/JSON/ENV while keeping structure; age/PGP/KMS |
| **External Secrets Operator** | Kubernetes sync | Self-host; Apache-2.0 | 60+ providers including Vault, OpenBao, Infisical, Doppler, Bitwarden, 1Password, GitHub Actions, GitLab variables |
| **Secrets Store CSI Driver** | Kubernetes mount | Self-host; Apache-2.0 | Mounts external secrets as volumes |
| **AWS Secrets Manager / SSM Parameter Store** | Cloud | AWS; proprietary | Rotation, hierarchy, IAM |
| **GCP Secret Manager** | Cloud | GCP; proprietary | Versions, IAM |
| **Azure Key Vault** | Cloud | Azure; proprietary | Secrets, keys, certificates |
| **CyberArk Conjur, Akeyless, Delinea, Keeper, Passbolt** | Enterprise secrets/PAM | Commercial/self-host | Enterprise and regulated use |
| **Pulumi ESC** | Config + secrets environments | Pulumi service | OIDC-based, environment model |
| **Vaultwarden / Bitwarden** | Password manager | Self-host; copyleft server | Human source of truth; machine APIs are limited |
| **Kubernetes Secrets** | K8s object | Built-in | Base64, not encrypted by default; needs etcd encryption |

### 5.3 Vault and OpenBao: the reference and its open fork

Vault's model is worth copying conceptually:

- **Secret engines** (KV, database, PKI, transit, SSH, Kubernetes).
- **Auth methods** (token, AppRole, Kubernetes, OIDC, AWS IAM, LDAP, mTLS).
- **Policies** as path + capabilities (`read`, `create`, `update`, `delete`, `list`, `sudo`).
- **Leases** with TTL and revocation.
- **Audit devices** that log every request (with values hashed or omitted depending on the device).
- **Seal/unseal** and auto-unseal via KMS.

OpenBao is the same architecture under MPL-2.0 after HashiCorp moved Vault to BUSL in 2023. For a homelab or a self-hosted team, OpenBao is the natural "real vault" backend that Aquifer should support as a source rather than reimplementing.

### 5.4 Infisical: the closest direct competitor

From its own docs: MIT-licensed core, self-hostable, four products (Secrets Management, Agent Vault, Certificate Management, Privileged Access), RBAC/ABAC with custom roles and temporary grants, SSO/SCIM, audit log streaming, outbound secret syncs, an MCP server, and agent-focused credential brokering. It is explicitly *not* a consumer password manager or an end-user auth provider.

That is very close to Aquifer's "one vault for humans, services and agents", minus (a) source federation over third-party vaults and (b) feature-flag/config delivery semantics. Anti-differentiators matter: Infisical is already mature, SOC 2/HIPAA-attested, and has a large integration surface.

### 5.5 Doppler: the closest SaaS-adjacent competitor

Doppler is a proprietary secrets SaaS with environments and configs, service tokens, dynamic secrets, an MCP server, OIDC-scoped service accounts per agent, and no per-agent pricing. It is simpler to adopt than Vault and more polished than most OSS. It is not a policy engine for arbitrary resources and does not do feature flags.

### 5.6 SOPS + External Secrets Operator: the GitOps pattern

- **SOPS** encrypts values inside YAML/JSON/ENV, so the file stays reviewable in Git. It is not a runtime service, has no per-read audit and no policy beyond who holds the decryption identity.
- **External Secrets Operator** is the Kubernetes reconciliation loop: `SecretStore` (how to authenticate) + `ExternalSecret` (what to fetch) → Kubernetes `Secret`. It already has providers for essentially every vault Aquifer wants to adapt, including GitHub Actions and GitLab variables.

**This is the most important prior art for Aquifer's source-adapter idea.** ESO proves the adapters are feasible and that "one interface over many vaults" is useful. Its limits are also instructive: Kubernetes-only, no end-user-facing policy (only K8s RBAC and the provider credentials), no hot reload outside the cluster, no config/flag semantics, no MCP.

### 5.7 Password managers as sources

Bitwarden/Vaultwarden, 1Password and Dashlane are where many humans already keep the truth. Reading from them is attractive for adoption ("we do not ask you to migrate"), but:

- Their APIs are designed for clients, not high-volume machine delivery.
- Item schemas are human-oriented; mapping fields to config keys is messy.
- Rate limits, no push notifications (mostly polling), and breaking changes are real.
- The secret value must be decrypted somewhere; that somewhere becomes a high-value target.

Bitwarden Secrets Manager and 1Password's developer products exist precisely because the main vault APIs are a poor machine interface. Aquifer should treat these as **read-only source adapters** and be explicit about the trust boundary.

### 5.8 Security architecture notes for Aquifer

- **Short-lived credentials for consumers**: OIDC-issued tokens, mTLS/SPIFFE for workloads, AppRole-like bootstrap only where necessary.
- **Return references, not values, to agents** where possible: a proxy/broker injects the secret at the network boundary, or issues a short-lived capability. Infisical's Agent Vault and Doppler's agent identities are strong prior art; an MCP server that dumps raw secrets into an LLM context is an anti-pattern.
- **Audit metadata without values**, with redaction and hashing.
- **Caching, offline mode and break-glass**: a secrets hub is on the critical path; if it is down, deployments die.
- **E2E encryption vs server-side decryption**: SOPS-style lets the server stay blind; Vault-style requires the server to see plaintext at delivery. Aquifer must pick a threat model per source.
- **Policy tests, negative tests and property-based tests**: one leak ends trust.
- **Hot reload is runtime-dependent**: environment variables cannot change in a running process; you need SDK callbacks, file watches, a sidecar, or a supervised restart. Be honest about that in the README.

---

## 6. Who has config + flags + secrets?

Legend: ● native, ◐ partial/adjacent, ○ absent.

| Product | Secrets | Config | Feature flags | Per-consumer policy | Hot delivery | Multi-source | Agent/MCP |
|---|---|---|---|---|---|---|---|
| **Aquifer (planned)** | ◐ brokers | ● intended | ● intended | ● intended | ● intended | ● intended | ● intended |
| **Infisical** | ● | ◐ KV-style | ○ | ● RBAC/ABAC | ◐ SDK/sync | ◐ syncs out, not broker | ● Agent Vault, MCP |
| **Doppler** | ● | ● configs | ○ | ◐ project/role | ◐ SDK | ○ | ● MCP, agent identities |
| **Vault / OpenBao** | ● | ◐ KV | ○ | ● path policies | ◐ agent/leases | ◐ several engines | ○ native |
| **SOPS + ESO** | ● file | ◐ | ○ | ○ K8s RBAC only | ◐ reconcile | ● ESO providers | ○ |
| **LaunchDarkly** | ○ | ● | ● | ◐ targeting | ● streaming | ○ | ◐ AI config tools |
| **Unleash** | ○ | ● | ● | ◐ strategies/RBAC | ● SDK/Edge | ○ | ◐ |
| **Flagsmith** | ○ | ● | ● | ◐ segments | ● SDK | ○ | ○ |
| **Permit.io** | ○ | ○ | ○ | ● all models | ● PDP | ○ | ● MCP/agent gateways |
| **OpenFGA / Cerbos** | ○ | ○ | ○ | ● | ● PDP | ○ | ◐ |
| **Keycloak** | ○ | ○ | ○ | ◐ roles/UMA | ◐ | ○ | ○ |
| **GitHub** | ● Actions secrets | ● variables | ○ | ◐ environments | ○ (CI only) | ○ | ◐ Copilot/agents |
| **GitLab** | ● variables + external secrets | ● variables | ● Unleash-backed | ◐ protected environments | ○ (CI only) | ◐ external secrets | ◐ Duo |
| **Azure App Configuration** | ◐ Key Vault refs | ● | ● | ◐ RBAC | ● | ◐ | ○ |
| **AWS AppConfig** | ◐ Secrets Manager integration | ● | ● | ◐ IAM | ● | ◐ | ○ |
| **Pulumi ESC** | ● | ● | ○ | ◐ | ◐ | ◐ | ○ |

**Reading the matrix:** the empty columns are not accidents. Secrets are sold to security teams, flags to product teams, and policy to platform teams. Combining them means combining three buyers. That is Aquifer's opportunity and its biggest go-to-market risk.

---

## 7. GitHub and its alternatives

### 7.1 What GitHub actually provides

Verified from GitHub Docs:

- **Actions secrets** at organization, repository and environment scope.
- Secrets are encrypted client-side with **libsodium sealed boxes** before reaching GitHub.
- **Environment secrets** can require reviewers; a job cannot access them until approval.
- **Variables** (non-secret config) at the same scopes.
- **Automatic redaction** of secret values in logs (not guaranteed once transformed).
- Organization secret access policies (all repos, private repos, selected repos).
- Adjacent primitives: OIDC federation to clouds, Dependabot secrets, Codespaces secrets, repository rulesets, branch protection, CODEOWNERS, required workflows.

GitHub is a **CI/CD control plane with secrets attached**, not a runtime delivery system. It is excellent as an identity provider for CI (OIDC) and as a source of config-as-code, but it has no feature flags, no per-request policy engine, and no runtime hot reload.

### 7.2 GitLab

Verified from GitLab Docs:

- **CI/CD variables** at instance, group and project level, with environment scope (Premium/Ultimate for group-level scoping), masked/hidden visibility, protected-branch restriction, file-type variables, variable expansion, and a documented precedence order.
- Limits: 8,000 variables per project, 1,000 per group on GitLab.com (30,000 self-managed), 128 KiB values, 1 MiB file variables.
- **External secrets** integration and a native **GitLab Secrets Manager**.
- **Feature flags** as a first-class GitLab feature (historically Unleash-backed).
- Protected environments, approvals, compliance frameworks.

GitLab is the closest thing to a "config + secrets + flags" platform among the forges, but all of it is still pipeline-scoped, not runtime delivery.

### 7.3 Forgejo, Gitea, Bitbucket

- **Forgejo** (Codeberg's copyleft fork of Gitea) and **Gitea** are lightweight self-hosted forges with Forgejo/Gitea Actions, repository/organization secrets and variables. They are attractive for homelabs; they are not config hubs.
- **Bitbucket** has secured repository/workspace/deployment variables and OIDC-style integrations in Pipelines.
- **Codeberg** is a Forgejo-based host; **SourceHut** is a different, mail-centric model.

### 7.4 Comparison

| Capability | GitHub | GitLab | Forgejo/Gitea | Bitbucket |
|---|---|---|---|---|
| Secret scopes | org, repo, environment | instance, group, project, environment | org, repo | workspace, repo, deployment |
| Non-secret variables | yes | yes | yes | yes |
| Masking/redaction | automatic | masked/hidden | basic | secured |
| Protection | environments with reviewers | protected branches/environments | branch protection | deployment environments |
| External secret broker | no (OIDC instead) | yes (external secrets, Secrets Manager) | no | OIDC integrations |
| Native feature flags | no | yes (Unleash-backed) | no | no |
| Policy as code | CODEOWNERS, rulesets | approvals, compliance frameworks | basic | branching model |
| Self-hostable | GitHub Enterprise Server | yes (CE/EE) | yes | Data Center |

### 7.5 GitHub as a source and consumer for Aquifer

- **Source adapter:** GitHub Actions secrets/variables, environment config, repository metadata.
- **Consumer:** CI jobs authenticate to Aquifer via GitHub OIDC, then fetch only what the job's policy allows. This is better than copying the same secret into every repository.
- **Policy input:** repository, workflow, environment, ref and actor are useful attributes for ABAC ("only the deploy workflow on `main` may read prod DB credentials").

### 7.6 "GitHub alternatives" in the other sense

If the question means "what are the alternatives to the products, as found on GitHub?", the answer is the open-source tables above: OpenFGA/SpiceDB/Keto/Permify (ReBAC), Cerbos/OPA/Cedar/Oso/Casbin (policy), Unleash/Flagsmith/GrowthBook/Flipt/Flagr (flags), OpenBao/SOPS/ESO/Infisical (secrets). GitHub is a forge, not a feature category; almost every project named here is hosted there.

---

## 8. Differentiating Aquifer

### 8.1 What is already commoditized

- Storing secrets encrypted at rest.
- A feature-flag SDK and targeting UI.
- RBAC/ABAC/ReBAC policy evaluation.
- An MCP server for reading secrets.
- Sync integrations to GitHub, Kubernetes, Vercel and clouds.
- Audit logs.

Any of these alone is table stakes. Building them all from scratch is a multi-year effort with well-funded competitors.

### 8.2 What is genuinely different (ranked by strength)

1. **Source-neutral brokerage with policy.** Be the single policy/audit/delivery point in front of Bitwarden, 1Password, Vault/OpenBao, SOPS, `.env` and cloud secret managers. No mainstream product does this for all consumer types; ESO does it only inside Kubernetes and without end-user policy. This is the strongest wedge because it does not require the user to migrate their source of truth.
2. **Unified delivery semantics for secrets and config.** The same targeting, staged rollout, kill switch, hot reload and audit for a database password and a timeout value. LaunchDarkly does config, Vault does secrets, nobody does both with one policy. Strong, but it doubles the product surface.
3. **One identity/policy/audit for human, service and agent.** A compelling narrative and a real operational simplification, but hard to prove and already claimed by Infisical, Doppler and Permit.
4. **Agent-native capability brokering.** Give the agent a *tool* that uses the secret (proxy, short-lived token, scoped session) rather than the secret value, with propose-under-policy for changes. Good wedge, crowded fast.
5. **Federation between Aquifer instances.** A homelab instance as a source for an edge instance, or an Aquifer in front of another Aquifer. Interesting for the homelab/edge story, but a protocol bet with a two-sided adoption problem.
6. **Homelab-first self-hosted UX.** Genuinely underserved and a good starting community, but low willingness to pay and a support burden.

### 8.3 Competitor matrix (qualitative)

| Competitor | Where it beats Aquifer today | Where Aquifer could differ |
|---|---|---|
| **Infisical** | Mature secrets, PKI, PAM, Agent Vault, syncs, MCP, compliance | Federation over third-party vaults; config/flag delivery semantics |
| **Doppler** | SaaS polish, dynamic secrets, MCP, agent identities | Self-hosted openness; policy over external sources; flags |
| **Vault/OpenBao** | The deepest secrets engine, leases, dynamic credentials, audit | Simplicity; multi-source; config/flags; consumer-facing UX |
| **SOPS + ESO** | GitOps simplicity; massive provider list | Not K8s-only; per-consumer policy; hot reload; agents |
| **LaunchDarkly/Unleash** | Best-in-class flag delivery, targeting, experiments | Secrets; per-consumer secret policy; source federation |
| **Permit.io** | AuthZ UI, PDP, all models, MCP/agent gateways | Secret/config data plane; open-source posture; not a policy-only product |
| **OpenFGA/Cerbos** | Proven policy engines | Use them instead of competing; wrap them |
| **Bitwarden/1Password** | The human source of truth | Be the machine/agent delivery layer on top, not a replacement UI |
| **GitHub/GitLab** | Ubiquitous CI identity and variables/secrets | Runtime delivery; cross-source policy; agent access outside CI |

### 8.4 Positioning statements

- **"The delivery plane for secrets and config, across the vaults you already use."**
- **"One policy, many vaults, every consumer."**
- **"Not another vault. The broker in front of them."**

The first is the clearest. The second is the shortest. The third is the most differentiating but requires the product to actually be a broker, not a vault.

### 8.5 Risks and hard questions

1. **Three products in one.** Flags, secrets and policy each have their own buyer, UX and competitors. Which one is the wedge?
2. **Trust and blast radius.** A broker sees plaintext from many sources. It is a bigger target than any single vault. Threat model and crypto design must be first-class.
3. **Source APIs are brittle.** Bitwarden/Vaultwarden, 1Password and Dashlane are not machine-delivery APIs. Expect rate limits and schema churn.
4. **The "own protocol" bet.** A new protocol needs SDKs in many languages. Prefer HTTP/JSON + OpenAPI + gRPC, MCP for agents, OpenFeature for flags, AuthZEN for policy. Define a *data model*, not a wire protocol, until you must.
5. **Hot reload is not universal.** Env vars cannot change in-process. Be explicit about SDK/file/sidecar/restart modes.
6. **Availability.** If Aquifer is down, consumers must still run. Cache, offline leases, break-glass.
7. **Agent security is crowded.** Infisical, Doppler, Permit, 1Password, Vault and every startup are shipping MCP. "MCP server" is not a differentiator in 2026.
8. **Homelab vs team.** Homelab users are great for feedback and terrible for revenue. Decide early whether this is OSS infrastructure with a hosted/team tier.
9. **Policy correctness.** A single bypass (cached value, debug endpoint, log line) destroys the value proposition.
10. **Scope of "source of truth".** If Aquifer also stores secrets ("Aquifer itself" as a source), it becomes a vault and inherits Vault's entire burden. Consider making the built-in store deliberately minimal (or delegating to OpenBao) in v1.

### 8.6 Recommended MVP

**In:**

- A read-only broker with a CLI and a sidecar (plus a minimal MCP server).
- Three sources: `.env`/SOPS, Bitwarden/Vaultwarden, and OpenBao/Vault (1Password later).
- One policy engine (Casbin embedded, or Cerbos if a service is acceptable) with RBAC plus attributes: consumer type, path, action, IP/CIDR, workload identity.
- One audit trail (who, what path, allow/deny, which source, which consumer instance) with no secret values.
- A "config bundle" endpoint: fetch all allowed config for a consumer in one call.
- Hot reload via file/SDK callback, not env-var mutation.
- A source adapter interface and a conformance test suite for adapters.

**Out (for v1):** feature-flag experiments, a web UI, mobile app, secret storage engine, PKI, PAM, federation protocol, a new policy language, and a large SDK matrix.

**Then:** add OpenFeature as the flag interface, a minimal targeting/rollout layer for non-secret config, approvals for writes, and only then federation.

### 8.7 What would falsify the idea

- Users say "I already use Infisical/Doppler and it is good enough" (the broker value is not felt).
- Teams keep sources in exactly one vault, so multi-source is a homelab-only need.
- The policy layer is too complex to configure, so everyone uses "admin token".
- Agents turn out to need capabilities, not secret values, and existing proxies solve it.
- Maintenance of source adapters consumes all the engineering time.

### 8.8 Category naming

The honest category is **secrets and configuration delivery**, with a sub-category of **policy-aware secret brokerage**. "Vault" is taken and misleading. "Config hub" undersells the secrets. "Agent vault" is crowded. "Delivery plane" is accurate and differentiates from storage.

---

## 9. Open questions for the next session

1. Primary consumer for v1: homelab human, service, or agent?
2. Is Aquifer a product or a protocol? If protocol, what is the minimal data model?
3. Does Aquifer ever store secret values, or only broker them?
4. Which source adapter first, and what is the test corpus?
5. Is policy per path, per secret, per consumer, or per (consumer, path, action)?
6. Does the agent get values or capabilities (proxy/tool) in v1?
7. What is the update channel: SSE, gRPC stream, long poll, file watch?
8. What is the offline/failure mode?
9. What is the license and business model (OSS core + hosted control plane, open-core, or pure OSS)?
10. Which existing project do we build on rather than reinvent: OpenBao for storage, Cerbos/OpenFGA for policy, OpenFeature for flags, ESO provider code for adapters?

---

## 10. Sources consulted

Fetched directly during this research (official docs):

- OpenFGA documentation: `https://openfga.dev/docs` and `https://openfga.dev/docs/authorization-concepts.md`
- Cerbos documentation: `https://docs.cerbos.dev/cerbos/latest/index.html`
- Casbin documentation: `https://casbin.org/docs/overview`
- External Secrets Operator: `https://external-secrets.io/latest/introduction/overview/`
- OpenBao: `https://openbao.org/docs/what-is-openbao/`
- Infisical: `https://infisical.com`
- Unleash: `https://www.getunleash.io`
- Doppler: `https://www.doppler.com`
- SOPS: `https://getsops.io`
- OpenFeature: `https://openfeature.dev`
- Permify: `https://permify.co`
- Permit.io: `https://www.permit.io` and `https://www.permit.io/open-source`
- GitHub Docs, Actions secrets: `https://docs.github.com/en/actions/concepts/security/secrets`
- GitLab Docs, CI/CD variables: `https://docs.gitlab.com/ci/variables/`

Not fetched but relied on from prior knowledge (verify before citing publicly): SpiceDB/Authzed specifics, Ory Keto, OPA, Cedar, Keycloak Authorization Services, LaunchDarkly, Flagsmith, GrowthBook, Flipt, Vault licensing history, and the Zanzibar paper details.
