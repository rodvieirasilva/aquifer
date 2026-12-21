// Key/value editor for string maps (`labels`, `attributes`, `headers`) and for
// `x-` metadata extensions.

import { useId } from 'react';

function display(value: unknown): string {
  return typeof value === 'string' ? value : JSON.stringify(value);
}

function looseParse(text: string): unknown {
  const trimmed = text.trim();
  if (trimmed !== '') {
    try {
      const parsed = JSON.parse(trimmed);
      if (typeof parsed !== 'string') return parsed;
    } catch {
      // plain text is a string value
    }
  }
  return text;
}

export function KeyValueEditor({
  label,
  hint,
  entries,
  onChange,
  valueKind = 'string',
  keyPattern,
  keyHint,
  errors = {},
}: {
  label: string;
  hint?: string;
  entries: Record<string, unknown>;
  onChange: (entries: Record<string, unknown>) => void;
  valueKind?: 'string' | 'json';
  keyPattern?: RegExp;
  keyHint?: string;
  /** Errors keyed by entry key, as produced by validateValue. */
  errors?: Record<string, string>;
}) {
  const id = useId();
  const rows = Object.entries(entries);

  const rename = (from: string, to: string) => {
    const next: Record<string, unknown> = {};
    for (const [key, value] of Object.entries(entries)) {
      if (key === from) next[to] = value;
      else next[key] = value;
    }
    onChange(next);
  };

  const add = () => {
    const base = keyPattern ? 'x-new' : 'new-key';
    let key = base;
    let index = 1;
    while (key in entries) key = `${base}-${index++}`;
    onChange({ ...entries, [key]: '' });
  };

  return (
    <div className="space-y-1">
      <span className="block text-xs font-medium">{label}</span>
      <div className="space-y-2" id={id}>
        {rows.length === 0 && <p className="ui-text-muted text-[11px]">No entries.</p>}
        {rows.map(([key, value]) => {
          const patternError =
            keyPattern && key !== '' && !keyPattern.test(key)
              ? `key must match ${keyPattern}`
              : undefined;
          return (
            <div key={key} className="space-y-1">
              <div className="flex items-center gap-2">
                <input
                  aria-label={`${label} key`}
                  className="ui-input w-40 font-mono text-xs"
                  value={key}
                  onChange={(event) => rename(key, event.target.value)}
                />
                <input
                  aria-label={`${label} value for ${key}`}
                  className="ui-input font-mono text-xs"
                  value={display(value)}
                  onChange={(event) =>
                    onChange({
                      ...entries,
                      [key]:
                        valueKind === 'string' ? event.target.value : looseParse(event.target.value),
                    })
                  }
                />
                <button
                  type="button"
                  className="ui-btn-ghost"
                  aria-label={`remove ${label} ${key}`}
                  onClick={() => {
                    const next = { ...entries };
                    delete next[key];
                    onChange(next);
                  }}
                >
                  Remove
                </button>
              </div>
              {(patternError ?? errors[key]) && (
                <p className="ui-danger text-[11px]">{patternError ?? errors[key]}</p>
              )}
            </div>
          );
        })}
        <button type="button" className="ui-btn-ghost" onClick={add}>
          Add entry
        </button>
      </div>
      {hint && <p className="ui-text-muted text-[11px]">{hint}</p>}
      {keyHint && <p className="ui-text-muted text-[11px]">{keyHint}</p>}
    </div>
  );
}
