import { afterEach, describe, expect, it, vi } from 'vitest';
import { applyTheme, initTheme } from './theme';

afterEach(() => {
  localStorage.clear();
  vi.unstubAllGlobals();
  delete document.documentElement.dataset.theme;
});

describe('theme', () => {
  it('uses the stored value first', () => {
    localStorage.setItem('aquifer-theme', 'light');
    vi.stubGlobal('matchMedia', vi.fn().mockReturnValue({ matches: true }));
    expect(initTheme()).toBe('light');
    expect(document.documentElement.dataset.theme).toBe('light');
  });

  it('falls back to the OS preference', () => {
    vi.stubGlobal('matchMedia', vi.fn().mockReturnValue({ matches: true }));
    expect(initTheme()).toBe('dark');
  });

  it('persists explicit choices', () => {
    applyTheme('light');
    expect(localStorage.getItem('aquifer-theme')).toBe('light');
    expect(document.documentElement.dataset.theme).toBe('light');
  });
});
