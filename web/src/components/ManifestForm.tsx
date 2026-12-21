import { useQueryClient } from '@tanstack/react-query';
import { Check, ChevronDown, Play } from 'lucide-react';
import { useState } from 'react';
import { api } from '../lib/api';
import { LANGUAGES, type Language } from '../lib/highlight';
import { CodeEditor } from './CodeEditor';

/** JSON manifest editor. The API accepts the same Manifest shape as the CLI. */
export function ManifestForm({
  kind,
  template,
  hint,
}: {
  kind: string;
  template: string;
  hint?: string;
}) {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState(template);
  const [language, setLanguage] = useState<Language>('json');
  const [status, setStatus] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const queryClient = useQueryClient();

  let parseError: string | null = null;
  if (language === 'json') {
    try {
      JSON.parse(text);
    } catch (err) {
      parseError = err instanceof Error ? err.message : String(err);
    }
  }

  const submit = async () => {
    setError(null);
    setStatus(null);
    try {
      const manifest = JSON.parse(text);
      await api(`/resources/${kind}`, { method: 'POST', body: JSON.stringify(manifest) });
      setStatus(`applied ${kind}`);
      await queryClient.invalidateQueries();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="ui-card">
      <button
        type="button"
        className="flex w-full items-center justify-between gap-2 px-4 py-3 text-left text-sm font-medium"
        onClick={() => setOpen((value) => !value)}
        aria-expanded={open}
      >
        <span className="flex items-center gap-2">
          <ChevronDown size={16} className={open ? 'rotate-180 transition' : 'transition'} />
          Apply {kind} manifest
        </span>
        {hint && <span className="ui-text-muted hidden text-xs sm:block">{hint}</span>}
      </button>
      {open && (
        <div className="space-y-2 border-t border-slate-200 p-4 dark:border-slate-800">
          <div className="flex items-center justify-between gap-2">
            <span className="ui-text-muted text-xs">Format</span>
            <select
              aria-label="editor format"
              className="ui-input w-28"
              value={language}
              onChange={(event) => setLanguage(event.target.value as Language)}
            >
              {LANGUAGES.map((entry) => (
                <option key={entry.id} value={entry.id}>
                  {entry.label}
                </option>
              ))}
            </select>
          </div>
          <CodeEditor
            value={text}
            onChange={setText}
            language={language}
            height="18rem"
            ariaLabel={`${kind} manifest editor`}
          />
          {language !== 'json' && (
            <p className="ui-text-muted text-xs">
              ENV, YAML, TOML, INI and Text are for drafting and highlighting; Apply needs a JSON manifest.
            </p>
          )}
          {parseError && <p className="ui-danger text-xs">JSON: {parseError}</p>}
          <div className="flex flex-wrap items-center gap-3">
            <button
              type="button"
              className="ui-btn-primary"
              disabled={language !== 'json' || parseError !== null}
              onClick={() => void submit()}
            >
              <Play size={14} /> Apply
            </button>
            {status && (
              <span className="flex items-center gap-1 text-xs text-emerald-600 dark:text-emerald-400">
                <Check size={14} /> {status}
              </span>
            )}
            {error && <span className="ui-danger text-xs">{error}</span>}
          </div>
        </div>
      )}
    </div>
  );
}
