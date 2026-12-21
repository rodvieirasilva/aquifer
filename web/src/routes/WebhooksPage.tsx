import { ResourceListPage } from '../components/ResourceListPage';

export function WebhooksPage() {
  return (
    <ResourceListPage
      kind="Webhook"
      segment="webhooks"
      title="Webhooks"
      subtitle="Signed notifications to external services when matching events happen. Headers and payload templates are optional."
    />
  );
}
