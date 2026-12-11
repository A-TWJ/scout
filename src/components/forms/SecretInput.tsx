import { KeyRound } from "lucide-react";
import { useState } from "react";
import { Button, Input } from "../ui";

/**
 * Password field aware of a value already stored in the OS keychain.
 * value: undefined = keep stored, "" = clear stored, otherwise the new secret.
 */
export function SecretInput({
  stored,
  value,
  onChange,
  placeholder,
}: {
  stored: boolean;
  value: string | undefined;
  onChange: (v: string | undefined) => void;
  placeholder?: string;
}) {
  const [editing, setEditing] = useState(false);

  if (stored && !editing && value === undefined) {
    return (
      <div className="flex h-8 items-center gap-2 rounded-md border border-border bg-subtle pl-2.5 pr-1">
        <KeyRound size={13} className="text-good" />
        <span className="flex-1 text-[13px] text-muted">
          <span className="tracking-widest">•••</span> stored in keychain
        </span>
        <Button size="sm" variant="ghost" type="button" onClick={() => setEditing(true)}>
          Replace
        </Button>
        <Button size="sm" variant="ghost" type="button" className="hover:text-bad" onClick={() => onChange("")}>
          Clear
        </Button>
      </div>
    );
  }

  if (stored && value === "") {
    return (
      <div className="flex h-8 items-center gap-2 rounded-md border border-bad/30 bg-bad/5 pl-2.5 pr-1">
        <span className="flex-1 text-[13px] text-bad">Will be removed when you save</span>
        <Button size="sm" variant="ghost" type="button" onClick={() => onChange(undefined)}>
          Undo
        </Button>
      </div>
    );
  }

  return (
    <div className="flex gap-1.5">
      <Input
        type="password"
        autoComplete="off"
        spellCheck={false}
        value={value ?? ""}
        placeholder={placeholder}
        onChange={(e) => onChange(e.target.value === "" ? undefined : e.target.value)}
        autoFocus={editing}
        className="font-mono"
      />
      {stored && (
        <Button
          size="md"
          variant="ghost"
          type="button"
          onClick={() => {
            setEditing(false);
            onChange(undefined);
          }}
        >
          Keep stored
        </Button>
      )}
    </div>
  );
}
