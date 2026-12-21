import { ResourceListPage } from '../components/ResourceListPage';

export function SchemasPage() {
  return (
    <ResourceListPage
      kind="Schema"
      segment="schemas"
      title="Schemas"
      subtitle="Custom JSON Schemas applied to another kind before it is stored. Built-in validation always runs first."
    />
  );
}
