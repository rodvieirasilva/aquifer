import { fireEvent, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { post } from '../lib/api';
import { ItemsPage } from './ItemsPage';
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

const postMock = vi.mocked(post);

beforeEach(() => {
  router.search = {};
  router.navigate.mockReset();
  postMock.mockReset();
});

describe('ItemsPage', () => {
  it('reads paths, masks a sensitive value and toggles reveal/hide', async () => {
    postMock.mockResolvedValue({
      entries: [
        {
          path: 'apps/demo/greeting',
          value: 'hello',
          sensitive: true,
          source: 'demo-env',
          allowed: true,
          reason: 'ok',
        },
      ],
    });

    renderPage(<ItemsPage />);

    expect(screen.getByText('Nothing read yet')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Read' }));

    expect(await screen.findByText('apps/demo/greeting')).toBeInTheDocument();
    expect(postMock).toHaveBeenCalledWith('/read', { paths: ['apps/'], reason: 'webui' });
    expect(screen.getByText('he•lo')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'reveal value' }));
    expect(screen.getByText('hello')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'hide value' }));
    expect(screen.getByText('he•lo')).toBeInTheDocument();
  });

  it('shows a read failure', async () => {
    postMock.mockRejectedValue(new Error('forbidden'));

    renderPage(<ItemsPage />);
    fireEvent.click(screen.getByRole('button', { name: 'Read' }));

    expect(await screen.findByText('forbidden')).toBeInTheDocument();
  });

  it('reads paths and prefix from the URL and writes edits back', () => {
    router.search = { prefix: 'apps/demo' };
    renderPage(<ItemsPage />);

    const textarea = screen.getByLabelText('paths');
    expect(textarea).toHaveValue('apps/demo');

    fireEvent.change(textarea, { target: { value: 'apps/demo/greeting' } });
    expect(searchUpdater(router.navigate.mock.calls[0][0])({ prefix: 'apps/demo' })).toEqual({
      paths: 'apps/demo/greeting',
    });
  });
});
