import { Flag as FlagIcon } from 'lucide-react';
import { useState } from 'react';
import { Card, CodeBlock, ErrorState, Field, PageHeader } from '../components/ui';
import { ResourceListPage } from '../components/ResourceListPage';
import { post } from '../lib/api';
import { useResources } from '../lib/queries';
import type { FlagEvaluation } from '../lib/types';
import { useUrlState } from '../lib/url-state';

export function FlagsPage() {
  const flags = useResources('Flag');
  const [search, setSearch] = useUrlState(['flag', 'consumer', 'kind']);
  const flag = search.flag ?? '';
  const consumer = search.consumer ?? 'billing-api';
  const kind = search.kind ?? 'service';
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

      <Card title="Evaluate">
        <form className="space-y-3" onSubmit={(event) => void evaluate(event)}>
          <Field label="Flag" hint="Empty evaluates every flag in the namespace.">
            <select
              name="flag"
              className="ui-input"
              value={flag}
              onChange={(event) => setSearch({ flag: event.target.value })}
            >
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
              <input
                name="consumer"
                className="ui-input"
                value={consumer}
                onChange={(event) => setSearch({ consumer: event.target.value })}
              />
            </Field>
            <Field label="Kind">
              <select
                name="kind"
                className="ui-input"
                value={kind}
                onChange={(event) => setSearch({ kind: event.target.value })}
              >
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
        {flags.isError && <ErrorState error={flags.error} retry={() => void flags.refetch()} />}
        {evaluations.length > 0 && (
          <div className="mt-3">
            <CodeBlock value={evaluations} />
          </div>
        )}
      </Card>

      <ResourceListPage
        kind="Flag"
        segment="flags"
        title="Flags"
        subtitle="Boolean, string, number or JSON flags with rules and rollout."
      />
    </div>
  );
}
