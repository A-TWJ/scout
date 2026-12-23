import { Download, FlaskConical, Trash2, Upload } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { toast } from "sonner";
import { confirmDestructive } from "../../components/forms/confirm";
import { BackToInbox, Note } from "../../components/forms/layout";
import { refreshItems, showItem } from "../../components/inbox/actions";
import { Button, Spinner, cx } from "../../components/ui";
import { useUi } from "../../hooks/useUi";
import { api, errMsg, isRateLimited } from "../../lib/api";
import { useApp, type Route } from "../../lib/store";
import type { Topic, TopicId } from "../../lib/types";
import { AutomationSection } from "./sections/AutomationSection";
import { BasicsSection } from "./sections/BasicsSection";
import { NotifySection } from "./sections/NotifySection";
import { KeywordsSection, ProfileSection } from "./sections/ProfileSection";
import { ScheduleSection } from "./sections/ScheduleSection";
import { ScoringSection } from "./sections/ScoringSection";
import { SourcesSection } from "./sections/SourcesSection";
import { ExportTopicDialog } from "./TopicJsonDialogs";
import { TopicHero, type TopicSeed } from "./TopicHero";
import { TopicTestDialog } from "./TopicTestDialog";
import { SECTIONS } from "./topicMeta";

export default function TopicEditor({ topicId }: { topicId: number | null }) {
  const navigate = useApp((s) => s.navigate);
  const loadTopics = useApp((s) => s.loadTopics);
  const selectTopic = useApp((s) => s.selectTopic);
  const fromPaper = useApp((s) => s.topicFromPaper);
  const handed = useApp((s) => s.topicDraft);

  const [draft, setDraft] = useState<Topic | null>(null);
  const [baseline, setBaseline] = useState<string>("");
  const [template, setTemplate] = useState<Topic | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [testing, setTesting] = useState(false);
  /** The paper a new topic was drafted from; added as its first item on create. */
  const [seed, setSeed] = useState<TopicSeed | null>(null);

  const isNew = !draft || draft.id === 0;
  const dirty = draft !== null && JSON.stringify(draft) !== baseline;

  // Shared, so actions elsewhere ("New topic from this paper") ask before dropping changes.
  useEffect(() => useUi.getState().setEditorDirty(dirty), [dirty]);
  useEffect(() => () => useUi.getState().setEditorDirty(false), []);

  const load = useCallback(
    (t: Topic, markClean: boolean) => {
      setDraft(t);
      if (markClean) setBaseline(JSON.stringify(t));
    },
    [],
  );

  useEffect(() => {
    setDraft(null);
    setSeed(null);
    setLoadError(null);
    const req = topicId == null ? api.newTopicTemplate() : api.getTopic(topicId);
    req
      .then((t) => {
        if (topicId == null) {
          setTemplate(t);
          setBaseline(JSON.stringify(t));
        } else load(t, true);
      })
      .catch((e) => setLoadError(errMsg(e)));
  }, [topicId, load]);

  // An imported or duplicated topic: the editor opens on it, unsaved. (After the effect above,
  // which clears the draft whenever another topic is opened.)
  useEffect(() => {
    if (!handed || topicId != null) return;
    setSeed(null);
    load(handed, false);
    useApp.getState().clearTopicDraft();
  }, [handed, topicId, load]);

  // "New topic from this paper" while a new topic is open: start over from the paper.
  useEffect(() => {
    if (fromPaper && topicId == null) {
      setDraft(null);
      setSeed(null);
    }
  }, [fromPaper, topicId]);

  const leave = async (route: Route = { name: "inbox" }) => {
    if (dirty && !(await confirmDestructive("You have unsaved changes to this topic. Leave without saving?", "Discard changes?", "Discard"))) return;
    navigate(route);
  };

  const set = (patch: Partial<Topic>) => setDraft((d) => (d ? { ...d, ...patch } : d));

  const save = async () => {
    if (!draft) return;
    if (!draft.name.trim()) {
      toast.error("Give the topic a name.");
      document.getElementById("topic-name")?.focus();
      return;
    }
    if (!draft.sources.some((s) => s.enabled)) toast.warning("This topic has no enabled sources, so scans won't find anything yet.");
    setSaving(true);
    try {
      const saved = await api.saveTopic({ ...draft, name: draft.name.trim() });
      setBaseline(JSON.stringify(saved));
      await loadTopics().catch(() => undefined);
      toast.success(isNew ? `${saved.name} created` : `${saved.name} saved`);
      // A topic drafted from a paper starts with that paper (and its PDF) as the first item.
      const first =
        isNew && seed
          ? await api.addPaper(saved.id, seed.paper, seed.localPath).catch((e) => {
              toast.warning(`Couldn't add “${seed.paper.title}” to the topic`, { description: errMsg(e) });
              return null;
            })
          : null;
      if (first != null) {
        refreshItems();
        showItem(saved.id, first);
      } else selectTopic(saved.id);
    } catch (e) {
      toast.error(`Couldn't save the topic: ${errMsg(e)}`);
    } finally {
      setSaving(false);
    }
  };

  const remove = async () => {
    if (!draft || isNew) return;
    if (!(await confirmDestructive(`Delete “${draft.name}” and all its items? This can't be undone.`, "Delete topic"))) return;
    try {
      await api.deleteTopic(draft.id);
      await loadTopics().catch(() => undefined);
      toast.success(`${draft.name} deleted`);
      selectTopic(null);
    } catch (e) {
      toast.error(errMsg(e));
    }
  };

  const title = draft ? (isNew ? draft.name.trim() || "New topic" : draft.name || "Topic") : topicId == null ? "New topic" : "";

  return (
    <div className="flex h-full flex-col bg-bg animate-fade-in">
      <header className="flex h-12 shrink-0 items-center gap-3 border-b border-border px-4">
        <BackToInbox onBack={() => void leave()} />
        <div className="h-4 w-px bg-border" />
        <div className="flex min-w-0 items-center gap-2 text-[13px] font-medium text-fg">
          {draft?.icon && <span className="text-[15px]">{draft.icon}</span>}
          <span className="truncate">{title}</span>
          {dirty && draft && <span className="h-1.5 w-1.5 rounded-full bg-fg/50" title="Unsaved changes" />}
        </div>
        <div className="flex-1" />
        <Button size="sm" variant="ghost" icon={<Upload size={13} />} onClick={() => useUi.getState().setImportTopicOpen(true)}>
          Import topic
        </Button>
        {!isNew && draft && (
          <Button size="sm" variant="ghost" icon={<Download size={13} />} onClick={() => setExporting(true)}>
            Export topic
          </Button>
        )}
      </header>

      {loadError ? (
        <div className="flex flex-1 items-center justify-center p-8 text-center">
          <div>
            <div className="text-[14px] font-semibold text-fg">Couldn't open this topic</div>
            <div className="mt-1 text-[13px] text-muted">{loadError}</div>
            <Button className="mt-4" onClick={() => navigate({ name: "inbox" })}>
              Back to inbox
            </Button>
          </div>
        </div>
      ) : !draft && topicId == null ? (
        <div className="flex-1 overflow-y-auto px-8 py-16">
          <TopicHero
            onGenerated={(t, description, from) => {
              setSeed(from ?? null);
              load({ ...t, id: 0, description: t.description || description }, false);
            }}
            onManual={() => template && load(template, false)}
            onConfigureAi={() => void leave({ name: "settings", tab: "ai" })}
            start={fromPaper}
          />
        </div>
      ) : !draft ? (
        <div className="flex flex-1 items-center justify-center text-muted">
          <Spinner />
        </div>
      ) : (
        <EditorBody
          topic={draft}
          set={set}
          onAddChannel={() => void leave({ name: "settings", tab: "notifications" })}
          notice={isNew && seed ? <SeedNote seed={seed} keywords={draft.keywords.length} /> : null}
        />
      )}

      {draft && (
        <footer className="flex h-14 shrink-0 items-center gap-2 border-t border-border bg-surface px-5">
          {!isNew && (
            <Button variant="ghost" className="hover:text-bad" icon={<Trash2 size={14} />} onClick={remove}>
              Delete topic
            </Button>
          )}
          <div className="flex-1" />
          {dirty && <span className="mr-2 text-[12px] text-faint">Unsaved changes</span>}
          <Button
            variant="ghost"
            icon={<FlaskConical size={14} />}
            title="See what a scan would find with these settings, without saving anything"
            disabled={!draft.sources.some((s) => s.enabled)}
            onClick={() => setTesting(true)}
          >
            Test topic
          </Button>
          <Button variant="ghost" onClick={() => void leave()}>
            Cancel
          </Button>
          <Button variant="primary" loading={saving} onClick={save} disabled={!isNew && !dirty}>
            {isNew ? "Create topic" : "Save changes"}
          </Button>
        </footer>
      )}

      {draft && !isNew && <ExportTopicDialog topicId={draft.id as TopicId} open={exporting} onOpenChange={setExporting} />}
      {draft && <TopicTestDialog topic={draft} open={testing} onOpenChange={setTesting} />}
    </div>
  );
}

