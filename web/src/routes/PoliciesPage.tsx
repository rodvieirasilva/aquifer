import { Scale } from 'lucide-react';
import { useState } from 'react';
import { Badge, Card, CodeBlock, Field, PageHeader } from '../components/ui';
import { ResourceListPage } from '../components/ResourceListPage';
import { post } from '../lib/api';
import type { Decision } from '../lib/types';
import { useUrlState } from '../lib/url-state';

export function PoliciesPage() {
  const [search, setSearch] = useUrlState(['consumer', 'action', 'path', 'source']);
  const consumer = search.consumer ?? '';
  const action = search.action ?? 'read';
  const path = search.path ?? '';
  const source = search.source ?? '';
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

      <Card title="Decision tester">
        <form className="space-y-3" onSubmit={(event) => void check(event)}>
          <Field label="Consumer" hint="Empty evaluates as your own identity.">
            <input
              name="consumer"
              className="ui-input"
              placeholder="billing-api"
              value={consumer}
              onChange={(event) => setSearch({ consumer: event.target.value })}
            />
          </Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Action">
              <select
                name="action"
                className="ui-input"
                value={action}
                onChange={(event) => setSearch({ action: event.target.value })}
              >
                <option value="read">read</option>
                <option value="write">write</option>
                <option value="watch">watch</option>
              </select>
            </Field>
            <Field label="Source">
              <input
                name="source"
                className="ui-input"
                placeholder="env"
                value={source}
                onChange={(event) => setSearch({ source: event.target.value })}
              />
            </Field>
          </div>
          <Field label="Path">
            <input
              name="path"
              required
              className="ui-input font-mono"
              placeholder="apps/billing/db_password"
              value={path}
              onChange={(event) => setSearch({ path: event.target.value })}
            />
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

      <ResourceListPage
        kind="Policy"
        segment="policies"
        urlPrefix="policy"
        title="Policies"
        subtitle="Conditions on top of grants; explicit deny wins."
      />
      <ResourceListPage
        kind="Grant"
        segment="grants"
        urlPrefix="grant"
        title="Grants"
        subtitle="The RBAC baseline: consumer or role -> resource -> actions."
      />
    </div>
  );
}
