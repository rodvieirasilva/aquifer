import { Card, EmptyState, PageHeader } from '../components/ui';
import { ManifestForm } from '../components/ManifestForm';
import { formatTimestamp } from '../lib/format';
import { useResources } from '../lib/queries';

const template = `{
  "apiVersion": "rodvieirasilva.github.io/aquifer/v1",
  "kind": "Source",
  "metadata": { "name": "homelab-env", "namespace": "default" },
  "spec": {
    "type": "env",
    "files": [".env"],
    "prefix": "apps"
  }
}`;

export function SourcesPage() {
  const sources = useResources('Source');

  return (
    <div className="space-y-6">
      <PageHeader
        title="Sources"
        subtitle="Adapters over the vaults you already run: env files, Vaultwarden, federated Aquifers."
      />
      <ManifestForm kind="Source" template={template} hint="env, vaultwarden or aquifer" />
      <Card title={`Configured sources (${sources.data?.items.length ?? 0})`}>
        {sources.isError && <p className="ui-danger text-sm">{String(sources.error)}</p>}
        {(sources.data?.items.length ?? 0) === 0 ? (
          <EmptyState title="No sources yet" hint="Apply a Source manifest above." />
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-left text-sm">
              <thead className="ui-text-muted text-xs uppercase">
                <tr>
                  <th className="py-2 pr-4">Namespace</th>
                  <th className="py-2 pr-4">Name</th>
                  <th className="py-2 pr-4">Type</th>
                  <th className="py-2 pr-4">Prefix</th>
                  <th className="py-2">Updated</th>
                </tr>
              </thead>
              <tbody>
                {(sources.data?.items ?? []).map((source) => (
                  <tr key={`${source.namespace}/${source.name}`} className="border-t border-slate-200 dark:border-slate-800">
                    <td className="py-2 pr-4">{source.namespace}</td>
                    <td className="py-2 pr-4 font-medium">{source.name}</td>
                    <td className="py-2 pr-4">{source.spec?.type ?? '–'}</td>
                    <td className="py-2 pr-4 font-mono text-xs">{source.spec?.prefix ?? '–'}</td>
                    <td className="ui-text-muted py-2 text-xs">{formatTimestamp(source.updated_at)}</td>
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
