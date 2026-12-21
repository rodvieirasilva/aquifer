import { ResourceListPage } from '../components/ResourceListPage';

export function RetentionPage() {
  return (
    <ResourceListPage
      kind="Retention"
      segment="retention"
      title="Retention"
      subtitle="Per-source and per-event overrides of the audit retention defaults."
    />
  );
}