/** What a topic drafted from a paper starts with, why it can't follow an unknown paper's
 *  citations, and that a topic without keywords finds nothing. */
function SeedNote({ seed, keywords }: { seed: TopicSeed; keywords: number }) {
  return (
    <Note className="mb-6" tone={keywords === 0 ? "warn" : undefined}>
      Built around “{seed.paper.title}”, which becomes the topic's first item.
      {!seed.paper.openalexId &&
        (seed.lookupError
          ? " Scout couldn't reach OpenAlex, so it can't follow the paper's citations yet."
          : " Scout couldn't find this paper online, so it can't follow its citations yet.")}
      {keywords === 0 && " Add keywords before saving: the topic's sources search for them."}
      {isRateLimited(seed.lookupError) && " An OpenAlex key (Settings → General) raises its limits."}
    </Note>
  );
}

function EditorBody({
  topic,
  set,
  onAddChannel,
  notice,
}: {
  topic: Topic;
  set: (p: Partial<Topic>) => void;
  onAddChannel: () => void;
  notice?: ReactNode;
}) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const [active, setActive] = useState<string>(SECTIONS[0].id);
  const ids = useMemo(() => SECTIONS.map((s) => s.id), []);

  const onScroll = () => {
    const root = scrollRef.current;
    if (!root) return;
    const top = root.getBoundingClientRect().top + 80;
    let current = ids[0];
    for (const id of ids) {
      const el = document.getElementById(`sec-${id}`);
      if (el && el.getBoundingClientRect().top <= top) current = id;
    }
    if (root.scrollTop + root.clientHeight >= root.scrollHeight - 4) current = ids[ids.length - 1];
    setActive(current);
  };

  const jump = (id: string) => document.getElementById(`sec-${id}`)?.scrollIntoView({ behavior: "smooth", block: "start" });

  return (
    <div className="flex min-h-0 flex-1">
      <nav className="hidden w-52 shrink-0 px-4 pt-8 lg:block" aria-label="Topic sections">
        <ul className="sticky top-8 space-y-px">
          {SECTIONS.map((s) => (
            <li key={s.id}>
              <button
                type="button"
                onClick={() => jump(s.id)}
                className={cx(
                  "relative flex h-7 w-full items-center rounded-md pl-3 text-[12.5px] transition-colors",
                  active === s.id ? "font-medium text-fg" : "text-muted hover:text-fg",
                )}
              >
                <span className={cx("absolute left-0 top-1.5 bottom-1.5 w-[2px] rounded-full transition-colors", active === s.id ? "bg-fg" : "bg-transparent")} />
                {s.label}
              </button>
            </li>
          ))}
        </ul>
      </nav>
      <div ref={scrollRef} onScroll={onScroll} className="min-w-0 flex-1 overflow-y-auto">
        <div className="mx-auto max-w-[720px] px-8 pb-24 pt-8">
          {notice}
          <BasicsSection topic={topic} set={set} />
          <ProfileSection topic={topic} set={set} />
          <KeywordsSection topic={topic} set={set} />
          <SourcesSection topic={topic} set={set} />
          <ScheduleSection topic={topic} set={set} />
          <ScoringSection topic={topic} set={set} />
          <AutomationSection topic={topic} set={set} />
          <NotifySection topic={topic} set={set} onAddChannel={onAddChannel} />
        </div>
      </div>
    </div>
  );
}
