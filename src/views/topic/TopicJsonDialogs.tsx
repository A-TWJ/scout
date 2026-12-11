import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { Copy, FileDown, FileUp } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Note } from "../../components/forms/layout";
import { Button, Dialog, Spinner, Textarea } from "../../components/ui";
import { exportTopic } from "../../components/inbox/actions";
import { api, errMsg } from "../../lib/api";
import type { Topic, TopicId } from "../../lib/types";

/** Shows a topic's export JSON with copy and save-to-file actions. Secrets are never part of it. */
export function ExportTopicDialog({ topicId, open, onOpenChange }: { topicId: TopicId; open: boolean; onOpenChange: (o: boolean) => void }) {
  const [json, setJson] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setJson(null);
    setError(null);
    api
      .exportTopic(topicId)
      .then(setJson)
      .catch((e) => setError(errMsg(e)));
  }, [open, topicId]);

  const copy = async () => {
    if (!json) return;
    try {
      await navigator.clipboard.writeText(json);
      toast.success("Topic JSON copied");
    } catch (e) {
      toast.error(`Couldn't copy: ${errMsg(e)}`);
    }
  };

  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      width={640}
      title="Export topic"
      description="Share this with anyone using Scout. It contains the topic setup only: no items, keys or channel secrets."
      footer={
        <>
          <Button variant="secondary" icon={<Copy size={14} />} disabled={!json} onClick={copy}>
            Copy JSON
          </Button>
          <Button variant="primary" icon={<FileDown size={14} />} disabled={!json} onClick={() => void exportTopic(topicId)}>
            Save to file…
          </Button>
        </>
      }
    >
      {error ? (
        <Note tone="bad">{error}</Note>
      ) : json === null ? (
        <div className="flex justify-center py-10 text-muted">
          <Spinner />
        </div>
      ) : (
        <Textarea readOnly value={json} rows={16} className="font-mono text-[11.5px]" onFocus={(e) => e.target.select()} />
      )}
    </Dialog>
  );
}

/** Paste a topic JSON and import it. */
export function ImportTopicDialog({ open, onOpenChange, onImported }: { open: boolean; onOpenChange: (o: boolean) => void; onImported: (t: Topic) => void }) {
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      setText("");
      setError(null);
    }
  }, [open]);

  const submit = async () => {
    setError(null);
    try {
      JSON.parse(text);
    } catch {
      setError("That isn't valid JSON. Paste the whole exported topic.");
      return;
    }
    setBusy(true);
    try {
      const topic = await api.importTopic(text);
      onImported(topic);
      onOpenChange(false);
    } catch (e) {
      setError(errMsg(e));
    } finally {
      setBusy(false);
    }
  };

  const fromFile = async () => {
    setError(null);
    try {
      const path = await openDialog({ multiple: false, filters: [{ name: "Scout topic", extensions: ["json"] }] });
      if (typeof path !== "string") return;
      setBusy(true);
      const topic = await api.importTopicFile(path);
      onImported(topic);
      onOpenChange(false);
    } catch (e) {
      setError(errMsg(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      width={640}
      title="Import topic"
      description="Open a topic file exported from Scout, or paste its JSON."
      footer={
        <>
          <Button variant="secondary" icon={<FileUp size={14} />} disabled={busy} onClick={fromFile} className="mr-auto">
            Open file…
          </Button>
          <Button variant="ghost" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button variant="primary" loading={busy} disabled={!text.trim()} onClick={submit}>
            Import
          </Button>
        </>
      }
    >
      <Textarea
        autoFocus
        value={text}
        onChange={(e) => setText(e.target.value)}
        rows={14}
        spellCheck={false}
        placeholder='{ "name": "…", "sources": [ … ] }'
        className="font-mono text-[11.5px]"
      />
      {error && <Note tone="bad" className="mt-3">{error}</Note>}
    </Dialog>
  );
}
