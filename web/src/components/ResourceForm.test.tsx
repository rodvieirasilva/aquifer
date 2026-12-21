import { fireEvent, screen } from '@testing-library/react';
import { useState } from 'react';
import { describe, expect, it } from 'vitest';
import type { JsonSchema } from '../lib/json-schema';
import { ResourceForm } from './ResourceForm';
import { renderPage } from '../routes/test-utils';

function Harness({ schema }: { schema: JsonSchema }) {
  const [value, setValue] = useState<unknown>({});
  return (
    <div>
      <ResourceForm schema={schema} value={value} onChange={setValue} />
      <pre data-testid="out">{JSON.stringify(value)}</pre>
    </div>
  );
}

const schema: JsonSchema = {
  type: 'object',
  properties: {
    name: { type: 'string', title: 'Name' },
    enabled: { type: 'boolean', title: 'Enabled' },
    mode: { type: 'string', title: 'Mode', enum: ['fast', 'safe'] },
    tags: { type: 'array', items: { type: 'string' }, title: 'Tags' },
    nested: {
      type: 'object',
      title: 'Nested',
      properties: { count: { type: 'integer', title: 'Count' } },
    },
    dynamic: { type: 'object', title: 'Dynamic', additionalProperties: { type: 'string' } },
  },
  patternProperties: { '^x-': {} },
  required: ['name'],
};

function output(): unknown {
  return JSON.parse(screen.getByTestId('out').textContent ?? '{}');
}

describe('ResourceForm', () => {
  it('renders fields from a schema and composes the object', () => {
    renderPage(<Harness schema={schema} />);

    fireEvent.change(screen.getByLabelText(/^Name/), { target: { value: 'alpha' } });
    fireEvent.click(screen.getByRole('switch', { name: 'Enabled' }));
    fireEvent.change(screen.getByLabelText(/^Mode/), { target: { value: 'safe' } });

    fireEvent.click(screen.getByRole('button', { name: 'Add value' }));
    fireEvent.change(screen.getByLabelText('Tags value 1'), { target: { value: 'one' } });

    fireEvent.change(screen.getByLabelText(/^Count/), { target: { value: '3' } });

    // Additional-properties object and x- extensions each get a key/value editor.
    const addButtons = screen.getAllByRole('button', { name: 'Add entry' });
    expect(addButtons).toHaveLength(2);
    fireEvent.click(addButtons[1]);
    fireEvent.change(screen.getByLabelText('Extensions (x- keys) key'), {
      target: { value: 'x-owner' },
    });
    fireEvent.change(screen.getByLabelText('Extensions (x- keys) value for x-owner'), {
      target: { value: 'platform' },
    });

    expect(output()).toEqual({
      name: 'alpha',
      enabled: true,
      mode: 'safe',
      tags: ['one'],
      nested: { count: 3 },
      'x-owner': 'platform',
    });
  });

  it('falls back to a JSON textarea for unions', () => {
    renderPage(
      <Harness
        schema={{
          type: 'object',
          properties: {
            condition: {
              title: 'Condition',
              oneOf: [{ type: 'object' }, { type: 'string' }],
            },
          },
        }}
      />,
    );

    fireEvent.change(screen.getByLabelText(/^Condition/), {
      target: { value: '{"type":"time_window","start":"09:00","end":"17:00"}' },
    });

    expect(output()).toEqual({
      condition: { type: 'time_window', start: '09:00', end: '17:00' },
    });
  });

  it('shows a JSON parse error until the text is valid', () => {
    renderPage(
      <Harness
        schema={{ type: 'object', properties: { data: { title: 'Data', oneOf: [] } } }}
      />,
    );

    fireEvent.change(screen.getByLabelText(/^Data/), { target: { value: '{nope' } });
    expect(screen.getByText(/JSON:/)).toBeInTheDocument();
  });
});
