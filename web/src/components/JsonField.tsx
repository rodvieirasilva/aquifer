// JSON textarea fallback for unions and other schemas the form cannot render.

import { useEffect, useId, useRef, useState } from 'react';

export function JsonField({
  label,
  hint,
  value,
  onChange,
  rows = 6,
}: {
  label: string;
  hint?: string;
  value: unknown;
  onChange: (value: unknown) => void;
  rows?: number;
}) {
  const id = useId();
  const [text, setText] = useState(() => JSON.stringify(value ?? null, null, 2));
  const [error, setError] = useState<string | null>(null);
  // Parent updates caused by our own edit must not reformat the draft.
  const lastEmitted = useRef<unknown>(value);

  useEffect(() => {
    if (value !== lastEmitted.current) {
      lastEmitted.current = value;
      setText(JSON.stringify(value ?? null, null, 2));
      setError(null);
    }
  }, [value]);

  return (
    <div className="space-y-1">
      <label htmlFor={id} className="block text-xs font-medium">
        {label}
      </label>
      <textarea
        id={id}
        rows={rows}
        spellCheck={false}
        className="ui-input custom-scroll font-mono text-xs"
        value={text}
        onChange={(event) => {
          const next = event.target.value;
          setText(next);
          try {
            const parsed = JSON.parse(next);
            lastEmitted.current = parsed;
            setError(null);
            onChange(parsed);
          } catch (err) {
            setError(err instanceof Error ? err.message : String(err));
          }
        }}
      />
      {hint && <p className="ui-text-muted text-[11px]">{hint}</p>}
      {error && <p className="ui-danger text-[11px]">JSON: {error}</p>}
    </div>
  );
}
