import { fireEvent, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api, post } from '../lib/api';
import { FlagsPage } from './FlagsPage';
import { renderPage, resource, searchUpdater } from './test-utils';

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
const postMock = vi.mocked(post);

beforeEach(() => {
  router.search = {};
  router.navigate.mockReset();
  apiMock.mockReset();
  postMock.mockReset();
});

describe('FlagsPage', () => {
  it('lists flags and evaluates the selected context', async () => {
    const flag = resource('Flag', 'demo-greeting', { enabled: true, type: 'string' });
    apiMock.mockImplementation(async (path: string) => {
      if (path === '/resources/Flag' || path === '/flags') return { kind: 'Flag', items: [flag] };
      throw new Error(`unexpected ${path}`);
    });
    postMock.mockResolvedValue({
      evaluations: [{ flag: 'demo-greeting', value: 'hello', reason: 'ok' }],
    });

    renderPage(<FlagsPage />);

    expect(await screen.findByText('Flags (1)')).toBeInTheDocument();
    expect(screen.getAllByText('demo-greeting').length).toBeGreaterThan(0);
    expect(screen.getByText('enabled=true · type=string')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Evaluate' }));

    await waitFor(() =>
      expect(postMock).toHaveBeenCalledWith('/flags/evaluate', {
        flag: undefined,
        context: { consumer: 'billing-api', kind: 'service' },
      }),
    );
    expect(screen.getAllByText(/"reason": "ok"/).length).toBeGreaterThan(0);
  });

  it('shows the error instead of the empty state when the query fails', async () => {
    apiMock.mockImplementation(async (path: string) => {
      if (path === '/resources/Flag') return { kind: 'Flag', items: [] };
      throw new Error('flags down');
    });

    renderPage(<FlagsPage />);

    expect(await screen.findByText('flags down')).toBeInTheDocument();
    expect(screen.queryByText('No flag resources yet')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Retry' })).toBeInTheDocument();
  });

  it('reads the evaluator fields from the URL and writes changes back', async () => {
    router.search = { flag: 'demo-greeting', consumer: 'alice', kind: 'human' };
    const flag = resource('Flag', 'demo-greeting', { enabled: true, type: 'string' });
    apiMock.mockImplementation(async (path: string) => {
      if (path === '/resources/Flag' || path === '/flags') return { kind: 'Flag', items: [flag] };
      throw new Error(`unexpected ${path}`);
    });

    renderPage(<FlagsPage />);

    expect(await screen.findByRole('option', { name: 'demo-greeting' })).toBeInTheDocument();
    expect(within(screen.getByRole('group', { name: 'Flag' })).getByRole('combobox')).toHaveValue(
      'demo-greeting',
    );
    expect(within(screen.getByRole('group', { name: 'Consumer' })).getByRole('textbox')).toHaveValue(
      'alice',
    );
    expect(within(screen.getByRole('group', { name: 'Kind' })).getByRole('combobox')).toHaveValue(
      'human',
    );

    fireEvent.change(screen.getByDisplayValue('alice'), { target: { value: 'bob' } });
    expect(
      searchUpdater(router.navigate.mock.calls[0][0])({
        flag: 'demo-greeting',
        consumer: 'alice',
        kind: 'human',
      }),
    ).toEqual({ flag: 'demo-greeting', consumer: 'bob', kind: 'human' });
  });
});
