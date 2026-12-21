import { ResourceListPage } from '../components/ResourceListPage';

export function SourcesPage() {
  return (
    <ResourceListPage
      kind="Source"
      segment="sources"
      title="Sources"
      subtitle="Adapters over the vaults you already run: env files, Vaultwarden, federated Aquifers."
    />
  );
}
