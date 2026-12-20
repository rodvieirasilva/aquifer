import { useQuery } from '@tanstack/react-query';
import { Card, CodeBlock, PageHeader } from '../components/ui';
import { useAuth } from '../lib/auth';
import { useVersion } from '../lib/queries';

interface WellKnown {
  name: string;
  version: string;
  instance_id: string;
  federation_api: string;
  auth: string[];
  public_url: string;
}

export function SettingsPage() {
  const { identity, logout } = useAuth();
  const version = useVersion();
  const wellKnown = useQuery({
    queryKey: ['well-known'],
    queryFn: async (): Promise<WellKnown> => {
      const res = await fetch('/.well-known/aquifer.json');
      if (!res.ok) throw new Error(`well-known: HTTP ${res.status}`);
      return res.json();
    },
    staleTime: 60_000,
  });

  return (
    <div className="space-y-6">
      <PageHeader title="Settings" subtitle="Session, server metadata and discovery document." />
      <div className="grid gap-6 lg:grid-cols-2">
        <Card title="Session">
          <CodeBlock value={identity ?? {}} />
          <button type="button" className="ui-btn-ghost mt-3" onClick={logout}>
            Log out
          </button>
          <p className="ui-text-muted mt-3 text-xs">
            The token lives in memory only. A reload requires pasting it again.
          </p>
        </Card>
        <Card title="Server">
          <CodeBlock value={version.data ?? {}} />
        </Card>
        <Card title="Discovery" className="lg:col-span-2">
          <CodeBlock value={wellKnown.data ?? {}} />
        </Card>
      </div>
    </div>
  );
}
