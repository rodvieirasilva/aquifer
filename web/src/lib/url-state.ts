import { useNavigate, useSearch } from '@tanstack/react-router';
import { useCallback } from 'react';

export type SearchValues = Record<string, string>;
export type SearchUpdates = Record<string, string | undefined>;

type SearchUpdater = (previous: Record<string, unknown>) => Record<string, unknown>;
type NavigateWithSearch = (options: { search: SearchUpdater; replace?: boolean }) => void;

/**
 * Page state that lives in the URL search string. Reading is direct from the
 * current location; writing replaces the entry so back/forward stay usable
 * without one history entry per keystroke. Empty values are removed.
 */
export function useUrlState(keys: readonly string[]): [SearchValues, (updates: SearchUpdates) => void] {
  const search = useSearch({ strict: false }) as Record<string, unknown>;
  // Routes declare no search schema, so the router's narrow search types do not
  // describe these free-form params; the updater still merges at runtime.
  const navigate = useNavigate() as unknown as NavigateWithSearch;

  const values: SearchValues = {};
  for (const key of keys) {
    const value = search[key];
    if (typeof value === 'string' && value !== '') values[key] = value;
  }

  const setValues = useCallback(
    (updates: SearchUpdates) => {
      void navigate({
        search: (previous: Record<string, unknown>) => {
          const next = { ...previous };
          for (const [key, value] of Object.entries(updates)) {
            if (value === undefined || value === '') delete next[key];
            else next[key] = value;
          }
          return next;
        },
        replace: true,
      });
    },
    [navigate],
  );

  return [values, setValues];
}
