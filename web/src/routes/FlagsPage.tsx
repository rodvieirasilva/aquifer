import { Flag as FlagIcon } from 'lucide-react';
import { useState } from 'react';
import { Badge, Card, CodeBlock, EmptyState, Field, PageHeader } from '../components/ui';
import { ManifestForm } from '../components/ManifestForm';
import { post } from '../lib/api';
import { useResources } from '../lib/queries';
import type { FlagEvaluation } from '../lib/types';

const template = `{
  "apiVersion": "rodvieirasilva.github.io/aquifer/v1",
  "kind": "Flag",
  "metadata": { "name": "new-billing-ui", "namespace": "default" },
  "spec": {
    "type": "boolean",
    "default": false,
    "enabled": true,
    "rules": [
      { "when": { "consumer_kind": "service" }, "value": true }
    ],
    "rollout": { "percentage": 25, "value": true, "bucket_by": "consumer.id", "salt": "v1" }
  }
}`;

export function FlagsPage() {
  const flags = useResources('Flag');
  const [evaluations, setEvaluations] = useState<FlagEvaluation[]>([]);
  const [error, setError] = useState<string | null>(null);

  const evaluate = async (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setError(null);
    const data = new FormData(event.currentTarget);
    try {
      const result = await post<{ evaluations: FlagEvaluation[] }>('/flags/evaluate', {
        flag: String(data.get('flag') ?? '') || undefined,
        context: {
          consumer: String(data.get('consumer') ?? '') || undefined,
          kind: String(data.get('kind') ?? '') || undefined,
        },
      });
      setEvaluations(result.evaluations);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="space-y-6">
      <PageHeader
        title="Flags"
        subtitle="Targeting and percentage rollout with deterministic bucketing. Same stream, same audit trail."
      />
      <ManifestForm kind="Flag" template={template} hint="boolean, string, number or json" />

      <div className="grid gap-6 lg:grid-cols-2">
        <Card title="Evaluate">
          <form className="space-y-3" onSubmit={(event) => void evaluate(event)}>
            <Field label="Flag" hint="Empty evaluates every flag in the namespace.">
              <select name="flag" className="ui-input" defaultValue="">
                <option value="">all flags</option>
                {(flags.data?.items ?? []).map((flag) => (
                  <option key={flag.name} value={flag.name}>
                    {flag.name}
                  </option>
                ))}
              </select>
            </Field>
            <div className="grid grid-cols-2 gap-3">
              <Field label="Consumer">
                <input name="consumer" className="ui-input" defaultValue="billing-api" />
              </Field>
              <Field label="Kind">
                <select name="kind" className="ui-input" defaultValue="service">
                  <option value="service">service</option>
                  <option value="human">human</option>
                  <option value="agent">agent</option>
                </select>
              </Field>
            </div>
            <button type="submit" className="ui-btn-primary">
              <FlagIcon size={14} /> Evaluate
            </button>
          </form>
          {error && <p className="ui-danger mt-3 text-sm">{error}</p>}
          {evaluations.length > 0 && <div className="mt-3"><CodeBlock value={evaluations} /></div>}
        </Card>

        <Card title={`Flags (${flags.data?.items.length ?? 0})`}>
          {(flags.data?.items.length ?? 0) === 0 ? (
            <EmptyState title="No flags yet" hint="Apply a Flag manifest on the left." />
          ) : (
            <ul className="space-y-2 text-sm">
              {flags.data?.items.map((flag) => (
                <li key={flag.name} className="flex items-center justify-between gap-2 border-b border-slate-100 py-1.5 last:border-0 dark:border-slate-800">
                  <span className="font-medium">{flag.name}</span>
                  <span className="flex items-center gap-2">
                    <Badge tone={flag.spec?.enabled ? 'green' : 'slate'}>
                      {flag.spec?.enabled ? 'enabled' : 'disabled'}
                    </Badge>
                    <span className="ui-text-muted font-mono text-xs">{flag.spec?.type}</span>
                  </span>
                </li>
              ))}
            </ul>
          )}
        </Card>
      </div>
    </div>
  );
}
