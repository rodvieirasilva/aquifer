// Minimal JSON Schema support for the generated resource forms. Only what the
// Aquifer manifest schemas use: objects, primitives, enums, string maps,
// arrays and oneOf fallbacks.

export interface JsonSchema {
  $ref?: string;
  $defs?: Record<string, JsonSchema>;
  type?: string | string[];
  title?: string;
  description?: string;
  default?: unknown;
  enum?: unknown[];
  const?: unknown;
  properties?: Record<string, JsonSchema>;
  required?: string[];
  items?: JsonSchema;
  additionalProperties?: boolean | JsonSchema;
  patternProperties?: Record<string, JsonSchema>;
  oneOf?: JsonSchema[];
  anyOf?: JsonSchema[];
  [key: string]: unknown;
}

/** Follow `$ref` pointers inside the same document. */
export function resolveRef(schema: JsonSchema | undefined, root: JsonSchema, depth = 0): JsonSchema {
  if (!schema?.$ref || depth > 8) return schema ?? {};
  const name = schema.$ref.replace('#/$defs/', '');
  const target = root.$defs?.[name] ?? root.properties?.[name];
  return target ? resolveRef(target, root, depth + 1) : schema;
}

/** The effective JSON type of a schema, ignoring `null` in type arrays. */
export function schemaType(schema: JsonSchema | undefined, root: JsonSchema): string | undefined {
  const resolved = resolveRef(schema, root);
  if (resolved.oneOf || resolved.anyOf) return 'union';
  if (resolved.enum) return 'enum';
  const type = Array.isArray(resolved.type) ? resolved.type.find((t) => t !== 'null') : resolved.type;
  if (type) return type;
  if (resolved.properties || resolved.additionalProperties || resolved.patternProperties) return 'object';
  if (resolved.items) return 'array';
  return undefined;
}

export function fieldTitle(name: string, schema: JsonSchema, root: JsonSchema): string {
  const resolved = resolveRef(schema, root);
  return resolved.title ?? name.replace(/[_.-]+/g, ' ');
}

/** A value a fresh form starts with, honoring schema defaults recursively. */
export function defaultsFor(schema: JsonSchema, root: JsonSchema = schema): unknown {
  const resolved = resolveRef(schema, root);
  if (resolved.default !== undefined) return structuredClone(resolved.default);
  const type = schemaType(resolved, root);
  if (type === 'object') {
    const value: Record<string, unknown> = {};
    for (const [key, child] of Object.entries(resolved.properties ?? {})) {
      const childDefault = defaultsFor(child, root);
      if (childDefault !== undefined) value[key] = childDefault;
    }
    return Object.keys(value).length > 0 ? value : undefined;
  }
  return undefined;
}

/** Empty strings, null, empty arrays and objects count as "not filled in". */
export function isEmptyValue(value: unknown): boolean {
  if (value === undefined || value === null || value === '') return true;
  if (Array.isArray(value)) return value.length === 0;
  if (typeof value === 'object') return Object.keys(value as object).length === 0;
  return false;
}

function join(path: string, key: string): string {
  return path ? `${path}.${key}` : key;
}

/**
 * Required/type/enum checks for the fields a form shows. Errors are keyed by
 * dotted path (`spec.rules.0.value`) so the renderer can show them inline.
 */
export function validateValue(
  schema: JsonSchema,
  value: unknown,
  root: JsonSchema = schema,
  path = '',
): Record<string, string> {
  const resolved = resolveRef(schema, root);
  const errors: Record<string, string> = {};
  if (value === undefined) {
    if (path && (schema as JsonSchema)?.default === undefined) return errors;
    return errors;
  }
  const type = schemaType(resolved, root);
  if (type === 'object' && typeof value === 'object' && value !== null && !Array.isArray(value)) {
    const object = value as Record<string, unknown>;
    for (const key of resolved.required ?? []) {
      if (isEmptyValue(object[key])) errors[join(path, key)] = `${key} is required`;
    }
    for (const [key, child] of Object.entries(resolved.properties ?? {})) {
      Object.assign(errors, validateValue(child, object[key], root, join(path, key)));
    }
    for (const [key, child] of Object.entries(resolved.patternProperties ?? {})) {
      const pattern = new RegExp(key);
      for (const [entryKey, entryValue] of Object.entries(object)) {
        if (pattern.test(entryKey)) {
          Object.assign(errors, validateValue(child, entryValue, root, join(path, entryKey)));
        }
      }
    }
    if (resolved.additionalProperties === false) {
      const known = new Set(Object.keys(resolved.properties ?? {}));
      const patterns = Object.keys(resolved.patternProperties ?? {}).map((p) => new RegExp(p));
      for (const key of Object.keys(object)) {
        if (!known.has(key) && !patterns.some((pattern) => pattern.test(key))) {
          errors[join(path, key)] = `unknown field "${key}"`;
        }
      }
    }
    if (resolved.additionalProperties && typeof resolved.additionalProperties === 'object') {
      const known = new Set(Object.keys(resolved.properties ?? {}));
      for (const [key, child] of Object.entries(object)) {
        if (!known.has(key)) {
          Object.assign(
            errors,
            validateValue(resolved.additionalProperties, child, root, join(path, key)),
          );
        }
      }
    }
  } else if (type === 'array' && Array.isArray(value)) {
    value.forEach((entry, index) => {
      Object.assign(
        errors,
        validateValue(resolved.items ?? {}, entry, root, join(path, String(index))),
      );
    });
  } else if (type === 'string' && typeof value !== 'string') {
    errors[path] = 'expected text';
  } else if ((type === 'number' || type === 'integer') && typeof value !== 'number') {
    errors[path] = 'expected a number';
  } else if (type === 'boolean' && typeof value !== 'boolean') {
    errors[path] = 'expected true or false';
  }
  if (resolved.enum && !resolved.enum.includes(value)) {
    errors[path] = `must be one of ${resolved.enum.map(String).join(', ')}`;
  }
  return errors;
}
