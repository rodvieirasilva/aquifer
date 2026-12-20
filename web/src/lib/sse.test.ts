import { describe, expect, it } from 'vitest';
import { parseSseChunk } from './sse';

describe('parseSseChunk', () => {
  it('parses complete frames and keeps the remainder', () => {
    const buffer =
      'event: item.changed\nid: 7\ndata: {"path":"a"}\n\n' +
      'event: heartbeat\n\n' +
      'event: partial\nid: 9\ndata: {"pa';
    const { frames, rest } = parseSseChunk(buffer);
    expect(frames).toHaveLength(2);
    expect(frames[0]).toEqual({ event: 'item.changed', id: '7', data: '{"path":"a"}' });
    expect(frames[1]).toEqual({ event: 'heartbeat' });
    expect(rest).toBe('event: partial\nid: 9\ndata: {"pa');
  });

  it('joins multiline data and ignores comments', () => {
    const { frames } = parseSseChunk(': keep-alive\ndata: one\ndata: two\n\n');
    expect(frames[0].data).toBe('one\ntwo');
  });

  it('returns everything as rest when no frame is complete', () => {
    const { frames, rest } = parseSseChunk('data: incomplete');
    expect(frames).toEqual([]);
    expect(rest).toBe('data: incomplete');
  });
});
