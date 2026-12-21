import { screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { PoliciesPage } from './PoliciesPage';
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
  router.navigate.mockReset();
  apiMock.mockReset();
});

describe('PoliciesPage', () => {
  it('lists policies and grants', async () => {
    apiMock.mockImplementation(async (path: string) => {
      if (path === '/policies') {
        return {
          kind: 'Policy',
          items: [
            resource('Policy', 'billing-prod', { effect: 'permit', action: ['read'] }),
          ],
        };
      }
      if (path === '/grants') {
        return { kind: 'Grant', items: [resource('Grant', 'billing-read', { resource: 'apps/billing' })] };
      }
      throw new Error(`unexpected ${path}`);
    });

    renderPage(<PoliciesPage />);

    expect(await screen.findByText('Policies (1)')).toBeInTheDocument();
    expect(await screen.findByText('Grants (1)')).toBeInTheDocument();
  });

  it('shows the policy error instead of its empty state', async () => {
    apiMock.mockImplementation(async (path: string) => {
      if (path === '/policies') throw new Error('policies down');
      if (path === '/grants') return { kind: 'Grant', items: [] };
      throw new Error(`unexpected ${path}`);
    });

    renderPage(<PoliciesPage />);

    expect(await screen.findByText('policies down')).toBeInTheDocument();
    expect(screen.queryByText('No policy resources yet')).not.toBeInTheDocument();
    expect(await screen.findByText('No grant resources yet')).toBeInTheDocument();
  });
});
