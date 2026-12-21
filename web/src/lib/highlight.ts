// Pure tokenizers for the WebUI code editor. Extensible: registerLanguage(id, fn).

export type TokenKind =
  | 'key'
  | 'string'
  | 'number'
  | 'boolean'
  | 'null'
  | 'comment'
  | 'punct'
  | 'value'
  | 'plain';

export interface Token {
  text: string;
  kind: TokenKind;
}

export type Language = 'json' | 'yaml' | 'toml' | 'ini' | 'env' | 'text' | (string & {});
export type Tokenizer = (source: string) => Token[];

export const LANGUAGES: { id: Language; label: string }[] = [
  { id: 'json', label: 'JSON' },
  { id: 'yaml', label: 'YAML' },
  { id: 'toml', label: 'TOML' },
  { id: 'ini', label: 'INI' },
  { id: 'env', label: 'ENV' },
  { id: 'text', label: 'Text' },
];

const tokenizers: Record<string, Tokenizer> = {};

/** Add or replace a language. The editor and the format selector pick it up. */
export function registerLanguage(id: string, tokenizer: Tokenizer): void {
  tokenizers[id] = tokenizer;
}

export function tokenize(source: string, language: Language): Token[] {
  const tokenizer = tokenizers[language] ?? tokenizers.text;
  return tokenizer(source);
}

// ---------------------------------------------------------------- helpers

function splitComment(line: string, markers: string[]): [string, string] {
  let quote: string | null = null;
  for (let i = 0; i < line.length; i++) {
    const ch = line[i];
    if (quote) {
      if (ch === quote && line[i - 1] !== '\\') quote = null;
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
      continue;
    }
    if (markers.includes(ch)) return [line.slice(0, i), line.slice(i)];
  }
  return [line, ''];
}

function findUnquoted(text: string, target: string): number {
  let quote: string | null = null;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (quote) {
      if (ch === quote && text[i - 1] !== '\\') quote = null;
      continue;
    }
    if (ch === '"' || ch === "'") quote = ch;
    else if (ch === target) return i;
  }
  return -1;
}

