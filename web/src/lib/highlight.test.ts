import { describe, expect, it } from 'vitest';
import { LANGUAGES, parseEnv, registerLanguage, tokenize } from './highlight';

describe('tokenize', () => {
  it('distinguishes JSON keys from string values', () => {
    const tokens = tokenize('{"name": "aquifer", "n": 2, "on": true, "x": null}', 'json');
    const kinds = tokens.map((t) => `${t.kind}:${t.text}`);
    expect(kinds).toContain('key:"name"');
    expect(kinds).toContain('string:"aquifer"');
    expect(kinds).toContain('number:2');
    expect(kinds).toContain('boolean:true');
    expect(kinds).toContain('null:null');
    expect(kinds).toContain('punct:{');
  });

  it('handles escaped quotes', () => {
    const tokens = tokenize('{"a": "x\\"y"}', 'json');
    expect(tokens.some((t) => t.kind === 'string' && t.text === '"x\\"y"')).toBe(true);
  });

  it('highlights env files', () => {
    const tokens = tokenize('# comment\nexport APP__DB="x"\nPLAIN=y\n', 'env');
    expect(tokens[0]).toEqual({ text: '# comment', kind: 'comment' });
    expect(tokens).toEqual(
      expect.arrayContaining([
        { text: 'export ', kind: 'plain' },
        { text: 'APP__DB', kind: 'key' },
        { text: '=', kind: 'punct' },
        { text: '"x"', kind: 'value' },
        { text: 'PLAIN', kind: 'key' },
        { text: 'y', kind: 'value' },
      ]),
    );
  });

  it('falls back to plain text', () => {
    expect(tokenize('hello', 'text')).toEqual([{ text: 'hello', kind: 'plain' }]);
  });

  it('highlights YAML', () => {
    const tokens = tokenize('server:\n  bind: "127.0.0.1" # local\n', 'yaml');
    expect(tokens).toEqual(
      expect.arrayContaining([
        { text: 'server', kind: 'key' },
        { text: ':', kind: 'punct' },
        { text: 'bind', kind: 'key' },
        { text: ' "127.0.0.1" ', kind: 'string' },
        { text: '# local', kind: 'comment' },
      ]),
    );
  });

  it('highlights TOML and INI sections and pairs', () => {
    const toml = tokenize('[server]\nbind = "127.0.0.1"\n', 'toml');
    expect(toml).toEqual(
      expect.arrayContaining([
        { text: '[server]', kind: 'key' },
        { text: 'bind ', kind: 'key' },
        { text: '=', kind: 'punct' },
        { text: ' "127.0.0.1"', kind: 'string' },
      ]),
    );
    const ini = tokenize('[main]\nkey=value ; note\n', 'ini');
    expect(ini).toEqual(
      expect.arrayContaining([
        { text: '[main]', kind: 'key' },
        { text: 'key', kind: 'key' },
        { text: 'value ', kind: 'value' },
        { text: '; note', kind: 'comment' },
      ]),
    );
  });

  it('is extensible', () => {
    registerLanguage('csv-test', (source) =>
      source.split(',').map((text) => ({ text, kind: 'value' as const })),
    );
    expect(tokenize('a,b', 'csv-test')).toHaveLength(2);
    expect(LANGUAGES.map((l) => l.id)).toEqual(
      expect.arrayContaining(['json', 'yaml', 'toml', 'ini', 'env', 'text']),
    );
  });
});

describe('parseEnv', () => {
  it('parses exports, comments and quotes', () => {
    expect(parseEnv('# c\nexport A=1\nB="two"\nbad\nC=\'three\'\n')).toEqual({
      A: '1',
      B: 'two',
      C: 'three',
    });
  });
});
