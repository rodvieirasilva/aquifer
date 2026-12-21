import { Card, PageHeader } from '../components/ui';
import { ResourceListPage } from '../components/ResourceListPage';

export function FederationPage() {
  const origin = typeof window === 'undefined' ? '' : window.location.origin;

  return (
    <div className="space-y-6">
      <PageHeader
        title="Federation"
        subtitle="An Aquifer can be a source for another Aquifer: delegated paths, attenuated identity, one trace across audits."
      />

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

      <ResourceListPage
        kind="FederationPeer"
        segment="federation/peers"
        title="Peers"
        label="Federation peer"
        subtitle="Outbound peers this Aquifer may read from."
      />
    </div>
  );
}
