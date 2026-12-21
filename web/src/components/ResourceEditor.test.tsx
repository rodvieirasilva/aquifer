import { fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { ResourceEditor } from './ResourceEditor';
import { renderPage } from '../routes/test-utils';

vi.mock('../lib/api', () => ({
  api: vi.fn(),
  post: vi.fn(),
  del: vi.fn(),
  setToken: vi.fn(),
  getToken: vi.fn(() => null),
}));

const apiMock = vi.mocked(api);

const flagSchema = {
  type: 'object',
  properties: {
    type: { $ref: '#/$defs/FlagType' },
    default: { type: 'boolean', title: 'Default' },
    enabled: { type: 'boolean', title: 'Enabled', default: true },
    tags: { type: 'array', items: { type: 'string' }, title: 'Tags' },
  },
  required: ['type'],
  $defs: {
    FlagType: { type: 'string', title: 'Type', enum: ['boolean', 'string'] },
  },
};

beforeEach(() => {
  apiMock.mockReset();
});

describe('ResourceEditor', () => {
  it('renders the schema as a form and submits a manifest', async () => {
    apiMock.mockImplementation(async (path: string) => {
      if (path === '/schema/Flag') return flagSchema;
      if (path === '/flags') return { kind: 'Flag', name: 'my-flag' };
      throw new Error(`unexpected ${path}`);
    });
    const onClose = vi.fn();

    renderPage(
      <ResourceEditor kind="Flag" segment="flags" onClose={onClose} />,
    );

    fireEvent.change(await screen.findByLabelText(/^Name\b/), {
      target: { value: 'my-flag' },
    });
    fireEvent.change(screen.getByLabelText(/^Type/), { target: { value: 'boolean' } });
    fireEvent.click(screen.getByRole('switch', { name: 'Default' }));
    fireEvent.click(screen.getByRole('button', { name: 'Add value' }));
    fireEvent.change(screen.getByLabelText('Tags value 1'), { target: { value: 'beta' } });

    fireEvent.click(screen.getByRole('button', { name: 'Create Flag' }));

    await waitFor(() =>
      expect(apiMock).toHaveBeenCalledWith(
        '/flags',
        expect.objectContaining({ method: 'POST' }),
      ),
    );
    const init = apiMock.mock.calls.find(([path]) => path === '/flags')?.[1];
    expect(JSON.parse(String(init?.body))).toEqual({
      apiVersion: 'rodvieirasilva.github.io/aquifer/v1',
      kind: 'Flag',
      metadata: expect.objectContaining({ name: 'my-flag', namespace: 'default' }),
      spec: { type: 'boolean', default: true, enabled: true, tags: ['beta'] },
    });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it('blocks submit and shows inline errors when required fields are empty', async () => {
    apiMock.mockResolvedValue(flagSchema);

    renderPage(<ResourceEditor kind="Flag" segment="flags" onClose={vi.fn()} />);

    await screen.findByLabelText(/^Name\b/);
    fireEvent.click(screen.getByRole('button', { name: 'Create Flag' }));

    expect(await screen.findByText('name is required')).toBeInTheDocument();
    expect(screen.getByText('type is required')).toBeInTheDocument();
    expect(apiMock).not.toHaveBeenCalledWith('/flags', expect.anything());
  });
});
