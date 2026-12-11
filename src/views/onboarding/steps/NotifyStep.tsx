import { Check } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { toast } from "sonner";
import { DynamicForm, cleanParams, defaultParams, missingRequired } from "../../../components/DynamicForm";
import { InlineResult } from "../../../components/forms/controls";
import { Markdown } from "../../../components/forms/Markdown";
import { Button, Spinner, cx } from "../../../components/ui";
import { api, errMsg } from "../../../lib/api";
import type { Channel, ChannelInfo, Topic } from "../../../lib/types";
import { channelIcon } from "../../settings/notifications/channelMeta";
import { StepHeader, StepNav } from "./StepChrome";

export function NotifyStep({
  topic,
  onTopicChange,
  onChannelAdded,
  onNext,
  onBack,
}: {
  topic: Topic | null;
  onTopicChange: (t: Topic) => void;
  onChannelAdded: () => void;
  onNext: () => void;
  onBack: () => void;
}) {
  const [kinds, setKinds] = useState<ChannelInfo[] | null>(null);
  const [added, setAdded] = useState<Channel[]>([]);

  useEffect(() => {
    api
      .listChannelKinds()
      .then(setKinds)
      .catch((e) => {
        toast.error(`Couldn't load channel types: ${errMsg(e)}`);
        setKinds([]);
      });
  }, []);

  /** Route the new topic's notifications to this channel. */
  const attach = async (c: Channel) => {
    setAdded((a) => [...a.filter((x) => x.kind !== c.kind), c]);
    onChannelAdded();
    if (!topic) return;
    try {
      const saved = await api.saveTopic({
        ...topic,
        notify: { ...topic.notify, enabled: true, channelIds: [...new Set([...topic.notify.channelIds, c.id])] },
      });
      onTopicChange(saved);
    } catch (e) {
      toast.error(`Couldn't link the channel to ${topic.name}: ${errMsg(e)}`);
    }
  };

  const desktop = kinds?.find((k) => k.kind === "desktop");
  const telegram = kinds?.find((k) => k.kind === "telegram");

  return (
    <div>
      <StepHeader
        title="Get notified"
        subtitle={
          topic
            ? `Scout can tell you when ${topic.name} has something worth reading. Optional: you can add Discord, Slack, email, ntfy and more later.`
            : "Optional. You can add Discord, Slack, email, ntfy and more later in Settings."
        }
      />
      {kinds === null ? (
        <div className="flex justify-center py-12 text-muted">
          <Spinner />
        </div>
      ) : (
        <div className="space-y-3">
          {desktop && <DesktopCard info={desktop} done={added.some((c) => c.kind === "desktop")} onSaved={attach} />}
          {telegram && <TelegramCard info={telegram} done={added.some((c) => c.kind === "telegram")} onSaved={attach} />}
          {!desktop && !telegram && <p className="text-[13px] text-muted">No quick-setup channels are available. Add channels later in Settings.</p>}
        </div>
      )}
      <StepNav onBack={onBack} onNext={onNext} nextLabel={added.length ? "Continue" : "Skip"} />
    </div>
  );
}

function newChannel(info: ChannelInfo): Channel {
  return { id: crypto.randomUUID(), kind: info.kind, name: info.name, enabled: true, params: defaultParams(info.fields), storedSecrets: [] };
}

async function saveAndTest(channel: Channel, info: ChannelInfo, secrets: Record<string, string>): Promise<Channel> {
  const saved = await api.saveChannel({ ...channel, params: cleanParams(info.fields, channel.params) }, secrets);
  await api.testChannel(saved.id);
  return saved;
}

function DesktopCard({ info, done, onSaved }: { info: ChannelInfo; done: boolean; onSaved: (c: Channel) => void }) {
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null);

  const enable = async () => {
    setBusy(true);
    setResult(null);
    try {
      const saved = await saveAndTest(newChannel(info), info, {});
      setResult({ ok: true, text: "Sent a test notification. You should see it now." });
      onSaved(saved);
    } catch (e) {
      setResult({ ok: false, text: errMsg(e) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <QuickCard info={info} done={done} action={!done && <Button variant="primary" loading={busy} onClick={enable}>Turn on</Button>}>
      <InlineResult result={result} />
    </QuickCard>
  );
}

function TelegramCard({ info, done, onSaved }: { info: ChannelInfo; done: boolean; onSaved: (c: Channel) => void }) {
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState(() => newChannel(info));
  const [secrets, setSecrets] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null);

  const connect = async () => {
    const missing = missingRequired(info.fields, draft.params, secrets);
    if (missing.length) {
      toast.error(`Fill in: ${missing.join(", ")}`);
      return;
    }
    setBusy(true);
    setResult(null);
    try {
      const saved = await saveAndTest(draft, info, secrets);
      setDraft(saved);
      setSecrets({});
      setResult({ ok: true, text: "Test message sent to Telegram." });
      onSaved(saved);
    } catch (e) {
      setResult({ ok: false, text: errMsg(e) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <QuickCard
      info={info}
      done={done}
      action={!done && !open && <Button onClick={() => setOpen(true)}>Set up</Button>}
    >
      {open && !done && (
        <div className="mt-4 grid grid-cols-[1fr_260px] gap-5 border-t border-border pt-4 animate-fade-in">
          <div>
            <DynamicForm
              fields={info.fields}
              values={draft.params}
              onChange={(params) => setDraft({ ...draft, params })}
              secrets={secrets}
              onSecretsChange={setSecrets}
              storedSecrets={draft.storedSecrets}
            />
            <div className="mt-4 flex justify-end">
              <Button variant="primary" loading={busy} onClick={connect}>
                Save and send test
              </Button>
            </div>
          </div>
          {info.setupHelp && (
            <div className="max-h-72 overflow-y-auto rounded-lg bg-subtle/70 p-3">
              <Markdown>{info.setupHelp}</Markdown>
            </div>
          )}
        </div>
      )}
      <InlineResult result={result} />
    </QuickCard>
  );
}

function QuickCard({ info, done, action, children }: { info: ChannelInfo; done: boolean; action?: ReactNode; children?: ReactNode }) {
  return (
    <div className={cx("rounded-xl border bg-surface p-4 shadow-card transition-colors", done ? "border-good/40" : "border-border")}>
      <div className="flex items-center gap-3">
        <span className={cx("flex h-10 w-10 items-center justify-center rounded-lg", done ? "bg-good text-white" : "border border-border bg-subtle text-fg")}>
          {done ? <Check size={18} strokeWidth={3} /> : channelIcon(info.kind, 18)}
        </span>
        <div className="min-w-0 flex-1">
          <div className="text-[13.5px] font-semibold text-fg">{info.name}</div>
          <div className="text-[12.5px] text-muted">{done ? "Connected" : info.description}</div>
        </div>
        {action}
      </div>
      {children}
    </div>
  );
}
