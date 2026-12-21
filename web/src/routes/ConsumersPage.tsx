import { useQuery, useQueryClient } from '@tanstack/react-query';
import { ShieldCheck } from 'lucide-react';
import { useState } from 'react';
import { Card, EmptyState, ErrorState, Field, PageHeader } from '../components/ui';
import { ResourceListPage } from '../components/ResourceListPage';
import { api, del, post } from '../lib/api';
import { formatTimestamp } from '../lib/format';
import { useResources } from '../lib/queries';
import { useUrlState } from '../lib/url-state';

interface Credential {
  id: string;
  prefix: string;
  last4: string;
  kind: string;
  scopes: string[];
  created_at: string;
  expires_at?: string | null;
  revoked_at?: string | null;
}

export function ConsumersPage() {
  const consumers = useResources('Consumer');
  const queryClient = useQueryClient();
  const [search, setSearch] = useUrlState(['consumer']);
  const selected = search.consumer ?? '';
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [token, setToken] = useState<string | null>(null);
  const [revoking, setRevoking] = useState<string | null>(null);

  const credentials = useQuery({
    queryKey: ['credentials', selected],
    queryFn: () =>
      api<{ tokens: Credential[] }>(`/auth/tokens?consumer=${encodeURIComponent(selected)}`),
    enabled: selected !== '',
  });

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
      await queryClient.invalidateQueries({ queryKey: ['credentials', selected] });
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const revoke = async (prefix: string) => {
    setError(null);
    setNotice(null);
    try {
      await del(`/auth/tokens/${encodeURIComponent(prefix)}`);
      setNotice(`revoked ${prefix}`);
      setRevoking(null);
      await queryClient.invalidateQueries({ queryKey: ['credentials', selected] });
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="space-y-6">
      <PageHeader
        title="Consumers"
        subtitle="Humans, services and agents. One identity model, short-lived tokens."
      />

      <div className="grid gap-6 lg:grid-cols-2">
        <Card title="Issue token">
          <form className="space-y-3" onSubmit={(event) => void issueToken(event)}>
            <Field label="Consumer">
              <select
                className="ui-input"
                value={selected}
                onChange={(event) => {
                  setToken(null);
                  setSearch({ consumer: event.target.value });
                }}
                required
              >
                <option value="">select…</option>
                {(consumers.data?.items ?? []).map((consumer) => (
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
              <ShieldCheck size={14} /> Issue token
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

        <Card title={selected ? `Credentials for ${selected}` : 'Credentials'}>
          {!selected ? (
            <EmptyState title="Select a consumer" hint="Pick a row below, then issue or revoke tokens." />
          ) : credentials.isError ? (
            <ErrorState error={credentials.error} retry={() => void credentials.refetch()} />
          ) : (credentials.data?.tokens.length ?? 0) === 0 ? (
            <EmptyState title="No credentials yet" hint="Issue a token on the left." />
          ) : (
            <ul className="space-y-2 text-sm">
              {(credentials.data?.tokens ?? []).map((credential) => (
                <li
                  key={credential.prefix}
                  className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-100 py-2 last:border-0 dark:border-slate-800"
                >
                  <div className="min-w-0">
                    <p className="font-mono text-xs">
                      {credential.prefix}…{credential.last4}{' '}
                      <span className="ui-text-muted">({credential.kind})</span>
                    </p>
                    <p className="ui-text-muted text-[11px]">
                      scopes: {(credential.scopes ?? []).join(', ') || '–'} · created{' '}
                      {formatTimestamp(credential.created_at)} ·{' '}
                      {credential.revoked_at
                        ? `revoked ${formatTimestamp(credential.revoked_at)}`
                        : credential.expires_at
                          ? `expires ${formatTimestamp(credential.expires_at)}`
                          : 'no expiry'}
                    </p>
                  </div>
                  {credential.revoked_at ? (
                    <span className="ui-text-muted text-xs">revoked</span>
                  ) : revoking === credential.prefix ? (
                    <span className="flex gap-1">
                      <button
                        type="button"
                        className="ui-btn-danger"
                        onClick={() => void revoke(credential.prefix)}
                      >
                        Confirm revoke
                      </button>
                      <button
                        type="button"
                        className="ui-btn-ghost"
                        onClick={() => setRevoking(null)}
                      >
                        Cancel
                      </button>
                    </span>
                  ) : (
                    <button
                      type="button"
                      className="ui-btn-ghost"
                      aria-label={`revoke ${credential.prefix}`}
                      onClick={() => setRevoking(credential.prefix)}
                    >
                      Revoke
                    </button>
                  )}
                </li>
              ))}
            </ul>
          )}
        </Card>
      </div>

      {error && <p className="ui-danger text-sm">{error}</p>}
      {notice && <p className="text-sm text-emerald-600 dark:text-emerald-400">{notice}</p>}

      <ResourceListPage
        kind="Consumer"
        segment="consumers"
        title="Consumers"
        subtitle="Identities that can authenticate; tokens belong to one consumer."
        selected={selected}
        onSelect={(consumer) => setSearch({ consumer: consumer.name })}
      />
    </div>
  );
}
