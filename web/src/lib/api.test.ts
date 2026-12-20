import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApiError, api, del, getToken, post, rootApi, setToken } from './api';

const fetchMock = vi.fn();

afterEach(() => {
  fetchMock.mockReset();
  setToken(null);
  vi.unstubAllGlobals();
});

function stubFetch() {
  vi.stubGlobal('fetch', fetchMock);
}

describe('api client', () => {
  it('keeps the token in memory and sends it as a bearer header', async () => {
    stubFetch();
    fetchMock.mockResolvedValue({ ok: true, json: async () => ({ hello: 'world' }) });
    setToken('aq_test_token');
    expect(getToken()).toBe('aq_test_token');
    const result = await api<{ hello: string }>('/whoami');
    expect(result.hello).toBe('world');
    const [url, init] = fetchMock.mock.calls[0];
    expect(url).toBe('/v1/whoami');
    expect(init.headers.authorization).toBe('Bearer aq_test_token');
  });

  it('sets content-type only when there is a body', async () => {
    stubFetch();
    fetchMock.mockResolvedValue({ ok: true, json: async () => ({}) });
    await post('/x', { a: 1 });
    const [, init] = fetchMock.mock.calls[0];
    expect(init.method).toBe('POST');
    expect(init.headers['content-type']).toBe('application/json');

    fetchMock.mockClear();
    await api('/y');
    const [, init2] = fetchMock.mock.calls[0];
    expect(init2.headers['content-type']).toBeUndefined();
  });

  it('surfaces problem details as ApiError', async () => {
    stubFetch();
    fetchMock.mockResolvedValue({
      ok: false,
      status: 403,
      statusText: 'Forbidden',
      json: async () => ({ detail: 'nope' }),
    });
    await expect(api('/denied')).rejects.toMatchObject({ status: 403, message: 'nope' });
    await expect(api('/denied')).rejects.toBeInstanceOf(ApiError);
  });

  it('supports root endpoints and DELETE', async () => {
    stubFetch();
    fetchMock.mockResolvedValue({ ok: true, json: async () => ({ ok: 1 }) });
    await rootApi('/version');
    expect(fetchMock.mock.calls[0][0]).toBe('/version');
    await del('/resources/Flag/one?namespace=default&name=x');
    expect(fetchMock.mock.calls[1][1].method).toBe('DELETE');
  });
});
