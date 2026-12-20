import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { renderHook, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { setToken } from './api';
import { useEventStream } from './events';

afterEach(() => {
  setToken(null);
  vi.unstubAllGlobals();
});

describe('useEventStream', () => {
  it('invalidates queries when an event frame arrives', async () => {
    setToken('aq_test_token');
    const encoder = new TextEncoder();
    const body = new ReadableStream({
      start(controller) {
        controller.enqueue(encoder.encode('event: item.changed\ndata: {}\n\n'));
        controller.close();
      },
    });
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: true, body }));

    const client = new QueryClient();
    const invalidate = vi.spyOn(client, 'invalidateQueries');
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    );

    renderHook(() => useEventStream(true), { wrapper });
    await waitFor(() => expect(invalidate).toHaveBeenCalled());
  });
});
