import { describe, expect, it } from 'vitest';
import { parseWsFrame, wsUrl } from './ws';

describe('websocket helpers', () => {
  it('builds ws and wss urls from the page location', () => {
    expect(wsUrl({ protocol: 'http:', host: 'localhost:8766' })).toBe(
      'ws://localhost:8766/v1/ws',
    );
    expect(wsUrl({ protocol: 'https:', host: 'aquifer.example' })).toBe(
      'wss://aquifer.example/v1/ws',
    );
  });

  it('parses event frames and ignores malformed ones', () => {
    expect(parseWsFrame('{"id":1,"kind":"item.changed","path":"apps/x"}')).toEqual({
      id: 1,
      kind: 'item.changed',
      path: 'apps/x',
    });
    expect(parseWsFrame('{"type":"pong"}')).toEqual({ type: 'pong' });
    expect(parseWsFrame('not json')).toBeNull();
    expect(parseWsFrame('null')).toBeNull();
    expect(parseWsFrame('42')).toBeNull();
  });
});
