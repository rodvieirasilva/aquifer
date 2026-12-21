// Primitive form controls used by the schema-driven ResourceForm.

import type { ReactNode } from 'react';
import { useId } from 'react';

function Row({
  label,
  hint,
  error,
  htmlFor,
  required,
  children,
}: {
  label: string;
  hint?: string;
  error?: string;
  htmlFor?: string;
  required?: boolean;
  children: ReactNode;
}) {
  return (
    <div className="space-y-1">
      <label htmlFor={htmlFor} className="block text-xs font-medium">
        {label}
        {required && <span className="ui-danger"> *</span>}
      </label>
      {children}
      {hint && <p className="ui-text-muted text-[11px]">{hint}</p>}
      {error && <p className="ui-danger text-[11px]">{error}</p>}
    </div>
  );
}

export function TextField({
  label,
  hint,
  value,
  onChange,
  error,
  required,
  placeholder,
  mono,
}: {
  label: string;
  hint?: string;
  value: string;
  onChange: (value: string) => void;
  error?: string;
  required?: boolean;
  placeholder?: string;
  mono?: boolean;
}) {
  const id = useId();
  return (
    <Row label={label} hint={hint} error={error} htmlFor={id} required={required}>
      <input
        id={id}
        className={`ui-input ${mono ? 'font-mono text-xs' : ''}`}
        value={value}
        placeholder={placeholder}
        onChange={(event) => onChange(event.target.value)}
      />
    </Row>
  );
}

export function NumberField({
  label,
  hint,
  value,
  onChange,
  error,
  required,
  integer,
}: {
  label: string;
  hint?: string;
  value: number | undefined;
  onChange: (value: number | undefined) => void;
  error?: string;
  required?: boolean;
  integer?: boolean;
}) {
  const id = useId();
  return (
    <Row label={label} hint={hint} error={error} htmlFor={id} required={required}>
      <input
        id={id}
        type="number"
        step={integer ? 1 : 'any'}
        className="ui-input"
        value={value ?? ''}
        onChange={(event) => {
          const raw = event.target.value;
          if (raw === '') return onChange(undefined);
          const parsed = integer ? Number.parseInt(raw, 10) : Number.parseFloat(raw);
          onChange(Number.isNaN(parsed) ? undefined : parsed);
        }}
      />
    </Row>
  );
}

export function BooleanField({
  label,
  hint,
  value,
  onChange,
  error,
}: {
  label: string;
  hint?: string;
  value: boolean;
  onChange: (value: boolean) => void;
  error?: string;
}) {
  const id = useId();
  return (
    <Row label={label} hint={hint} error={error} htmlFor={id}>
      <span className="flex items-center gap-2">
        <input
          id={id}
          type="checkbox"
          role="switch"
          aria-checked={value}
          className="h-4 w-4 rounded border-slate-300 accent-blue-600"
          checked={value}
          onChange={(event) => onChange(event.target.checked)}
        />
        <span className="ui-text-muted text-xs">{value ? 'on' : 'off'}</span>
      </span>
    </Row>
  );
}

export function EnumField({
  label,
  hint,
  value,
  options,
  onChange,
  error,
  required,
}: {
  label: string;
  hint?: string;
  value: unknown;
  options: unknown[];
  onChange: (value: unknown) => void;
  error?: string;
  required?: boolean;
}) {
  const id = useId();
  return (
    <Row label={label} hint={hint} error={error} htmlFor={id} required={required}>
      <select
        id={id}
        className="ui-input"
        value={value === undefined ? '' : String(value)}
        onChange={(event) => {
          const raw = event.target.value;
          if (raw === '') return onChange(undefined);
          const match = options.find((option) => String(option) === raw);
          onChange(match ?? raw);
        }}
      >
        <option value="">(unset)</option>
        {options.map((option) => (
          <option key={String(option)} value={String(option)}>
            {String(option)}
          </option>
        ))}
      </select>
    </Row>
  );
}

export function StringListField({
  label,
  hint,
  values,
  onChange,
  error,
  itemLabel = 'value',
  placeholder,
}: {
  label: string;
  hint?: string;
  values: string[];
  onChange: (values: string[]) => void;
  error?: string;
  itemLabel?: string;
  placeholder?: string;
}) {
  const id = useId();
  return (
    <Row label={label} hint={hint} error={error}>
      <div className="space-y-2" id={id}>
        {values.map((value, index) => (
          <div key={index} className="flex items-center gap-2">
            <input
              aria-label={`${label} ${itemLabel} ${index + 1}`}
              className="ui-input font-mono text-xs"
              value={value}
              placeholder={placeholder}
              onChange={(event) => {
                const next = [...values];
                next[index] = event.target.value;
                onChange(next);
              }}
            />
            <button
              type="button"
              className="ui-btn-ghost"
              aria-label={`remove ${label} ${itemLabel} ${index + 1}`}
              onClick={() => onChange(values.filter((_, position) => position !== index))}
            >
              Remove
            </button>
          </div>
        ))}
        <button type="button" className="ui-btn-ghost" onClick={() => onChange([...values, ''])}>
          Add {itemLabel}
        </button>
      </div>
    </Row>
  );
}
