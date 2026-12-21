// Generic CRUD list for one resource kind: table, create button, editor
// dialog, loading/empty/error states and URL-backed dialog state.

import { useQuery } from '@tanstack/react-query';
import { Pencil, Plus, Trash2 } from 'lucide-react';
import { Card, EmptyState, ErrorState, PageHeader, Spinner } from '../components/ui';
import { ResourceEditor } from '../components/ResourceEditor';
import { api } from '../lib/api';
import { formatTimestamp } from '../lib/format';
import { specPreview } from '../lib/manifest';
import type { Resource, ResourceList } from '../lib/types';
import { useUrlState } from '../lib/url-state';

export function ResourceListPage({
  kind,
  segment,
  title,
  subtitle,
  urlPrefix = '',
  label = kind,
  selected,
  onSelect,
}: {
  kind: string;
  segment: string;
  title: string;
  subtitle?: string;
  /** Distinguishes URL keys when a page hosts more than one list. */
  urlPrefix?: string;
  /** Human name for buttons and empty states (defaults to the kind). */
  label?: string;
  selected?: string;
  onSelect?: (resource: Resource) => void;
}) {
  const prefix = urlPrefix ? `${urlPrefix}.` : '';
  const [search, setSearch] = useUrlState([
    `${prefix}new`,
    `${prefix}edit`,
    `${prefix}ns`,
    `${prefix}delete`,
  ]);
  const creating = search[`${prefix}new`] === '1';
  const editName = search[`${prefix}edit`] ?? '';
  const editNamespace = search[`${prefix}ns`] ?? 'default';
  const startDelete = search[`${prefix}delete`] === '1';

  const resources = useQuery({
    queryKey: ['friendly', segment],
    queryFn: () => api<ResourceList>(`/${segment}`),
  });
  const items = resources.data?.items ?? [];
  const editing = items.find(
    (item) => item.name === editName && item.namespace === editNamespace,
  );
  const open = creating || editing !== undefined;

  const close = () =>
    setSearch({
      [`${prefix}new`]: undefined,
      [`${prefix}edit`]: undefined,
      [`${prefix}ns`]: undefined,
      [`${prefix}delete`]: undefined,
    });

  const startCreate = () => setSearch({ [`${prefix}new`]: '1', [`${prefix}edit`]: undefined });
  const startEdit = (resource: Resource, confirm = false) =>
    setSearch({
      [`${prefix}new`]: undefined,
      [`${prefix}edit`]: resource.name,
      [`${prefix}ns`]: resource.namespace,
      [`${prefix}delete`]: confirm ? '1' : undefined,
    });

  return (
    <div className="space-y-4">
      <PageHeader
        title={title}
        subtitle={subtitle}
        actions={
          <button type="button" className="ui-btn-primary" onClick={startCreate}>
            <Plus size={14} /> New {label}
          </button>
        }
      />
      <Card title={`${title} (${items.length})`}>
        {resources.isPending ? (
          <div className="flex items-center gap-2 text-sm">
            <Spinner /> Loading…
          </div>
        ) : resources.isError ? (
          <ErrorState error={resources.error} retry={() => void resources.refetch()} />
        ) : items.length === 0 ? (
          <EmptyState
            title={`No ${label.toLowerCase()} resources yet`}
            hint={`Create one with New ${label}.`}
          />
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-left text-sm">
              <thead className="ui-text-muted text-xs uppercase">
                <tr>
                  <th className="py-2 pr-4">Namespace</th>
                  <th className="py-2 pr-4">Name</th>
                  <th className="py-2 pr-4">Summary</th>
                  <th className="py-2 pr-4">Updated</th>
                  <th className="py-2 text-right">Actions</th>
                </tr>
              </thead>
              <tbody>
                {items.map((resource) => (
                  <tr
                    key={`${resource.namespace}/${resource.name}`}
                    className={`border-t border-slate-200 dark:border-slate-800 ${
                      selected === resource.name ? 'bg-blue-50 dark:bg-blue-950/30' : ''
                    }`}
                  >
                    <td className="py-2 pr-4">{resource.namespace}</td>
                    <td className="py-2 pr-4 font-medium">{resource.name}</td>
                    <td className="ui-text-muted py-2 pr-4 font-mono text-xs">
                      {specPreview(resource.spec) || '–'}
                    </td>
                    <td className="ui-text-muted py-2 pr-4 text-xs">
                      {formatTimestamp(resource.updated_at)}
                    </td>
                    <td className="py-2 text-right">
                      <span className="inline-flex gap-1">
                        {onSelect && (
                          <button
                            type="button"
                            className="ui-btn-ghost"
                            aria-label={`select ${resource.name}`}
                            onClick={() => onSelect(resource)}
                          >
                            Select
                          </button>
                        )}
                        <button
                          type="button"
                          className="ui-btn-ghost"
                          aria-label={`edit ${resource.name}`}
                          onClick={() => startEdit(resource)}
                        >
                          <Pencil size={13} /> Edit
                        </button>
                        <button
                          type="button"
                          className="ui-btn-ghost"
                          aria-label={`delete ${resource.name}`}
                          onClick={() => startEdit(resource, true)}
                        >
                          <Trash2 size={13} /> Delete
                        </button>
                      </span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </Card>

      {open && (
        <ResourceEditor
          key={`${creating ? 'new' : editing?.namespace}/${creating ? '' : editing?.name}:${startDelete}`}
          kind={kind}
          segment={segment}
          initial={editing}
          namespace={creating ? 'default' : editNamespace}
          confirmingInitially={startDelete}
          onClose={close}
        />
      )}
    </div>
  );
}
