import { useEffect, useState } from 'react';
import { getToken } from './api';

/** A server event frame (same envelope as SSE) or a control reply. */
export interface LiveEvent {
  type?: string;
  id?: number;
  kind?: string;
  namespace?: string;
  path?: string;
  source?: string;
  at?: string;
  prefix?: string;
  kinds?: string[];
}

/** `ws(s)://<host>/v1/ws` for the current page. */
export function wsUrl(location: { protocol: string; host: string }): string {
  const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
  return `${scheme}://${location.host}/v1/ws`;
}

/** Parse one text frame; malformed JSON is ignored. */
export function parseWsFrame(raw: string): LiveEvent | null {
  try {
    const value: unknown = JSON.parse(raw);
    return value && typeof value === 'object' ? (value as LiveEvent) : null;
  } catch {
    return null;
  }
}

/**
 * Opt-in WebSocket stream for the dashboard. The token travels as the
 * `bearer.<token>` subprotocol because browsers cannot set Authorization.
 */
export function useWebSocketStream(
  enabled: boolean,
  limit = 5,
): { events: LiveEvent[]; status: string } {
  const [events, setEvents] = useState<LiveEvent[]>([]);
  const [status, setStatus] = useState('off');

  useEffect(() => {
    if (!enabled) {
      setStatus('off');
      return;
    }
    const token = getToken();
    if (!token) {
      setStatus('no token');
      return;
    }
    const socket = new WebSocket(wsUrl(window.location), [`bearer.${token}`, 'aquifer.v1']);
    setStatus('connecting');
    socket.onopen = () => {
      setStatus('live');
      socket.send(JSON.stringify({ type: 'subscribe' }));
    };
    socket.onmessage = (message) => {
      const event = parseWsFrame(String(message.data));
      if (!event?.kind) return;
      setEvents((current) => [event, ...current].slice(0, limit));
    };
    socket.onerror = () => setStatus('error');
    socket.onclose = () => setStatus('closed');
    return () => socket.close();
  }, [enabled, limit]);

  return { events, status };
}
