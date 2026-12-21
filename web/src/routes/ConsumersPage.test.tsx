import { fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api, del } from '../lib/api';
import { ConsumersPage } from './ConsumersPage';
import { renderPage, resource } from './test-utils';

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
const delMock = vi.mocked(del);

const credential = {
  id: 'cred_1',
  prefix: 'aq_aaaa',
  last4: 'wxyz',
  kind: 'pat',
  scopes: ['read'],
  created_at: '2026-12-20T21:40:00Z',
  expires_at: null,
  revoked_at: null,
};

beforeEach(() => {
  router.search = {};
  router.navigate.mockReset();
  apiMock.mockReset();
  delMock.mockReset();
});

describe('ConsumersPage', () => {
  it('lists credentials for the selected consumer and revokes after confirmation', async () => {
    router.search = { consumer: 'alice' };
    apiMock.mockImplementation(async (path: string) => {
      if (path === '/resources/Consumer' || path === '/consumers') {
        return { kind: 'Consumer', items: [resource('Consumer', 'alice', { kind: 'human' })] };
      }
      if (path === '/auth/tokens?consumer=alice') return { tokens: [credential] };
      throw new Error(`unexpected ${path}`);
    });
    delMock.mockResolvedValue({ revoked: true });

    renderPage(<ConsumersPage />);

    expect(await screen.findByText(/aq_aaaa…wxyz/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'revoke aq_aaaa' }));
    fireEvent.click(screen.getByRole('button', { name: 'Confirm revoke' }));

    await waitFor(() => expect(delMock).toHaveBeenCalledWith('/auth/tokens/aq_aaaa'));
    expect(await screen.findByText('revoked aq_aaaa')).toBeInTheDocument();
    // Never renders the plaintext token again.
    expect(screen.queryByText(/^aq_aaaa_/)).not.toBeInTheDocument();
  });

  it('shows the error instead of the empty state when the consumer list fails', async () => {
    apiMock.mockImplementation(async (path: string) => {
      if (path === '/resources/Consumer') return { kind: 'Consumer', items: [] };
      throw new Error('consumers down');
    });

    renderPage(<ConsumersPage />);

    expect(await screen.findByText('consumers down')).toBeInTheDocument();
    expect(screen.queryByText('No consumer resources yet')).not.toBeInTheDocument();
  });
});
