import { fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { AuditPage } from './AuditPage';
import { renderPage, searchUpdater } from './test-utils';

const router = vi.hoisted(() => ({ search: {} as Record<string, unknown>, navigate: vi.fn() }));

vi.mock('@tanstack/react-router', () => ({
  useSearch: () => router.search,
  useNavigate: () => router.navigate,
}));

vi.mock('../lib/api', () => ({
  api: vi.fn(),
  post: vi.fn(),
  del: vi.fn(),
  setToken: vi.fn(),
  getToken: vi.fn(() => null),
}));

const apiMock = vi.mocked(api);

const record = {
  seq: 7,
  id: 'audit-7',
  ts: '2026-12-20T21:40:00Z',
  actor: 'demo-web',
  action: 'read',
  resource: 'apps/demo/greeting',
  decision: 'allow',
  hash: 'abcdef0123456789',
};

beforeEach(() => {
  router.search = {};
  router.navigate.mockReset();
  apiMock.mockReset();
});

describe('AuditPage', () => {
  it('lists records and filters by decision', async () => {
    apiMock.mockResolvedValue({ records: [record] });

    renderPage(<AuditPage />);

    expect(await screen.findByText('demo-web')).toBeInTheDocument();
    expect(screen.getByText('apps/demo/greeting')).toBeInTheDocument();
    expect(screen.getByText('Records (1)')).toBeInTheDocument();

    fireEvent.change(screen.getByLabelText('filter decision'), { target: { value: 'deny' } });

    expect(searchUpdater(router.navigate.mock.calls[0][0])({ decision: 'deny' })).toEqual({
      decision: 'deny',
    });
  });

  it('reads the decision filter from the URL on mount', async () => {
    router.search = { decision: 'deny' };
    apiMock.mockResolvedValue({ records: [] });

    renderPage(<AuditPage />);

    expect(screen.getByLabelText('filter decision')).toHaveValue('deny');
    await waitFor(() => expect(apiMock).toHaveBeenCalledWith('/audit?limit=200&decision=deny'));
    expect(await screen.findByText('No audit records')).toBeInTheDocument();
  });

  it('shows the error instead of the empty state when the query fails', async () => {
    apiMock.mockRejectedValue(new Error('audit down'));

    renderPage(<AuditPage />);

    expect(await screen.findByText(/audit down/)).toBeInTheDocument();
    expect(screen.queryByText('No audit records')).not.toBeInTheDocument();
  });
});
