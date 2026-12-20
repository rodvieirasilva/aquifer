import { describe, expect, it } from 'vitest';
import { formatTimestamp, mask, pretty, shortId } from './format';

describe('format helpers', () => {
  it('formats timestamps and tolerates garbage', () => {
    expect(formatTimestamp()).toBe('never');
    expect(formatTimestamp('not-a-date')).toBe('not-a-date');
    expect(formatTimestamp('2026-01-02T03:04:05Z')).not.toBe('never');
  });

  it('masks without leaking the middle', () => {
    expect(mask(undefined)).toBe('');
    expect(mask('abcd')).toBe('••••');
    expect(mask('supersecretvalue')).toBe('su••••••••••••ue');
  });

  it('pretty prints and shortens ids', () => {
    expect(pretty({ a: 1 })).toContain('"a": 1');
    expect(shortId('short')).toBe('short');
    expect(shortId('0123456789abcdef')).toBe('01234567…');
  });
});
