import { Network } from 'lucide-react';
import { Card, EmptyState, PageHeader } from '../components/ui';
import { ManifestForm } from '../components/ManifestForm';
import { useResources } from '../lib/queries';

const template = `{
  "apiVersion": "rodvieirasilva.github.io/aquifer/v1",
  "kind": "FederationPeer",
  "metadata": { "name": "edge", "namespace": "default" },
  "spec": {
    "endpoint": "https://edge.home.arpa:8766",
    "credential_ref": "env:EDGE_TOKEN",
    "paths": ["edge/*"],
    "direction": "pull",
    "ttl": "60s"
  }
}`;

export function FederationPage() {
  const peers = useResources('FederationPeer');
  const origin = typeof window === 'undefined' ? '' : window.location.origin;

  return (
    <div className="space-y-6">
      <PageHeader
        title="Federation"
        subtitle="An Aquifer can be a source for another Aquifer: delegated paths, attenuated identity, one trace across audits."
      />
      <ManifestForm kind="FederationPeer" template={template} hint="pull or push" />

      <Card title="How a peer reads from this instance">
        <ol className="ui-text-muted list-decimal space-y-1 pl-5 text-sm">
          <li>Create a Consumer with kind <code className="ui-code">peer</code> and a role such as <code className="ui-code">peer</code>.</li>
          <li>Issue a token with scope <code className="ui-code">peer:&lt;name&gt;</code>.</li>
          <li>Grant that role <code className="ui-code">read</code> on the delegated path prefix.</li>
          <li>Declare a FederationPeer whose <code className="ui-code">paths</code> also include the prefix (two locks, not one).</li>
        </ol>
        <p className="ui-text-muted mt-3 text-xs">
          Inbound endpoint: <code className="ui-code">{origin}/v1/federation/read</code> · hop limit 2
        </p>
      </Card>

      <Card title={`Peers (${peers.data?.items.length ?? 0})`}>
        {(peers.data?.items.length ?? 0) === 0 ? (
          <EmptyState title="No federation peers" hint="Apply a FederationPeer manifest above." />
        ) : (
          <ul className="space-y-2 text-sm">
            {peers.data?.items.map((peer) => (
              <li key={peer.name} className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-100 py-2 last:border-0 dark:border-slate-800">
                <span className="flex items-center gap-2 font-medium">
                  <Network size={14} /> {peer.name}
                </span>
                <span className="ui-text-muted font-mono text-xs">
                  {peer.spec?.endpoint} → {(peer.spec?.paths ?? []).join(', ')}
                </span>
              </li>
            ))}
          </ul>
        )}
      </Card>
    </div>
  );
}
