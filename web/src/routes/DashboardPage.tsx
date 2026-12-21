import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { Badge, Card, PageHeader } from '../components/ui';
import { api } from '../lib/api';
import { formatTimestamp } from '../lib/format';
import { useResources } from '../lib/queries';
import type { AuditRecord } from '../lib/types';
import { useWebSocketStream } from '../lib/ws';

export function DashboardPage() {
  const sources = useResources('Source');
  const consumers = useResources('Consumer');
  const policies = useResources('Policy');
  const flags = useResources('Flag');
  const [live, setLive] = useState(false);
  const stream = useWebSocketStream(live);
  const audit = useQuery({
    queryKey: ['audit', 'dashboard'],
    queryFn: () => api<{ records: AuditRecord[] }>('/audit?limit=8'),
  });

  const stats = [
    { label: 'Sources', value: sources.data?.items.length, to: '/sources' },
    { label: 'Consumers', value: consumers.data?.items.length, to: '/consumers' },
    { label: 'Policies', value: policies.data?.items.length, to: '/policies' },
    { label: 'Flags', value: flags.data?.items.length, to: '/flags' },
  ];

  return (
    <div className="space-y-6">
      <PageHeader
        title="Dashboard"
        subtitle="One policy and audit point across every vault, service and agent."
      />
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        {stats.map((stat) => (
          <div key={stat.label} className="ui-card p-4">
            <p className="ui-text-muted text-xs uppercase tracking-wide">{stat.label}</p>
            <p className="mt-1 text-3xl font-semibold tabular-nums">{stat.value ?? '–'}</p>
          </div>
        ))}
      </div>

      <Card
        title="Live stream"
        actions={
          <label className="flex items-center gap-2 text-xs">
            <input
              type="checkbox"
              checked={live}
              onChange={(event) => setLive(event.target.checked)}
            />
            WebSocket
          </label>
        }
      >
        <p className="ui-text-muted text-xs">
          SSE is the default. Enable the WebSocket stream to preview `/v1/ws`; the
          token is sent as the <code>bearer.&lt;token&gt;</code> subprotocol.
        </p>
        <div className="mt-3 flex items-center gap-2 text-xs">
          <Badge tone={stream.status === 'live' ? 'green' : 'slate'}>{stream.status}</Badge>
          {stream.events.length === 0 && <span className="ui-text-muted">No events yet.</span>}
        </div>
        <ul className="mt-2 space-y-1 font-mono text-xs">
          {stream.events.map((event, index) => (
            <li key={`${event.id ?? index}-${event.kind}`} className="truncate">
              <span className="ui-text-muted">{event.at ?? ''}</span> {event.kind}{' '}
              {event.path ?? ''}
            </li>
          ))}
        </ul>
      </Card>

      <Card title="Recent activity">
        {audit.isError && <p className="ui-danger text-sm">{String(audit.error)}</p>}
        {!audit.isError && (
          <div className="overflow-x-auto">
            <table className="w-full text-left text-sm">
              <thead className="ui-text-muted text-xs uppercase">
                <tr>
                  <th className="py-2 pr-4">When</th>
                  <th className="py-2 pr-4">Actor</th>
                  <th className="py-2 pr-4">Action</th>
                  <th className="py-2 pr-4">Resource</th>
                  <th className="py-2">Decision</th>
                </tr>
              </thead>
              <tbody>
                {(audit.data?.records ?? []).map((record) => (
                  <tr key={record.id} className="border-t border-slate-200 dark:border-slate-800">
                    <td className="py-2 pr-4 whitespace-nowrap">{formatTimestamp(record.ts)}</td>
                    <td className="py-2 pr-4">{record.actor}</td>
                    <td className="py-2 pr-4">{record.action}</td>
                    <td className="py-2 pr-4 font-mono text-xs">{record.resource ?? '–'}</td>
                    <td className="py-2">
                      <Badge tone={record.decision === 'allow' ? 'green' : 'red'}>
                        {record.decision}
                      </Badge>
                    </td>
                  </tr>
                ))}
                {audit.data?.records.length === 0 && (
                  <tr>
                    <td colSpan={5} className="ui-text-muted py-6 text-center text-sm">
                      No activity yet.
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        )}
      </Card>
    </div>
  );
}
