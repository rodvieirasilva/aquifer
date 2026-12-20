import { describe, expect, it } from 'vitest';
import { queryKeys, resourceNames } from './queries';

describe('query helpers', () => {
  it('builds stable keys', () => {
    expect(queryKeys.resources('Flag')).toEqual(['resources', 'Flag']);
    expect(queryKeys.audit()).toEqual(['audit', 'all']);
    expect(queryKeys.audit('deny')).toEqual(['audit', 'deny']);
  });

  it('extracts resource names', () => {
    expect(resourceNames(undefined)).toEqual([]);
    expect(
      resourceNames({
        kind: 'Flag',
        items: [
          { kind: 'Flag', namespace: 'default', name: 'a', spec: {}, revision: 1, created_at: '', updated_at: '' },
          { kind: 'Flag', namespace: 'default', name: 'b', spec: {}, revision: 1, created_at: '', updated_at: '' },
        ],
      }),
    ).toEqual(['a', 'b']);
  });
});
