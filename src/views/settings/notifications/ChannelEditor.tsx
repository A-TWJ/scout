import { Trash2, Zap } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import { DynamicForm, cleanParams, missingRequired } from "../../../components/DynamicForm";
import { confirmDestructive } from "../../../components/forms/confirm";
import { InlineResult } from "../../../components/forms/controls";
import { Label } from "../../../components/forms/layout";
import { Markdown } from "../../../components/forms/Markdown";
import { Button, Dialog, Input, Switch } from "../../../components/ui";
import { api, errMsg } from "../../../lib/api";
import type { Channel, ChannelInfo } from "../../../lib/types";
import { channelIcon } from "./channelMeta";

export function ChannelEditor({
  channel,
  info,
  isNew,
  onClose,
  onChanged,
}: {
  channel: Channel;
  info: ChannelInfo | undefined;
  isNew: boolean;
  onClose: () => void;
  onChanged: (saved?: Channel) => void;
}) {
  const [draft, setDraft] = useState(channel);
  const [secrets, setSecrets] = useState<Record<string, string>>({});
  const [persisted, setPersisted] = useState(!isNew);
  const [busy, setBusy] = useState<"save" | "test" | "delete" | null>(null);
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null);
  const fields = useMemo(() => info?.fields ?? [], [info]);

  useEffect(() => {
    setDraft(channel);
    setSecrets({});
    setPersisted(!isNew);
    setResult(null);
  }, [channel, isNew]);

  const persist = async (): Promise<Channel | null> => {
    const missing = missingRequired(fields, draft.params, secrets, draft.storedSecrets);
    if (!draft.name.trim()) missing.unshift("Name");
    if (missing.length) {
      toast.error(`Fill in: ${missing.join(", ")}`);
      return null;
    }
    try {
      const saved = await api.saveChannel({ ...draft, name: draft.name.trim(), params: cleanParams(fields, draft.params) }, secrets);
      setDraft(saved);
      setSecrets({});
      setPersisted(true);
      onChanged(saved);
      return saved;
    } catch (e) {
      toast.error(`Couldn't save channel: ${errMsg(e)}`);
      return null;
    }
  };

  const run = async (kind: NonNullable<typeof busy>, fn: () => Promise<void>) => {
    setBusy(kind);
    try {
      await fn();
    } finally {
      setBusy(null);
    }
  };

  const save = () =>
    run("save", async () => {
      const saved = await persist();
      if (saved) {
        toast.success(`${saved.name} saved`);
        onClose();
      }
    });

  const test = () =>
    run("test", async () => {
      setResult(null);
      const saved = await persist();
      if (!saved) return;
      try {
        await api.testChannel(saved.id);
        setResult({ ok: true, text: "Test message sent. Check that it arrived." });
      } catch (e) {
        setResult({ ok: false, text: errMsg(e) });
      }
    });

  const remove = () =>
    run("delete", async () => {
      if (!(await confirmDestructive(`Delete ${draft.name}? Topics stop sending to it.`, "Delete channel"))) return;
      try {
        await api.deleteChannel(draft.id);
        onChanged();
        toast.success(`${draft.name} deleted`);
        onClose();
      } catch (e) {
        toast.error(errMsg(e));
      }
    });

  const help = info?.setupHelp?.trim();

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      width={help ? 920 : 560}
      title={
        <span className="flex items-center gap-2">
          <span className="text-muted">{channelIcon(draft.kind, 16)}</span>
          {isNew && !persisted ? `New ${info?.name ?? draft.kind} channel` : draft.name}
        </span>
      }
      description={info?.description}
      footer={
        <div className="flex w-full items-center gap-2">
          {persisted && (
            <Button variant="ghost" className="hover:text-bad" icon={<Trash2 size={14} />} loading={busy === "delete"} onClick={remove}>
              Delete
            </Button>
          )}
          <div className="flex-1" />
          <Button icon={<Zap size={14} />} loading={busy === "test"} onClick={test}>
            Send test
          </Button>
          <Button variant="primary" loading={busy === "save"} onClick={save}>
            Save
          </Button>
        </div>
      }
    >
      <div className={help ? "grid grid-cols-[1fr_340px] gap-6" : undefined}>
        <div className="space-y-4">
          <div className="grid grid-cols-[1fr_auto] items-end gap-4">
            <div>
              <Label required>Name</Label>
              <Input value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} placeholder="e.g. My phone" />
            </div>
            <label className="flex h-8 items-center gap-2 text-[12.5px] text-muted">
              Enabled
              <Switch checked={draft.enabled} onChange={(enabled) => setDraft({ ...draft, enabled })} />
            </label>
          </div>
          <DynamicForm
            fields={fields}
            values={draft.params}
            onChange={(params) => setDraft({ ...draft, params })}
            secrets={secrets}
            onSecretsChange={setSecrets}
            storedSecrets={draft.storedSecrets}
          />
          <InlineResult result={result} />
        </div>
        {help && (
          <aside className="max-h-[60vh] overflow-y-auto rounded-lg border border-border bg-subtle/60 p-4">
            <div className="mb-2 text-[12.5px] font-semibold text-fg">How to set it up</div>
            <Markdown>{help}</Markdown>
          </aside>
        )}
      </div>
    </Dialog>
  );
}
