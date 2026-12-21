// Manifest <-> stored resource helpers shared by the CRUD pages.

import type { Resource } from './types';

export const API_VERSION = 'rodvieirasilva.github.io/aquifer/v1';

export interface Manifest {
  apiVersion: string;
  kind: string;
  metadata: {
    name: string;
    namespace: string;
    labels?: Record<string, string>;
    [key: string]: unknown;
  };
  spec: Record<string, unknown>;
}

export function emptyManifest(kind: string, namespace = 'default'): Manifest {
  return {
    apiVersion: API_VERSION,
    kind,
    metadata: { name: '', namespace },
    spec: {},
  };
}

export function manifestFromResource(resource: Resource): Manifest {
  const metadata = (resource.metadata ?? {}) as Record<string, unknown>;
  return {
    apiVersion: API_VERSION,
    kind: resource.kind,
    metadata: {
      ...metadata,
      name: resource.name,
      namespace: resource.namespace,
    },
    spec: (resource.spec ?? {}) as Record<string, unknown>,
  };
}

/** Read a dotted path from a JSON value. */
export function getAtPath(value: unknown, path: readonly string[]): unknown {
  let current: unknown = value;
  for (const key of path) {
    if (current === null || typeof current !== 'object') return undefined;
    current = (current as Record<string, unknown>)[key];
  }
  return current;
}

/** Immutably set a dotted path, creating intermediate objects as needed. */
export function setAtPath(value: unknown, path: readonly string[], next: unknown): unknown {
  if (path.length === 0) return next;
  const [head, ...rest] = path;
  const source =
    value !== null && typeof value === 'object' && !Array.isArray(value)
      ? (value as Record<string, unknown>)
      : {};
  const child = setAtPath(source[head], rest, next);
  const result = { ...source };
  if (rest.length > 0 && child === undefined) {
    delete result[head];
  } else {
    result[head] = child;
  }
  return result;
}

/** Delete a dotted path from a JSON object tree. */
export function deleteAtPath(value: unknown, path: readonly string[]): unknown {
  if (path.length === 0) return undefined;
  const [head, ...rest] = path;
  if (value === null || typeof value !== 'object') return value;
  const source = { ...(value as Record<string, unknown>) };
  if (rest.length === 0) {
    delete source[head];
  } else {
    source[head] = deleteAtPath(source[head], rest);
  }
  return source;
}

export function errorAt(errors: Record<string, string>, path: readonly string[]): string | undefined {
  return errors[path.join('.')];
}

/** A one-line preview of a spec for list tables. */
export function specPreview(spec: unknown): string {
  if (spec === null || typeof spec !== 'object') return String(spec ?? '');
  const entries = Object.entries(spec as Record<string, unknown>).filter(
    ([, value]) => value !== undefined && value !== null && value !== '',
  );
  return entries
    .slice(0, 3)
    .map(([key, value]) => `${key}=${Array.isArray(value) ? `[${value.length}]` : String(value)}`)
    .join(' · ');
}
