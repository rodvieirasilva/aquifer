import { useQueryClient } from '@tanstack/react-query';
import { useEffect } from 'react';
import { getToken } from './api';
import { parseSseChunk } from './sse';

/**
 * Subscribe to `/v1/events` with fetch (EventSource cannot send an
 * Authorization header), and invalidate queries on every server event.
 */
export function useEventStream(enabled: boolean): void {
  const queryClient = useQueryClient();

  useEffect(() => {
    if (!enabled) return;
    const controller = new AbortController();

    const connect = async () => {
      const token = getToken();
      if (!token) return;
      const res = await fetch('/v1/events', {
        headers: { authorization: `Bearer ${token}`, accept: 'text/event-stream' },
        signal: controller.signal,
      });
      if (!res.ok || !res.body) return;
      const reader = res.body.getReader();
      const decoder = new TextDecoder();
      let buffer = '';
      for (;;) {
        const { value, done } = await reader.read();
        if (done) break;
        buffer += decoder.decode(value, { stream: true });
        const parsed = parseSseChunk(buffer);
        buffer = parsed.rest;
        for (const frame of parsed.frames) {
          if (frame.event && frame.event !== 'heartbeat') {
            void queryClient.invalidateQueries();
          }
        }
      }
    };

    void connect().catch(() => {
      // A dropped stream is not fatal; the next navigation refetches.
    });
    return () => controller.abort();
  }, [enabled, queryClient]);
}
