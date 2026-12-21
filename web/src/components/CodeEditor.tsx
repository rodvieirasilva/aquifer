import { useRef } from 'react';
import { type Language, type Token, tokenize } from '../lib/highlight';

const colors: Record<Token['kind'], string> = {
  key: 'text-sky-300',
  string: 'text-emerald-300',
  number: 'text-amber-300',
  boolean: 'text-violet-300',
  null: 'text-rose-300',
  comment: 'text-slate-500 italic',
  punct: 'text-slate-400',
  value: 'text-emerald-200',
  plain: 'text-slate-100',
};

export function CodeEditor({
  value,
  onChange,
  language,
  height = '16rem',
  readOnly = false,
  ariaLabel = 'code editor',
}: {
  value: string;
  onChange: (value: string) => void;
  language: Language;
  height?: string;
  readOnly?: boolean;
  ariaLabel?: string;
}) {
  const preRef = useRef<HTMLPreElement>(null);
  const tokens = tokenize(value, language);

  return (
    <div
      className="relative overflow-hidden rounded-lg border border-slate-700 bg-slate-950 font-mono text-xs leading-5"
      style={{ height }}
    >
      <pre
        ref={preRef}
        aria-hidden="true"
        className="pointer-events-none m-0 h-full overflow-hidden whitespace-pre p-3 text-slate-100"
      >
        {tokens.map((token, index) => (
          <span key={index} className={colors[token.kind]}>
            {token.text}
          </span>
        ))}
      </pre>
      <textarea
        aria-label={ariaLabel}
        className="absolute inset-0 h-full w-full resize-none overflow-auto whitespace-pre bg-transparent p-3 font-mono text-xs leading-5 text-transparent caret-white outline-none"
        spellCheck={false}
        autoCapitalize="off"
        autoCorrect="off"
        readOnly={readOnly}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        onScroll={(event) => {
          if (preRef.current) {
            preRef.current.scrollTop = event.currentTarget.scrollTop;
            preRef.current.scrollLeft = event.currentTarget.scrollLeft;
          }
        }}
      />
    </div>
  );
}
