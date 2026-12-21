import { screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { FederationPage } from './FederationPage';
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

beforeEach(() => {
  router.search = {};
  apiMock.mockReset();
});

describe('FederationPage', () => {
  it('lists federation peers', async () => {
    apiMock.mockResolvedValue({
      kind: 'FederationPeer',
      items: [
        resource('FederationPeer', 'edge', {
          endpoint: 'https://edge.home.arpa:8766',
          paths: ['edge/*'],
          direction: 'pull',
        }),
      ],
    });

    renderPage(<FederationPage />);

    expect(await screen.findByText('edge')).toBeInTheDocument();
    expect(screen.getByText(/edge\.home\.arpa/)).toBeInTheDocument();
    expect(screen.getByText('Peers (1)')).toBeInTheDocument();
  });

  it('shows the error instead of the empty state when the query fails', async () => {
    apiMock.mockRejectedValue(new Error('peers down'));

    renderPage(<FederationPage />);

    expect(await screen.findByText('peers down')).toBeInTheDocument();
    expect(screen.queryByText('No federation peer resources yet')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Retry' })).toBeInTheDocument();
  });

  it('keeps the empty state when there are no peers', async () => {
    apiMock.mockResolvedValue({ kind: 'FederationPeer', items: [] });

    renderPage(<FederationPage />);

    expect(await screen.findByText('No federation peer resources yet')).toBeInTheDocument();
  });
});
