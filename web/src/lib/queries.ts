import { useQuery } from '@tanstack/react-query';
import { api } from './api';
import type { ResourceList, Version } from './types';

export const queryKeys = {
  resources: (kind: string) => ['resources', kind] as const,
  audit: (decision?: string) => ['audit', decision ?? 'all'] as const,
  version: ['version'] as const,
};

export function useResources(kind: string) {
  return useQuery({
    queryKey: queryKeys.resources(kind),
    queryFn: () => api<ResourceList>(`/resources/${kind}`),
  });
}

export function useVersion() {
  return useQuery({
    queryKey: queryKeys.version,
    queryFn: async (): Promise<Version> => {
      const res = await fetch('/version');
      if (!res.ok) throw new Error(`version: HTTP ${res.status}`);
      return res.json();
    },
    staleTime: 60_000,
  });
}

export function resourceNames(resources?: ResourceList): string[] {
  return (resources?.items ?? []).map((item) => item.name);
}