function classify(text: string): Token {
  const trimmed = text.trimStart();
  if (/^["']/.test(trimmed)) return { text, kind: 'string' };
  if (/^(true|false)\b/i.test(trimmed)) return { text, kind: 'boolean' };
  if (/^(null|~)\b/i.test(trimmed)) return { text, kind: 'null' };
  if (/^-?\d/.test(trimmed)) return { text, kind: 'number' };
  return { text, kind: 'value' };
}

/** Line-oriented tokenizers share newline handling. */
function lines(source: string, classifyLine: (line: string) => Token[]): Token[] {
  const out: Token[] = [];
  for (const part of source.split(/(\n)/)) {
    if (part === '\n') out.push({ text: '\n', kind: 'plain' });
    else if (part) out.push(...classifyLine(part));
  }
  return out;
}

function keyValueLine(line: string, commentMarkers: string[], separators: string): Token[] {
  const [code, comment] = splitComment(line, commentMarkers);
  const tokens: Token[] = [];
  const trimmed = code.trimStart();
  const indent = code.slice(0, code.length - trimmed.length);
  if (indent) tokens.push({ text: indent, kind: 'plain' });

  if (trimmed.startsWith('[')) {
    if (code) tokens.push({ text: code, kind: 'key' });
  } else {
    const separator = separators
      .split('')
      .map((candidate) => findUnquoted(trimmed, candidate))
      .filter((index) => index >= 0)
      .sort((a, b) => a - b)[0];
    if (separator === undefined) {
      if (trimmed) tokens.push({ text: trimmed, kind: 'plain' });
    } else {
      tokens.push({ text: trimmed.slice(0, separator), kind: 'key' });
      tokens.push({ text: trimmed[separator], kind: 'punct' });
      tokens.push(classify(trimmed.slice(separator + 1)));
    }
  }
  if (comment) tokens.push({ text: comment, kind: 'comment' });
  return tokens;
}

// ---------------------------------------------------------------- JSON

export function tokenizeJson(source: string): Token[] {
  const tokens: Token[] = [];
  const push = (text: string, kind: TokenKind) => {
    if (text) tokens.push({ text, kind });
  };
  let i = 0;
  while (i < source.length) {
    const ch = source[i];
    if (/\s/.test(ch)) {
      let j = i;
      while (j < source.length && /\s/.test(source[j])) j++;
      push(source.slice(i, j), 'plain');
      i = j;
      continue;
    }
    if (ch === '"') {
      let j = i + 1;
      while (j < source.length) {
        if (source[j] === '\\') {
          j += 2;
          continue;
        }
        if (source[j] === '"') {
          j++;
          break;
        }
        j++;
      }
      let k = j;
      while (k < source.length && /\s/.test(source[k])) k++;
      push(source.slice(i, j), source[k] === ':' ? 'key' : 'string');
      i = j;
      continue;
    }
    if (ch === '-' || /[0-9]/.test(ch)) {
      let j = i + 1;
      while (j < source.length && /[0-9.eE+-]/.test(source[j])) j++;
      push(source.slice(i, j), 'number');
      i = j;
      continue;
    }
    if (source.startsWith('true', i) || source.startsWith('false', i)) {
      const word = source.startsWith('true', i) ? 'true' : 'false';
      push(word, 'boolean');
      i += word.length;
      continue;
    }
    if (source.startsWith('null', i)) {
      push('null', 'null');
      i += 4;
      continue;
    }
    if ('{}[],:'.includes(ch)) {
      push(ch, 'punct');
      i++;
      continue;
    }
    push(ch, 'plain');
    i++;
  }
  return tokens;
}

// ---------------------------------------------------------------- YAML

export function tokenizeYaml(source: string): Token[] {
  return lines(source, (line) => {
    const [code, comment] = splitComment(line, ['#']);
    const tokens: Token[] = [];
    const trimmed = code.trimStart();
    const indent = code.slice(0, code.length - trimmed.length);
    if (indent) tokens.push({ text: indent, kind: 'plain' });

    let rest = trimmed;
    if (rest.startsWith('---') || rest.startsWith('...')) {
      tokens.push({ text: rest, kind: 'punct' });
      rest = '';
    } else if (rest.startsWith('- ')) {
      tokens.push({ text: '-', kind: 'punct' });
      tokens.push({ text: ' ', kind: 'plain' });
      rest = rest.slice(2);
    }

    const colon = findUnquoted(rest, ':');
    if (colon >= 0) {
      tokens.push({ text: rest.slice(0, colon), kind: 'key' });
      tokens.push({ text: ':', kind: 'punct' });
      const value = rest.slice(colon + 1);
      if (value) tokens.push(classify(value));
    } else if (rest) {
      tokens.push(classify(rest));
    }
    if (comment) tokens.push({ text: comment, kind: 'comment' });
    return tokens;
  });
}

// ---------------------------------------------------------------- TOML / INI

export function tokenizeToml(source: string): Token[] {
  return lines(source, (line) => keyValueLine(line, ['#'], '='));
}

export function tokenizeIni(source: string): Token[] {
  return lines(source, (line) => keyValueLine(line, [';', '#'], '=:'));
}

// ---------------------------------------------------------------- ENV

export function tokenizeEnv(source: string): Token[] {
  return lines(source, (line) => {
    if (line.trimStart().startsWith('#')) return [{ text: line, kind: 'comment' }];
    const eq = line.indexOf('=');
    if (eq === -1) return [{ text: line, kind: 'plain' }];
    const tokens: Token[] = [];
    const rawKey = line.slice(0, eq);
    const exported = rawKey.match(/^(\s*export\s+)(.*)$/);
    if (exported) {
      tokens.push({ text: exported[1], kind: 'plain' });
      tokens.push({ text: exported[2], kind: 'key' });
    } else {
      tokens.push({ text: rawKey, kind: 'key' });
    }
    tokens.push({ text: '=', kind: 'punct' });
    tokens.push({ text: line.slice(eq + 1), kind: 'value' });
    return tokens;
  });
}

// ---------------------------------------------------------------- registry

registerLanguage('json', tokenizeJson);
registerLanguage('yaml', tokenizeYaml);
registerLanguage('toml', tokenizeToml);
registerLanguage('ini', tokenizeIni);
registerLanguage('env', tokenizeEnv);
registerLanguage('text', (source) => [{ text: source, kind: 'plain' }]);

/** Parse a .env draft into a map, for a read-only preview. */
export function parseEnv(source: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const line of source.split('\n')) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    const body = trimmed.startsWith('export ') ? trimmed.slice(7) : trimmed;
    const eq = body.indexOf('=');
    if (eq <= 0) continue;
    const key = body.slice(0, eq).trim();
    let value = body.slice(eq + 1).trim();
    if (
      value.length >= 2 &&
      ((value.startsWith('"') && value.endsWith('"')) ||
        (value.startsWith("'") && value.endsWith("'")))
    ) {
      value = value.slice(1, -1);
    }
    out[key] = value;
  }
  return out;
}
