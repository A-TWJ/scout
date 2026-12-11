import { Plus, Zap } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
import { defaultParams } from "../../../components/DynamicForm";
import { ChoiceCard, CommitNumber } from "../../../components/forms/controls";
import { Group, PageHeader, Row } from "../../../components/forms/layout";
import { Badge, Button, Dialog, EmptyState, Input, Spinner, Switch, cx } from "../../../components/ui";
import { api, errMsg } from "../../../lib/api";
import { useApp } from "../../../lib/store";
import type { Channel, ChannelInfo, QuietHours, Settings } from "../../../lib/types";
import { useSettingsPatch } from "../useSettingsPatch";
import { ChannelEditor } from "./ChannelEditor";
import { channelIcon } from "./channelMeta";
import { TemplateEditor } from "./TemplateEditor";

export default function NotificationsTab() {
  const settings = useApp((s) => s.settings) as Settings;
  const patch = useSettingsPatch();
  const { channels, kinds, reload, setChannels } = useChannels();
  const [editing, setEditing] = useState<{ channel: Channel; isNew: boolean } | null>(null);
  const [adding, setAdding] = useState(false);

  const startNew = (info: ChannelInfo) => {
    setAdding(false);
    setEditing({
      isNew: true,
      channel: { id: crypto.randomUUID(), kind: info.kind, name: info.name, enabled: true, params: defaultParams(info.fields), storedSecrets: [] },
    });
  };

  const toggle = async (c: Channel, enabled: boolean) => {
    setChannels((list) => list?.map((x) => (x.id === c.id ? { ...x, enabled } : x)) ?? null);
    try {
      await api.saveChannel({ ...c, enabled }, {});
    } catch (e) {
      toast.error(errMsg(e));
      void reload();
    }
  };

  return (
    <>
      <PageHeader
        title="Notifications"
        description="Where Scout tells you about items worth your time. Each topic picks its channels and thresholds in the topic editor."
        action={
          <Button variant="primary" icon={<Plus size={14} />} onClick={() => setAdding(true)}>
            Add channel
          </Button>
        }
      />

      <Group title="Channels">
        {channels === null ? (
          <div className="flex justify-center py-10 text-muted">
            <Spinner />
          </div>
        ) : channels.length === 0 ? (
          <div className="py-10">
            <EmptyState title="No channels yet" action={<Button icon={<Plus size={14} />} onClick={() => setAdding(true)}>Add channel</Button>}>
              Get alerts on your desktop, phone or team chat.
            </EmptyState>
          </div>
        ) : (
          channels.map((c) => (
            <ChannelRow
              key={c.id}
              channel={c}
              kindName={kinds.find((k) => k.kind === c.kind)?.name ?? c.kind}
              onToggle={(v) => toggle(c, v)}
              onEdit={() => setEditing({ channel: c, isNew: false })}
            />
          ))
        )}
      </Group>

      <Group title="Limits" description="Apply to every channel and topic.">
        <QuietHoursRow value={settings.quietHours} onSave={(quietHours) => patch({ quietHours })} />
        <Row label="Maximum per hour" help="Extra notifications are held and folded into the next message. 0 means no limit.">
          <CommitNumber
            value={settings.maxNotificationsPerHour}
            min={0}
            max={1000}
            onCommit={(maxNotificationsPerHour) => patch({ maxNotificationsPerHour })}
            className="w-24"
          />
        </Row>
      </Group>

      <TemplateEditor value={settings.template} onSave={(template) => patch({ template })} />

      <Dialog open={adding} onOpenChange={setAdding} title="Add a channel" description="Choose where notifications go." width={680}>
        {kinds.length === 0 ? (
          <div className="flex justify-center py-10 text-muted">
            <Spinner />
          </div>
        ) : (
          <div className="grid grid-cols-2 gap-2">
            {kinds.map((k) => (
              <ChoiceCard key={k.kind} title={k.name} description={k.description} icon={channelIcon(k.kind)} onClick={() => startNew(k)} />
            ))}
          </div>
        )}
      </Dialog>

      {editing && (
        <ChannelEditor
          channel={editing.channel}
          info={kinds.find((k) => k.kind === editing.channel.kind)}
          isNew={editing.isNew}
          onClose={() => setEditing(null)}
          onChanged={() => void reload()}
        />
      )}
    </>
  );
}

function useChannels() {
  const [channels, setChannels] = useState<Channel[] | null>(null);
  const [kinds, setKinds] = useState<ChannelInfo[]>([]);

  const reload = useCallback(async () => {
    try {
      setChannels(await api.listChannels());
    } catch (e) {
      toast.error(`Couldn't load channels: ${errMsg(e)}`);
      setChannels((c) => c ?? []);
    }
  }, []);

  useEffect(() => {
    void reload();
    api
      .listChannelKinds()
      .then(setKinds)
      .catch((e) => toast.error(`Couldn't load channel types: ${errMsg(e)}`));
  }, [reload]);

  return { channels, kinds, reload, setChannels };
}

function ChannelRow({ channel: c, kindName, onToggle, onEdit }: { channel: Channel; kindName: string; onToggle: (v: boolean) => void; onEdit: () => void }) {
  const [testing, setTesting] = useState(false);
  const test = async () => {
    setTesting(true);
    try {
      await api.testChannel(c.id);
      toast.success(`Test sent to ${c.name}`);
    } catch (e) {
      toast.error(`${c.name}: ${errMsg(e)}`);
    } finally {
      setTesting(false);
    }
  };

  return (
    <div className="flex items-center gap-3 px-4 py-3">
      <span className={cx("flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-border bg-subtle", c.enabled ? "text-fg" : "text-faint")}>
        {channelIcon(c.kind, 16)}
      </span>
      <button type="button" onClick={onEdit} className="min-w-0 flex-1 text-left">
        <div className={cx("text-[13px] font-semibold", c.enabled ? "text-fg" : "text-muted")}>{c.name}</div>
        <div className="mt-0.5 flex items-center gap-1.5 text-[12px] text-muted">
          {kindName}
          {!c.enabled && <Badge>Paused</Badge>}
        </div>
      </button>
      <Button size="sm" variant="ghost" icon={<Zap size={12} />} loading={testing} onClick={test} disabled={!c.enabled}>
        Test
      </Button>
      <Button size="sm" onClick={onEdit}>
        Edit
      </Button>
      <Switch checked={c.enabled} onChange={onToggle} />
    </div>
  );
}

function QuietHoursRow({ value, onSave }: { value: QuietHours; onSave: (q: QuietHours) => Promise<boolean> }) {
  const set = (p: Partial<QuietHours>) => void onSave({ ...value, ...p });
  return (
    <Row label="Quiet hours" help="Hold notifications during these hours and deliver them afterwards.">
      <Input
        type="time"
        value={value.start}
        disabled={!value.enabled}
        onChange={(e) => e.target.value && set({ start: e.target.value })}
        className="w-[104px] tabular-nums"
        aria-label="Quiet hours start"
      />
      <span className="text-[12px] text-faint">to</span>
      <Input
        type="time"
        value={value.end}
        disabled={!value.enabled}
        onChange={(e) => e.target.value && set({ end: e.target.value })}
        className="w-[104px] tabular-nums"
        aria-label="Quiet hours end"
      />
      <Switch checked={value.enabled} onChange={(enabled) => set({ enabled })} />
    </Row>
  );
}
