import { Eye, EyeOff, KeyRound } from 'lucide-react';
import { useState } from 'react';
import { Badge, Card, EmptyState, PageHeader } from '../components/ui';
import { ResourceListPage } from '../components/ResourceListPage';
import { post } from '../lib/api';
import { mask } from '../lib/format';
import type { ReadEntry } from '../lib/types';
import { useUrlState } from '../lib/url-state';

export function ItemsPage() {
  const [search, setSearch] = useUrlState(['paths', 'prefix']);
  const paths = search.paths ?? search.prefix ?? 'apps/';
  const [entries, setEntries] = useState<ReadEntry[]>([]);
  const [revealed, setRevealed] = useState<Set<string>>(new Set());
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const read = async () => {
    setBusy(true);
    setError(null);
    try {
      const list = paths.split('\n').map((line) => line.trim()).filter(Boolean);
      const result = await post<{ entries: ReadEntry[] }>('/read', { paths: list, reason: 'webui' });
      setEntries(result.entries);
      setRevealed(new Set());
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const toggle = (path: string) => {
    setRevealed((previous) => {
      const next = new Set(previous);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  return (
    <div className="space-y-6">
      <PageHeader
        title="Secrets & Config"
        subtitle="Read paths through the same policy engine the CLI and agents use. Every read is audited."
      />
      <Card title="Read paths">
        <div className="space-y-3">
          <textarea
            aria-label="paths"
            className="ui-input custom-scroll h-28 font-mono text-xs"
            spellCheck={false}
            value={paths}
            onChange={(event) => setSearch({ paths: event.target.value, prefix: undefined })}
            placeholder="apps/billing/db_password&#10;apps/billing/api_url"
          />
          <div className="flex items-center gap-3">
            <button type="button" className="ui-btn-primary" onClick={() => void read()} disabled={busy}>
              <KeyRound size={14} /> {busy ? 'Reading…' : 'Read'}
            </button>
            <span className="ui-text-muted text-xs">One path per line. Values are audited and never stored.</span>
          </div>
          {error && <p className="ui-danger text-sm">{error}</p>}
        </div>
      </Card>

      <Card title={`Results (${entries.length})`}>
        {entries.length === 0 ? (
          <EmptyState title="Nothing read yet" hint="Enter a path served by a source and press Read." />
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-left text-sm">
              <thead className="ui-text-muted text-xs uppercase">
                <tr>
                  <th className="py-2 pr-4">Path</th>
                  <th className="py-2 pr-4">Source</th>
                  <th className="py-2 pr-4">Value</th>
                  <th className="py-2 pr-4">Policy</th>
                  <th className="py-2">Reason</th>
                </tr>
              </thead>
              <tbody>
                {entries.map((entry) => (
                  <tr key={entry.path} className="border-t border-slate-200 align-top dark:border-slate-800">
                    <td className="py-2 pr-4 font-mono text-xs">{entry.path}</td>
                    <td className="py-2 pr-4 text-xs">{entry.source ?? '–'}</td>
                    <td className="py-2 pr-4">
                      {entry.value === undefined ? (
                        <span className="ui-text-muted">–</span>
                      ) : (
                        <span className="flex items-center gap-2 font-mono text-xs">
                          {entry.sensitive && !revealed.has(entry.path) ? mask(entry.value) : entry.value}
                          {entry.sensitive && (
                            <button
                              type="button"
                              className="ui-text-muted"
                              aria-label={revealed.has(entry.path) ? 'hide value' : 'reveal value'}
                              onClick={() => toggle(entry.path)}
                            >
                              {revealed.has(entry.path) ? <EyeOff size={14} /> : <Eye size={14} />}
                            </button>
                          )}
                        </span>
                      )}
                    </td>
                    <td className="py-2 pr-4">
                      <Badge tone={entry.allowed ? 'green' : 'red'}>
                        {entry.allowed ? 'allowed' : 'denied'}
                      </Badge>
                    </td>
                    <td className="ui-text-muted py-2 text-xs">{entry.reason}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </Card>

      <ResourceListPage
        kind="Item"
        segment="items"
        title="Item definitions"
        subtitle="Named config/secret paths served by a source, with sensitivity, defaults and protocol limits."
      />
    </div>
  );
}
