// Renders backend-described fields (FieldSpec[]) for source and channel params.
// Non-secret values go into `values` (params). Secret fields never hold their value
// in params: edits go into `secrets` and are submitted separately.

import type { FieldSpec } from "../lib/types";
import { ChipInput } from "./forms/ChipInput";
import { NumberInput } from "./forms/controls";
import { Label } from "./forms/layout";
import { SecretInput } from "./forms/SecretInput";
import { Input, NativeSelect, Switch, Textarea, cx } from "./ui";

export interface DynamicFormProps {
  fields: FieldSpec[];
  values: Record<string, unknown>;
  onChange: (values: Record<string, unknown>) => void;
  /** Pending secret edits: key -> new value ("" clears the stored one). */
  secrets?: Record<string, string>;
  onSecretsChange?: (secrets: Record<string, string>) => void;
  /** Keys of secret fields that already have a stored value. */
  storedSecrets?: string[];
  className?: string;
}

export function DynamicForm({ fields, values, onChange, secrets = {}, onSecretsChange, storedSecrets = [], className }: DynamicFormProps) {
  const set = (key: string, v: unknown) => onChange({ ...values, [key]: v });

  const setSecret = (key: string, v: string | undefined) => {
    const next = { ...secrets };
    if (v === undefined) delete next[key];
    else next[key] = v;
    onSecretsChange?.(next);
  };

  if (!fields.length) {
    return <p className="text-[12.5px] text-muted">Nothing to configure.</p>;
  }

  return (
    <div className={cx("space-y-4", className)}>
      {fields.map((f) => {
        const id = `df-${f.key}`;
        if (f.kind === "bool") {
          return (
            <div key={f.key} className="flex items-start justify-between gap-6">
              <div>
                <div className="text-[12.5px] font-medium text-fg">{f.label}</div>
                {f.help && <div className="mt-0.5 text-xs text-muted">{f.help}</div>}
              </div>
              <Switch checked={Boolean(values[f.key] ?? f.default)} onChange={(v) => set(f.key, v)} />
            </div>
          );
        }
        return (
          <div key={f.key}>
            <Label htmlFor={id} required={f.required}>
              {f.label}
            </Label>
            {f.secret ? (
              <SecretInput
                stored={storedSecrets.includes(f.key)}
                value={secrets[f.key]}
                onChange={(v) => setSecret(f.key, v)}
                placeholder={f.placeholder}
              />
            ) : (
              <FieldControl id={id} field={f} value={values[f.key]} onChange={(v) => set(f.key, v)} />
            )}
            {f.help && <div className="mt-1 text-xs leading-relaxed text-muted">{f.help}</div>}
          </div>
        );
      })}
    </div>
  );
}

function FieldControl({ id, field: f, value, onChange }: { id: string; field: FieldSpec; value: unknown; onChange: (v: unknown) => void }) {
  switch (f.kind) {
    case "textarea":
      return <Textarea id={id} value={asString(value)} placeholder={f.placeholder} onChange={(e) => onChange(e.target.value)} rows={4} />;
    case "password":
      return <Input id={id} type="password" autoComplete="off" value={asString(value)} placeholder={f.placeholder} onChange={(e) => onChange(e.target.value)} />;
    case "number":
      return <NumberInput value={typeof value === "number" ? value : Number(value ?? f.default ?? 0)} onChange={onChange} className="w-36" />;
    case "select": {
      const options = f.required ? f.options : [{ value: "", label: "—" }, ...f.options];
      return <NativeSelect value={asString(value)} onChange={onChange} options={options} />;
    }
    case "list": {
      const list = asList(value);
      if (isLineList(f)) {
        return (
          <Textarea
            id={id}
            value={list.join("\n")}
            placeholder={f.placeholder || "One per line"}
            spellCheck={false}
            className="font-mono text-[12px]"
            rows={4}
            onChange={(e) => onChange(e.target.value.split("\n"))}
            onBlur={(e) => onChange(e.target.value.split("\n").map((s) => s.trim()).filter(Boolean))}
          />
        );
      }
      return <ChipInput value={list} onChange={onChange} placeholder={f.placeholder || "Type and press Enter"} />;
    }
    case "url":
      return <Input id={id} type="url" spellCheck={false} value={asString(value)} placeholder={f.placeholder} onChange={(e) => onChange(e.target.value.trim())} className="font-mono text-[12.5px]" />;
    default:
      return <Input id={id} value={asString(value)} placeholder={f.placeholder} onChange={(e) => onChange(e.target.value)} />;
  }
}

/** Lists of long values (feed URLs, queries) read better one per line than as chips. */
function isLineList(f: FieldSpec): boolean {
  return /url|feed|link|quer|path/i.test(f.key) || f.placeholder.includes("\n");
}

function asString(v: unknown): string {
  if (v == null) return "";
  return typeof v === "string" ? v : String(v);
}

function asList(v: unknown): string[] {
  if (Array.isArray(v)) return v.map(String);
  if (typeof v === "string") return v.split(/\n|,/).map((s) => s.trim()).filter(Boolean);
  return [];
}

/** Params pre-filled with each field's default (secrets excluded). */
export function defaultParams(fields: FieldSpec[]): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const f of fields) {
    if (f.secret) continue;
    if (f.default !== null && f.default !== undefined) out[f.key] = f.default;
    else if (f.kind === "bool") out[f.key] = false;
    else if (f.kind === "list") out[f.key] = [];
  }
  return out;
}

/** Normalizes values before submit (trims list entries). */
export function cleanParams(fields: FieldSpec[], values: Record<string, unknown>): Record<string, unknown> {
  const out = { ...values };
  for (const f of fields) {
    if (f.secret) delete out[f.key];
    else if (f.kind === "list") out[f.key] = asList(out[f.key]).map((s) => s.trim()).filter(Boolean);
  }
  return out;
}

/** Labels of required fields that are still empty. */
export function missingRequired(
  fields: FieldSpec[],
  values: Record<string, unknown>,
  secrets: Record<string, string> = {},
  storedSecrets: string[] = [],
): string[] {
  return fields
    .filter((f) => f.required && f.kind !== "bool")
    .filter((f) => {
      if (f.secret) {
        const pending = secrets[f.key];
        return pending === undefined ? !storedSecrets.includes(f.key) : pending.trim() === "";
      }
      const v = values[f.key];
      if (f.kind === "list") return asList(v).length === 0;
      return v == null || String(v).trim() === "";
    })
    .map((f) => f.label);
}
