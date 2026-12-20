import { Scale } from 'lucide-react';
import { useState } from 'react';
import { Badge, Card, CodeBlock, EmptyState, Field, PageHeader } from '../components/ui';
import { ManifestForm } from '../components/ManifestForm';
import { post } from '../lib/api';
import { useResources } from '../lib/queries';
import type { Decision } from '../lib/types';

const policyTemplate = `{
  "apiVersion": "rodvieirasilva.github.io/aquifer/v1",
  "kind": "Policy",
  "metadata": { "name": "billing-prod-only", "namespace": "default" },
  "spec": {
    "effect": "permit",
    "action": ["read"],
    "resource": { "path": "apps/billing/*" },
    "conditions": [{ "type": "source_ip_cidr", "cidrs": ["10.0.0.0/8"] }],
    "enabled": true
  }
}`;

const grantTemplate = `{
  "apiVersion": "rodvieirasilva.github.io/aquifer/v1",
  "kind": "Grant",
  "metadata": { "name": "billing-read", "namespace": "default" },
  "spec": { "consumer": "billing-api", "resource": "apps/billing", "actions": ["read"] }
}`;

export function PoliciesPage() {
  const policies = useResources('Policy');
  const grants = useResources('Grant');
  const [decision, setDecision] = useState<Decision | null>(null);
  const [error, setError] = useState<string | null>(null);

  const check = async (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setError(null);
    setDecision(null);
    const data = new FormData(event.currentTarget);
    try {
      const result = await post<{ decision: Decision }>('/policy/check', {
        consumer: String(data.get('consumer') ?? '') || undefined,
        action: String(data.get('action')),
        path: String(data.get('path')),
        source: String(data.get('source') ?? '') || undefined,
      });
      setDecision(result.decision);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="space-y-6">
      <PageHeader
        title="Policies"
        subtitle="Grants give the baseline; policies add conditions. Explicit deny wins, default is deny."
      />

      <div className="grid gap-6 lg:grid-cols-2">
        <Card title="Decision tester">
          <form className="space-y-3" onSubmit={(event) => void check(event)}>
            <Field label="Consumer" hint="Empty evaluates as your own identity.">
              <input name="consumer" className="ui-input" placeholder="billing-api" />
            </Field>
            <div className="grid grid-cols-2 gap-3">
              <Field label="Action">
                <select name="action" className="ui-input" defaultValue="read">
                  <option value="read">read</option>
                  <option value="write">write</option>
                  <option value="watch">watch</option>
                </select>
              </Field>
              <Field label="Source">
                <input name="source" className="ui-input" placeholder="env" />
              </Field>
            </div>
            <Field label="Path">
              <input name="path" required className="ui-input font-mono" placeholder="apps/billing/db_password" />
            </Field>
            <button type="submit" className="ui-btn-primary">
              <Scale size={14} /> Check
            </button>
          </form>
          {error && <p className="ui-danger mt-3 text-sm">{error}</p>}
          {decision && (
            <div className="mt-3 space-y-2">
              <Badge tone={decision.allowed ? 'green' : 'red'}>
                {decision.allowed ? 'allowed' : 'denied'}
              </Badge>
              <p className="text-sm">{decision.reason}</p>
              <CodeBlock value={decision.matched} />
            </div>
          )}
        </Card>

        <div className="space-y-6">
          <ManifestForm kind="Policy" template={policyTemplate} hint="permit/deny + conditions" />
          <ManifestForm kind="Grant" template={grantTemplate} hint="RBAC baseline" />
        </div>
      </div>

      <div className="grid gap-6 lg:grid-cols-2">
        <Card title={`Policies (${policies.data?.items.length ?? 0})`}>
          {(policies.data?.items.length ?? 0) === 0 ? (
            <EmptyState title="No policies yet" />
          ) : (
            <ul className="space-y-2 text-sm">
              {policies.data?.items.map((policy) => (
                <li key={policy.name} className="flex items-center justify-between gap-2 border-b border-slate-100 py-1.5 last:border-0 dark:border-slate-800">
                  <span className="font-medium">{policy.name}</span>
                  <span className="ui-text-muted font-mono text-xs">
                    {policy.spec?.effect} · {(policy.spec?.action ?? []).join(',')}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </Card>

        <Card title={`Grants (${grants.data?.items.length ?? 0})`}>
          {(grants.data?.items.length ?? 0) === 0 ? (
            <EmptyState title="No grants yet" />
          ) : (
            <ul className="space-y-2 text-sm">
              {grants.data?.items.map((grant) => (
                <li key={grant.name} className="flex items-center justify-between gap-2 border-b border-slate-100 py-1.5 last:border-0 dark:border-slate-800">
                  <span className="font-medium">{grant.name}</span>
                  <span className="ui-text-muted font-mono text-xs">
                    {grant.spec?.consumer ?? grant.spec?.role} → {grant.spec?.resource}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </Card>
      </div>
    </div>
  );
}
