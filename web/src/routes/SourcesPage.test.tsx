import { fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import type { Resource } from '../lib/types';
import { SourcesPage } from './SourcesPage';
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

const sourceSchema = {
  type: 'object',
  properties: {
    type: { type: 'string', title: 'Type', enum: ['env', 'vaultwarden', 'aquifer'] },
    files: { type: 'array', items: { type: 'string' }, title: 'Files' },
    prefix: { type: 'string', title: 'Prefix' },
    include_process_env: { type: 'boolean', title: 'Include process env' },
    tls: {
      type: 'object',
      title: 'TLS',
      properties: { verify: { type: 'boolean', title: 'Verify' } },
    },
  },
  required: ['type'],
};

function statefulApi(initial: Resource[]) {
  let items = initial;
  return async (path: string, init?: RequestInit) => {
    const method = init?.method ?? 'GET';
    if (path === '/schema/Source') return sourceSchema;
    if (path === '/sources' && method === 'GET') return { kind: 'Source', items };
    if (path === '/sources' && method === 'POST') {
      const manifest = JSON.parse(String(init?.body));
      const stored = resource('Source', manifest.metadata.name, manifest.spec);
      items = [...items.filter((item) => item.name !== stored.name), stored];
      return stored;
    }
    if (path.startsWith('/sources/') && method === 'PUT') {
      const manifest = JSON.parse(String(init?.body));
      const stored = resource('Source', manifest.metadata.name, manifest.spec);
      items = items.map((item) => (item.name === stored.name ? stored : item));
      return stored;
    }
    if (path.startsWith('/sources/') && method === 'DELETE') {
      const name = decodeURIComponent(path.slice('/sources/'.length).split('?')[0]);
      items = items.filter((item) => item.name !== name);
      return { deleted: true };
    }
    throw new Error(`unexpected ${method} ${path}`);
  };
}

beforeEach(() => {
  router.search = {};
  router.navigate.mockReset();
  apiMock.mockReset();
});

describe('SourcesPage', () => {
  it('creates, edits and deletes a source through the friendly API', async () => {
    apiMock.mockImplementation(statefulApi([resource('Source', 'demo-env', { type: 'env' })]));
    const view = renderPage(<SourcesPage />);

    expect(await screen.findByText('demo-env')).toBeInTheDocument();

    // The router mock does not re-render on navigate, so drive the URL search
    // values and rerender, exactly like back/forward would.
    router.search = { new: '1' };
    view.rerender(<SourcesPage />);
    await screen.findByRole('dialog');
    fireEvent.change(await screen.findByLabelText(/^name\b/i), {
      target: { value: 'created-env' },
    });
    fireEvent.change(screen.getByLabelText(/^type/i), { target: { value: 'env' } });
    fireEvent.change(screen.getByLabelText(/^prefix/i), { target: { value: 'apps/demo' } });
    fireEvent.click(screen.getByRole('button', { name: 'Add value' }));
    fireEvent.change(screen.getByLabelText('Files value 1'), { target: { value: '.env' } });
    fireEvent.click(screen.getByRole('switch', { name: /include process env/i }));
    fireEvent.click(screen.getByRole('switch', { name: /verify/i }));

    fireEvent.click(screen.getByRole('button', { name: 'Create Source' }));

    await waitFor(() =>
      expect(apiMock).toHaveBeenCalledWith(
        '/sources',
        expect.objectContaining({ method: 'POST', body: expect.stringContaining('"name":"created-env"') }),
      ),
    );
    const posted = JSON.parse(
      apiMock.mock.calls.find(([path, init]) => path === '/sources' && init?.method === 'POST')?.[1]
        ?.body as string,
    );
    expect(posted.spec).toMatchObject({
      type: 'env',
      prefix: 'apps/demo',
      files: ['.env'],
      include_process_env: true,
      tls: { verify: true },
    });

    router.search = {};
    view.rerender(<SourcesPage />);
    expect(await screen.findByText('created-env')).toBeInTheDocument();

    router.search = { edit: 'created-env', ns: 'default' };
    view.rerender(<SourcesPage />);
    fireEvent.change(await screen.findByLabelText(/^prefix/i), { target: { value: 'apps/edited' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save changes' }));
    await waitFor(() =>
      expect(apiMock).toHaveBeenCalledWith(
        '/sources/created-env?namespace=default',
        expect.objectContaining({ method: 'PUT' }),
      ),
    );

    router.search = { edit: 'created-env', ns: 'default', delete: '1' };
    view.rerender(<SourcesPage />);
    expect(await screen.findByRole('alertdialog')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Confirm delete' }));
    await waitFor(() =>
      expect(apiMock).toHaveBeenCalledWith(
        '/sources/created-env?namespace=default',
        expect.objectContaining({ method: 'DELETE' }),
      ),
    );
    router.search = {};
    view.rerender(<SourcesPage />);
    await waitFor(() => expect(screen.queryByText('created-env')).not.toBeInTheDocument());
  });

  it('keeps the empty state only when the list really is empty', async () => {
    apiMock.mockResolvedValue({ kind: 'Source', items: [] });
    renderPage(<SourcesPage />);
    expect(await screen.findByText('No source resources yet')).toBeInTheDocument();
  });

  it('shows the error instead of the empty state when the query fails', async () => {
    apiMock.mockRejectedValue(new Error('sources down'));
    renderPage(<SourcesPage />);
    expect(await screen.findByText('sources down')).toBeInTheDocument();
    expect(screen.queryByText('No source resources yet')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Retry' })).toBeInTheDocument();
  });
});
