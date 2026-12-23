import * as CM from "@radix-ui/react-context-menu";
import { CheckCheck, Copy, Download, Pencil, RefreshCw, Trash2 } from "lucide-react";
import { useState } from "react";
import { useApp } from "../../lib/store";
import type { Topic } from "../../lib/types";
import { deleteTopic, duplicateTopic, exportTopic, markAllRead, scanNow } from "../inbox/actions";
import { Button, Dialog, Spinner, cx } from "../ui";
import { menuContent, menuItem, menuItemDanger, menuSeparator } from "./menu";

export function TopicRow({ topic, unread, active, scanning }: { topic: Topic; unread: number; active: boolean; scanning: boolean }) {
  const selectTopic = useApp((s) => s.selectTopic);
  const navigate = useApp((s) => s.navigate);
  const [confirm, setConfirm] = useState(false);
  const [deleting, setDeleting] = useState(false);

  return (
    <>
      <CM.Root>
        <CM.Trigger asChild>
          <button
            onClick={() => selectTopic(topic.id)}
            onDoubleClick={() => navigate({ name: "topic-editor", topicId: topic.id })}
            className={cx(
              "group flex h-7 w-full items-center gap-2 rounded-md pl-2 pr-1.5 text-left text-[13px] transition-colors",
              active ? "bg-hover text-fg" : "text-muted hover:bg-hover/60 hover:text-fg",
              !topic.enabled && "opacity-55",
            )}
            title={topic.enabled ? topic.name : `${topic.name} (paused)`}
          >
            <span className="relative flex h-4 w-4 shrink-0 items-center justify-center text-[13px] leading-none">
              {topic.icon || <span className="text-[11px] font-semibold text-faint">{topic.name.charAt(0).toUpperCase()}</span>}
              <span
                className="absolute -bottom-px -right-0.5 h-[7px] w-[7px] rounded-full ring-2 ring-bg"
                style={{ background: topic.color || "var(--color-faint)" }}
              />
            </span>
            <span className={cx("min-w-0 flex-1 truncate", active && "font-medium")}>{topic.name}</span>
            {scanning ? (
              <Spinner className="h-3 w-3 text-faint" />
            ) : unread > 0 ? (
              <span className="font-mono text-[11px] tabular-nums text-faint group-hover:text-muted">{unread > 999 ? "999+" : unread}</span>
            ) : null}
          </button>
        </CM.Trigger>
        <CM.Portal>
          <CM.Content className={menuContent}>
            <CM.Item className={menuItem} onSelect={() => navigate({ name: "topic-editor", topicId: topic.id })}>
              <Pencil size={14} /> Edit topic
            </CM.Item>
            <CM.Item className={menuItem} onSelect={() => void scanNow(topic.id)}>
              <RefreshCw size={14} /> Scan now
            </CM.Item>
            <CM.Item className={menuItem} disabled={unread === 0} onSelect={() => void markAllRead(topic.id)}>
              <CheckCheck size={14} /> Mark all read
            </CM.Item>
            <CM.Item className={menuItem} onSelect={() => void duplicateTopic(topic.id)}>
              <Copy size={14} /> Duplicate topic
            </CM.Item>
            <CM.Item className={menuItem} onSelect={() => void exportTopic(topic.id)}>
              <Download size={14} /> Export topic
            </CM.Item>
            <CM.Separator className={menuSeparator} />
            <CM.Item className={cx(menuItem, menuItemDanger)} onSelect={() => setConfirm(true)}>
              <Trash2 size={14} /> Delete topic…
            </CM.Item>
          </CM.Content>
        </CM.Portal>
      </CM.Root>

      <Dialog
        open={confirm}
        onOpenChange={setConfirm}
        width={420}
        title={`Delete “${topic.name}”?`}
        description="The topic, its sources and all of its items are removed. This can't be undone."
        footer={
          <>
            <Button variant="ghost" onClick={() => setConfirm(false)}>
              Cancel
            </Button>
            <Button
              variant="danger"
              loading={deleting}
              onClick={async () => {
                setDeleting(true);
                await deleteTopic(topic.id);
                setDeleting(false);
                setConfirm(false);
              }}
            >
              Delete topic
            </Button>
          </>
        }
      >
        <p className="text-[13px] text-muted">Export it first if you might want it back.</p>
      </Dialog>
    </>
  );
}
