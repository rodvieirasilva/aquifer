import { useQueryClient } from '@tanstack/react-query';
import { ShieldCheck } from 'lucide-react';
import { useState } from 'react';
import { Card, EmptyState, Field, PageHeader } from '../components/ui';
import { api, post } from '../lib/api';
import { formatTimestamp } from '../lib/format';
import { useResources } from '../lib/queries';

export function ConsumersPage() {
  const consumers = useResources('Consumer');
  const queryClient = useQueryClient();
  const [error, setError] = useState<string | null>(null);
  const [token, setToken] = useState<string | null>(null);
  const [selected, setSelected] = useState('');

  const create = async (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setError(null);
    const form = event.currentTarget;
    const data = new FormData(form);
    try {
      await api('/resources/Consumer', {
        method: 'POST',
        body: JSON.stringify({
          apiVersion: 'rodvieirasilva.github.io/aquifer/v1',
          kind: 'Consumer',
          metadata: { name: String(data.get('name')), namespace: 'default' },
          spec: {
            kind: String(data.get('kind')),
            roles: String(data.get('roles') ?? '')
              .split(',')
              .map((value) => value.trim())
              .filter(Boolean),
          },
        }),
      });
      form.reset();
      await queryClient.invalidateQueries();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const issueToken = async (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setError(null);
    setToken(null);
    const data = new FormData(event.currentTarget);
    try {
      const result = await post<{ token: string }>('/auth/token', {
        consumer: selected,
        scopes: String(data.get('scopes') ?? 'read')
          .split(',')
          .map((value) => value.trim())
          .filter(Boolean),
        ttl: String(data.get('ttl') ?? '') || undefined,
        kind: 'pat',
      });
      setToken(result.token);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const items = consumers.data?.items ?? [];

  return (
    <div className="space-y-6">
      <PageHeader
        title="Consumers"
        subtitle="Humans, services and agents. One identity model, short-lived tokens."
      />

      <div className="grid gap-6 lg:grid-cols-2">
        <Card title="Create consumer">
          <form className="space-y-3" onSubmit={(event) => void create(event)}>
            <Field label="Name">
              <input name="name" required className="ui-input" placeholder="billing-api" />
            </Field>
            <Field label="Kind">
              <select name="kind" className="ui-input" defaultValue="service">
                <option value="service">service</option>
                <option value="human">human</option>
                <option value="agent">agent</option>
                <option value="peer">peer</option>
              </select>
            </Field>
            <Field label="Roles" hint="Comma separated, e.g. reader,deployer">
              <input name="roles" className="ui-input" placeholder="reader" />
            </Field>
            <button type="submit" className="ui-btn-primary">
              <ShieldCheck size={14} /> Create
            </button>
          </form>
        </Card>

        <Card title="Issue token">
          <form className="space-y-3" onSubmit={(event) => void issueToken(event)}>
            <Field label="Consumer">
              <select
                className="ui-input"
                value={selected}
                onChange={(event) => setSelected(event.target.value)}
                required
              >
                <option value="">select…</option>
                {items.map((consumer) => (
                  <option key={`${consumer.namespace}/${consumer.name}`} value={consumer.name}>
                    {consumer.namespace}/{consumer.name}
                  </option>
                ))}
              </select>
            </Field>
            <Field label="Scopes" hint="Comma separated: read, write, admin, peer:edge">
              <input name="scopes" className="ui-input" defaultValue="read" />
            </Field>
            <Field label="TTL" hint="e.g. 24h, 30d. Empty means no expiry.">
              <input name="ttl" className="ui-input" placeholder="24h" />
            </Field>
            <button type="submit" className="ui-btn-primary" disabled={!selected}>
              Issue token
            </button>
          </form>
          {token && (
            <div className="mt-3 space-y-1">
              <p className="text-xs font-medium text-amber-600 dark:text-amber-400">
                Copy it now. It is shown once.
              </p>
              <pre className="custom-scroll overflow-auto rounded-lg bg-slate-100 p-2 font-mono text-xs dark:bg-slate-950">
                {token}
              </pre>
            </div>
          )}
        </Card>
      </div>

      {error && <p className="ui-danger text-sm">{error}</p>}

      <Card title={`Consumers (${items.length})`}>
        {items.length === 0 ? (
          <EmptyState title="No consumers yet" />
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-left text-sm">
              <thead className="ui-text-muted text-xs uppercase">
                <tr>
                  <th className="py-2 pr-4">Namespace</th>
                  <th className="py-2 pr-4">Name</th>
                  <th className="py-2 pr-4">Kind</th>
                  <th className="py-2 pr-4">Roles</th>
                  <th className="py-2">Updated</th>
                </tr>
              </thead>
              <tbody>
                {items.map((consumer) => (
                  <tr key={`${consumer.namespace}/${consumer.name}`} className="border-t border-slate-200 dark:border-slate-800">
                    <td className="py-2 pr-4">{consumer.namespace}</td>
                    <td className="py-2 pr-4 font-medium">{consumer.name}</td>
                    <td className="py-2 pr-4">{consumer.spec?.kind ?? '–'}</td>
                    <td className="py-2 pr-4 font-mono text-xs">
                      {(consumer.spec?.roles ?? []).join(', ') || '–'}
                    </td>
                    <td className="ui-text-muted py-2 text-xs">{formatTimestamp(consumer.updated_at)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </Card>
    </div>
  );
}
