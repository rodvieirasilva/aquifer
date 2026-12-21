import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render } from '@testing-library/react';
import type { ReactElement, ReactNode } from 'react';
import type { Resource } from '../lib/types';

export function makeClient() {
  return new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: 0 } },
  });
}

export function renderPage(ui: ReactElement, client = makeClient()) {
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  return { client, ...render(ui, { wrapper }) };
}

export function resource(kind: string, name: string, spec: Record<string, unknown> = {}): Resource {
  return {
    kind,
    namespace: 'default',
    name,
    spec,
    revision: 1,
    created_at: '2026-12-20T21:40:00Z',
    updated_at: '2026-12-20T21:40:00Z',
  };
}

/** Router hooks mocked per test file; pages only read search and navigate. */
export function searchUpdater(call: unknown): (previous: Record<string, unknown>) => Record<string, unknown> {
  return (call as { search: (previous: Record<string, unknown>) => Record<string, unknown> }).search;
}
