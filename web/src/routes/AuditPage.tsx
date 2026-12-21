import { useQuery } from '@tanstack/react-query';
import { Badge, Card, EmptyState, PageHeader } from '../components/ui';
import { api } from '../lib/api';
import { formatTimestamp, shortId } from '../lib/format';
import type { AuditRecord } from '../lib/types';
import { useUrlState } from '../lib/url-state';

export function AuditPage() {
  const [search, setSearch] = useUrlState(['decision']);
  const decision = search.decision ?? '';
  const audit = useQuery({
    queryKey: ['audit', decision],
    queryFn: () =>
      api<{ records: AuditRecord[] }>(
        `/audit?limit=200${decision ? `&decision=${encodeURIComponent(decision)}` : ''}`,
      ),
  });

  return (
    <div className="space-y-6">
      <PageHeader
        title="Audit"
        subtitle="Append-only, hash-chained. Reads, denials, applies, token changes and federation hops."
        actions={
          <select
            aria-label="filter decision"
            className="ui-input w-36"
            value={decision}
            onChange={(event) => setSearch({ decision: event.target.value })}
          >
            <option value="">all decisions</option>
            <option value="allow">allow</option>
            <option value="deny">deny</option>
          </select>
        }
      />
      <Card title={`Records (${audit.data?.records.length ?? 0})`}>
        {audit.isError && <p className="ui-danger text-sm">{String(audit.error)}</p>}
        {!audit.isError && (audit.data?.records.length ?? 0) === 0 ? (
          <EmptyState title="No audit records" />
        ) : (
          <div className="custom-scroll max-h-[65vh] overflow-auto">
            <table className="w-full text-left text-sm">
              <thead className="ui-text-muted sticky top-0 bg-white text-xs uppercase dark:bg-slate-900">
                <tr>
                  <th className="py-2 pr-3">Seq</th>
                  <th className="py-2 pr-3">When</th>
                  <th className="py-2 pr-3">Actor</th>
                  <th className="py-2 pr-3">Action</th>
                  <th className="py-2 pr-3">Resource</th>
                  <th className="py-2 pr-3">Decision</th>
                  <th className="py-2">Hash</th>
                </tr>
              </thead>
              <tbody>
                {(audit.data?.records ?? []).map((record) => (
                  <tr key={record.id} className="border-t border-slate-200 align-top dark:border-slate-800">
                    <td className="py-2 pr-3 tabular-nums">{record.seq}</td>
                    <td className="py-2 pr-3 whitespace-nowrap">{formatTimestamp(record.ts)}</td>
                    <td className="py-2 pr-3">{record.actor}</td>
                    <td className="py-2 pr-3">{record.action}</td>
                    <td className="py-2 pr-3 font-mono text-xs">{record.resource ?? '–'}</td>
                    <td className="py-2 pr-3">
                      <Badge tone={record.decision === 'allow' ? 'green' : 'red'}>
                        {record.decision}
                      </Badge>
                    </td>
                    <td className="ui-text-muted py-2 font-mono text-[10px]">{shortId(record.hash)}</td>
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
