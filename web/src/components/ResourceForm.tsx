// Schema-driven form: renders Aquifer spec schemas as accessible fields.
// Unsupported shapes (unions, free-form JSON) fall back to a JSON textarea.

import type { JsonSchema } from '../lib/json-schema';
import { fieldTitle, resolveRef, schemaType } from '../lib/json-schema';
import { errorAt, setAtPath } from '../lib/manifest';
import { BooleanField, EnumField, NumberField, StringListField, TextField } from './FormFields';
import { JsonField } from './JsonField';
import { KeyValueEditor } from './KeyValueEditor';

export function ResourceForm({
  schema,
  value,
  onChange,
  errors = {},
}: {
  schema: JsonSchema;
  value: unknown;
  onChange: (value: unknown) => void;
  errors?: Record<string, string>;
}) {
  return (
    <SchemaFields
      name="value"
      schema={schema}
      root={schema}
      value={value}
      onChange={onChange}
      path={[]}
      errors={errors}
      top
    />
  );
}

function matches(value: string, patterns: Record<string, JsonSchema>): string | undefined {
  return Object.keys(patterns).find((pattern) => new RegExp(pattern).test(value));
}

function SchemaFields({
  name,
  schema,
  root,
  value,
  onChange,
  path,
  errors,
  required,
  top = false,
}: {
  name: string;
  schema: JsonSchema;
  root: JsonSchema;
  value: unknown;
  onChange: (value: unknown) => void;
  path: string[];
  errors: Record<string, string>;
  required?: boolean;
  top?: boolean;
}) {
  const resolved = resolveRef(schema, root);
  const type = schemaType(resolved, root);
  const label = fieldTitle(name, resolved, root);
  const hint = resolved.description;
  const error = errorAt(errors, path);

  if (type === 'object') {
    const object =
      value !== null && typeof value === 'object' && !Array.isArray(value)
        ? (value as Record<string, unknown>)
        : {};
    const properties = resolved.properties ?? {};
    const patterns = resolved.patternProperties ?? {};
    const patternEntries = Object.entries(object).filter(
      ([key]) => !(key in properties) && matches(key, patterns),
    );
    const freeForm =
      Object.keys(properties).length === 0 &&
      Object.keys(patterns).length === 0 &&
      resolved.additionalProperties !== false &&
      resolved.additionalProperties !== undefined;

    if (freeForm) {
      const valueSchema =
        typeof resolved.additionalProperties === 'object'
          ? resolveRef(resolved.additionalProperties, root)
          : undefined;
      return (
        <KeyValueEditor
          label={label}
          hint={hint}
          entries={object}
          valueKind={schemaType(valueSchema, root) === 'string' ? 'string' : 'json'}
          onChange={(next) => onChange(next)}
          errors={Object.fromEntries(
            Object.keys(object).map((key) => [key, errorAt(errors, [...path, key]) ?? '']),
          )}
        />
      );
    }

    return (
      <fieldset
        className={
          top
            ? 'space-y-4'
            : 'space-y-3 rounded-lg border border-slate-200 p-3 dark:border-slate-800'
        }
      >
        {!top && (
          <legend className="px-1 text-xs font-semibold tracking-wide uppercase">{label}</legend>
        )}
        {Object.entries(properties).map(([key, child]) => (
          <SchemaFields
            key={key}
            name={key}
            schema={child}
            root={root}
            value={object[key]}
            onChange={(next) => onChange(setAtPath(object, [key], next))}
            path={[...path, key]}
            errors={errors}
            required={(resolved.required ?? []).includes(key)}
          />
        ))}
        {Object.entries(patterns).map(([pattern, child]) => {
          const matching = Object.fromEntries(
            patternEntries.filter(([key]) => new RegExp(pattern).test(key)),
          );
          if (pattern !== '^x-' && Object.keys(matching).length === 0) return null;
          return (
            <KeyValueEditor
              key={pattern}
              label={pattern === '^x-' ? 'Extensions (x- keys)' : `Entries matching ${pattern}`}
              hint={pattern === '^x-' ? 'Free-form metadata such as x-owner or x-cost-center.' : hint}
              entries={matching}
              keyPattern={pattern === '^x-' ? /^x-/ : new RegExp(pattern)}
              keyHint={pattern === '^x-' ? 'Keys must start with x-.' : undefined}
              valueKind={schemaType(child, root) === 'string' ? 'string' : 'json'}
              onChange={(next) => {
                const base = { ...object };
                for (const key of Object.keys(base)) {
                  if (new RegExp(pattern).test(key)) delete base[key];
                }
                onChange({ ...base, ...next });
              }}
              errors={Object.fromEntries(
                Object.keys(matching).map((key) => [
                  key,
                  errorAt(errors, [...path, key]) ?? '',
                ]),
              )}
            />
          );
        })}
      </fieldset>
    );
  }

  if (type === 'array') {
    const items = value as unknown[] | undefined;
    const itemSchema = resolved.items ?? {};
    const itemType = schemaType(itemSchema, root);
    if (itemType === 'string' || itemType === undefined) {
      return (
        <StringListField
          label={label}
          hint={hint}
          error={error}
          values={(items ?? []).map((entry) => String(entry))}
          onChange={(next) => onChange(next)}
        />
      );
    }
    return (
      <fieldset className="space-y-2 rounded-lg border border-slate-200 p-3 dark:border-slate-800">
        <legend className="px-1 text-xs font-semibold tracking-wide uppercase">{label}</legend>
        {(items ?? []).map((entry, index) => (
          <div key={index} className="flex items-start gap-2">
            <div className="min-w-0 flex-1">
              <SchemaFields
                name={`item ${index + 1}`}
                schema={itemSchema}
                root={root}
                value={entry}
                onChange={(next) => {
                  const list = [...(items ?? [])];
                  list[index] = next;
                  onChange(list);
                }}
                path={[...path, String(index)]}
                errors={errors}
              />
            </div>
            <button
              type="button"
              className="ui-btn-ghost"
              aria-label={`remove ${label} item ${index + 1}`}
              onClick={() => onChange((items ?? []).filter((_, position) => position !== index))}
            >
              Remove
            </button>
          </div>
        ))}
        <button type="button" className="ui-btn-ghost" onClick={() => onChange([...(items ?? []), {}])}>
          Add item
        </button>
        {error && <p className="ui-danger text-[11px]">{error}</p>}
      </fieldset>
    );
  }

  if (resolved.enum) {
    return (
      <EnumField
        label={label}
        hint={hint}
        required={required}
        error={error}
        value={value}
        options={resolved.enum}
        onChange={onChange}
      />
    );
  }

  switch (type) {
    case 'boolean':
      return (
        <BooleanField
          label={label}
          hint={hint}
          error={error}
          value={value === true}
          onChange={onChange}
        />
      );
    case 'number':
    case 'integer':
      return (
        <NumberField
          label={label}
          hint={hint}
          required={required}
          error={error}
          integer={type === 'integer'}
          value={typeof value === 'number' ? value : undefined}
          onChange={onChange}
        />
      );
    case 'string':
      return (
        <TextField
          label={label}
          hint={hint}
          required={required}
          error={error}
          value={typeof value === 'string' ? value : ''}
          onChange={onChange}
          mono
        />
      );
    default:
      return (
        <JsonField
          label={label}
          hint={hint ?? 'Advanced: edit as JSON.'}
          value={value}
          onChange={onChange}
        />
      );
  }
}
