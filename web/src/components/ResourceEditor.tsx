// Create/edit dialog for one resource: generated Form tab plus the raw
// Manifest tab (the "advanced" editor), with delete confirmation.

import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useMemo, useRef, useState } from 'react';
import { api } from '../lib/api';
import type { JsonSchema } from '../lib/json-schema';
import { defaultsFor, validateValue } from '../lib/json-schema';
import type { Manifest } from '../lib/manifest';
import { emptyManifest, manifestFromResource } from '../lib/manifest';
import type { Resource } from '../lib/types';
import { CodeEditor } from './CodeEditor';
import { ResourceForm } from './ResourceForm';

const METADATA_SCHEMA: JsonSchema = {
  type: 'object',
  properties: {
    name: { type: 'string', title: 'Name', description: 'Unique in the namespace.' },
    namespace: { type: 'string', title: 'Namespace', default: 'default' },
    labels: {
      type: 'object',
      title: 'Labels',
      additionalProperties: { type: 'string' },
    },
  },
  patternProperties: { '^x-': {} },
  required: ['name'],
  additionalProperties: false,
};

export function ResourceEditor({
  kind,
  segment,
  initial,
  namespace = 'default',
  confirmingInitially = false,
  onClose,
}: {
  kind: string;
  segment: string;
  initial?: Resource;
  namespace?: string;
  confirmingInitially?: boolean;
  onClose: () => void;
}) {
  const queryClient = useQueryClient();
  const [manifest, setManifest] = useState<Manifest>(() =>
    initial ? manifestFromResource(initial) : emptyManifest(kind, namespace),
  );
  const [tab, setTab] = useState<'form' | 'manifest'>('form');
  const [manifestText, setManifestText] = useState('');
  const [manifestError, setManifestError] = useState<string | null>(null);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [submitError, setSubmitError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(confirmingInitially);
  const defaultsApplied = useRef(false);

  const schema = useQuery({
    queryKey: ['schema', kind],
    queryFn: () => api<JsonSchema>(`/schema/${kind}`),
  });

  useEffect(() => {
    if (!initial && schema.data && !defaultsApplied.current) {
      defaultsApplied.current = true;
      const spec = defaultsFor(schema.data) as Record<string, unknown> | undefined;
      if (spec && Object.keys(spec).length > 0) {
        setManifest((current) => ({ ...current, spec: { ...spec, ...current.spec } }));
      }
    }
  }, [initial, schema.data]);

  const formSchema = useMemo<JsonSchema>(
    () => ({
      type: 'object',
      // Refs inside the kind schema point at `#/$defs/...`; keep them reachable
      // from the root of the combined form document.
      $defs: schema.data?.$defs ?? {},
      properties: {
        metadata: METADATA_SCHEMA,
        spec: schema.data ?? { type: 'object' },
      },
      required: ['metadata', 'spec'],
    }),
    [schema.data],
  );

  const formValue = { metadata: manifest.metadata, spec: manifest.spec };

  const switchTab = (next: 'form' | 'manifest') => {
    if (next === tab) return;
    if (next === 'manifest') {
      setManifestText(JSON.stringify(manifest, null, 2));
      setManifestError(null);
    } else {
      try {
        const parsed = JSON.parse(manifestText) as Manifest;
        setManifest(parsed);
        setManifestError(null);
      } catch (error) {
        setManifestError(error instanceof Error ? error.message : String(error));
        return;
      }
    }
    setTab(next);
  };

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    setSubmitError(null);
    let next = manifest;
    if (tab === 'manifest') {
      try {
        next = JSON.parse(manifestText) as Manifest;
      } catch (error) {
        setManifestError(error instanceof Error ? error.message : String(error));
        return;
      }
    }
    const validation = validateValue(formSchema, {
      metadata: next.metadata,
      spec: next.spec,
    });
    setErrors(validation);
    if (Object.keys(validation).length > 0) {
      setTab('form');
      return;
    }
    const name = next.metadata.name;
    const ns = next.metadata.namespace || 'default';
    setBusy(true);
    try {
      if (initial) {
        await api(`/${segment}/${encodeURIComponent(name)}?namespace=${encodeURIComponent(ns)}`, {
          method: 'PUT',
          body: JSON.stringify(next),
        });
      } else {
        await api(`/${segment}`, { method: 'POST', body: JSON.stringify(next) });
      }
      await queryClient.invalidateQueries();
      onClose();
    } catch (error) {
      setSubmitError(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    if (!initial) return;
    setBusy(true);
    setSubmitError(null);
    try {
      await api(
        `/${segment}/${encodeURIComponent(initial.name)}?namespace=${encodeURIComponent(initial.namespace)}`,
        { method: 'DELETE' },
      );
      await queryClient.invalidateQueries();
      onClose();
    } catch (error) {
      setSubmitError(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };

  const title = `${initial ? 'Edit' : 'New'} ${kind}`;
  const identity = initial ? `${initial.namespace}/${initial.name}` : 'unsaved';

  return (
    <div className="fixed inset-0 z-50 flex items-start justify-center overflow-y-auto bg-slate-950/50 p-4">
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="resource-editor-title"
        className="ui-card my-4 w-full max-w-3xl"
        onKeyDown={(event) => {
          if (event.key === 'Escape') onClose();
        }}
      >
        <header className="ui-card-header flex items-center justify-between gap-2">
          <span id="resource-editor-title">
            {title} <span className="ui-text-muted font-mono normal-case">{identity}</span>
          </span>
          <div role="tablist" aria-label="editor mode" className="flex gap-1">
            <button
              type="button"
              role="tab"
              aria-selected={tab === 'form'}
              className={tab === 'form' ? 'ui-pill-active' : 'ui-pill'}
              onClick={() => switchTab('form')}
            >
              Form
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === 'manifest'}
              className={tab === 'manifest' ? 'ui-pill-active' : 'ui-pill'}
              onClick={() => switchTab('manifest')}
            >
              Manifest
            </button>
          </div>
        </header>

        <form className="space-y-4 p-4 sm:p-5" onSubmit={(event) => void submit(event)}>
          {schema.isError && (
            <p className="ui-danger text-sm">Schema unavailable: {String(schema.error)}</p>
          )}
          {tab === 'form' ? (
            schema.isPending ? (
              <p className="ui-text-muted text-sm">Loading schema…</p>
            ) : (
              <ResourceForm
                schema={formSchema}
                value={formValue}
                errors={errors}
                onChange={(next) => {
                  const value = next as { metadata: Manifest['metadata']; spec: Manifest['spec'] };
                  setManifest((current) => ({
                    ...current,
                    metadata: value.metadata,
                    spec: value.spec,
                  }));
                }}
              />
            )
          ) : (
            <>
              <CodeEditor
                value={manifestText}
                onChange={setManifestText}
                language="json"
                height="24rem"
                ariaLabel={`${kind} manifest editor`}
              />
              {manifestError && <p className="ui-danger text-xs">JSON: {manifestError}</p>}
            </>
          )}

          {confirming && initial && (
            <div
              role="alertdialog"
              aria-label="confirm delete"
              className="rounded-lg border border-red-300 p-3 text-sm dark:border-red-900"
            >
              <p>
                Delete <strong>{initial.namespace}/{initial.kind}/{initial.name}</strong>? This cannot be
                undone.
              </p>
              <div className="mt-2 flex gap-2">
                <button type="button" className="ui-btn-danger" onClick={() => void remove()}>
                  Confirm delete
                </button>
                <button type="button" className="ui-btn-ghost" onClick={() => setConfirming(false)}>
                  Cancel
                </button>
              </div>
            </div>
          )}

          {submitError && <p className="ui-danger text-sm">{submitError}</p>}

          <footer className="flex flex-wrap items-center justify-end gap-2 border-t border-slate-200 pt-3 dark:border-slate-800">
            {initial && !confirming && (
              <button
                type="button"
                className="ui-btn-danger mr-auto"
                onClick={() => setConfirming(true)}
              >
                Delete
              </button>
            )}
            <button type="button" className="ui-btn-ghost" onClick={onClose}>
              Cancel
            </button>
            <button type="submit" className="ui-btn-primary" disabled={busy}>
              {busy ? 'Saving…' : initial ? 'Save changes' : `Create ${kind}`}
            </button>
          </footer>
        </form>
      </div>
    </div>
  );
}
