import { screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { DashboardPage } from './DashboardPage';
import { renderPage, resource } from './test-utils';

vi.mock('../lib/api', () => ({
  api: vi.fn(),
  post: vi.fn(),
  del: vi.fn(),
  setToken: vi.fn(),
  getToken: vi.fn(() => null),
}));

const apiMock = vi.mocked(api);

const auditRecord = {
  seq: 1,
  id: 'audit-1',
  ts: '2026-12-20T21:40:00Z',
  actor: 'demo-web',
  action: 'read',
  resource: 'apps/demo/greeting',
  decision: 'allow',
  hash: 'abcdef0123456789',
};

beforeEach(() => {
  apiMock.mockReset();
});

describe('DashboardPage', () => {
  it('shows resource stats, the live stream and recent activity', async () => {
    apiMock.mockImplementation((path: string) => {
      if (path === '/resources/Source') {
        return Promise.resolve({ kind: 'Source', items: [resource('Source', 'demo-env')] });
      }
      if (path === '/resources/Consumer') {
        return Promise.resolve({
          kind: 'Consumer',
          items: [resource('Consumer', 'admin'), resource('Consumer', 'demo-web')],
        });
      }
      if (path === '/resources/Policy') return Promise.resolve({ kind: 'Policy', items: [] });
      if (path === '/resources/Flag') {
        return Promise.resolve({
          kind: 'Flag',
          items: [
            resource('Flag', 'a'),
            resource('Flag', 'b'),
            resource('Flag', 'c'),
            resource('Flag', 'd'),
          ],
        });
      }
      if (path.startsWith('/audit')) return Promise.resolve({ records: [auditRecord] });
      return Promise.reject(new Error(`unexpected ${path}`));
    });

    renderPage(<DashboardPage />);

    expect(await screen.findByText('demo-web')).toBeInTheDocument();
    expect(screen.getByText('apps/demo/greeting')).toBeInTheDocument();
    expect(screen.getByText('Sources').parentElement).toHaveTextContent('Sources1');
    expect(screen.getByText('Consumers').parentElement).toHaveTextContent('Consumers2');
    expect(screen.getByText('Policies').parentElement).toHaveTextContent('Policies0');
    expect(screen.getByText('Flags').parentElement).toHaveTextContent('Flags4');
    expect(screen.getByText('off')).toBeInTheDocument();
    expect(screen.getByText('No events yet.')).toBeInTheDocument();
  });

  it('reports an audit query failure instead of an empty table', async () => {
    apiMock.mockImplementation((path: string) => {
      if (path.startsWith('/audit')) return Promise.reject(new Error('audit unavailable'));
      return Promise.resolve({ kind: path.replace('/resources/', ''), items: [] });
    });

    renderPage(<DashboardPage />);

    expect(await screen.findByText(/audit unavailable/)).toBeInTheDocument();
  });
});
