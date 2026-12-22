import * as DM from "@radix-ui/react-dropdown-menu";
import { Check, ChevronDown, ChevronRight, FilePlus2, Quote, RefreshCw, UserPlus } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errMsg } from "../../../lib/api";
import { useApp } from "../../../lib/store";
import type { FollowKind, FollowTargets, Item } from "../../../lib/types";
import { menuContent, menuItem, menuLabel, menuSeparator } from "../../layout/menu";
import { Spinner } from "../../ui";
import { followSource, newTopicFromPaper } from "../actions";

/** Ids that name a paper (DOI, arXiv, OpenAlex, PubMed, Semantic Scholar), or a PDF saved as it
 *  was ("file:"), which is looked up by its title. */
const PAPER_ID = /^(doi|arxiv|openalex|pubmed|s2|file):/;

export function isFollowable(item: Item): boolean {
  return PAPER_ID.test(item.externalId);
}

/** The PDF to take along when a topic is started from an item the reader saved from a file. */
const ownPdf = (item: Item) => (item.sourceLabel === "Your files" ? item.docPath : null);

/** "Follow" dropdown on research items: the paper's new citations, or an author's new work.
 *  New items arrive with a topic's scans, so a paper in My papers is followed in a topic the
 *  reader picks, or in a new topic drafted from it. */
export function FollowMenu({ item }: { item: Item }) {
  const inLibrary = useApp((s) => s.library?.id === item.topicId);
  const topics = useApp((s) => s.topics);
  const [targets, setTargets] = useState<FollowTargets | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    setTargets(null);
    setError(null);
  }, [item.id]);

  const load = async () => {
    setLoading(true);
    setError(null);
    try {
      setTargets(await api.followTargets(item.id));
    } catch (e) {
      setError(errMsg(e));
    } finally {
      setLoading(false);
    }
  };

  const follow = async (kind: FollowKind, id: string, name: string) => {
    if (!(await followSource(item.topicId, kind, id, name))) return;
    setTargets((t) =>
      t && {
        paper: t.paper && kind === "citations" && t.paper.id === id ? { ...t.paper, following: true } : t.paper,
        authors: t.authors.map((a) => (kind === "author" && a.id === id ? { ...a, following: true } : a)),
      },
    );
  };

  const paper = targets?.paper;
  const trigger = (
    <DM.Trigger asChild>
      <button className="flex h-7 items-center gap-1 rounded-md px-2 text-[12.5px] text-muted transition-colors hover:bg-hover hover:text-fg data-[state=open]:bg-hover">
        Follow <ChevronDown size={12} />
      </button>
    </DM.Trigger>
  );
  const retry = (
    <>
      <div className="px-2 py-1.5 text-[12px] leading-snug text-muted">{error}</div>
      <DM.Item
        className={menuItem}
        onSelect={(e) => {
          e.preventDefault();
          void load();
        }}
      >
        <RefreshCw size={13} /> Try again
      </DM.Item>
    </>
  );
  const newTopic = (
    <DM.Item className={menuItem} onSelect={() => void newTopicFromPaper({ kind: "item", id: item.id }, ownPdf(item))}>
      <FilePlus2 size={13} /> New topic from this paper
    </DM.Item>
  );

  if (inLibrary) {
    // Nothing to look up without a topic to follow it in.
    const needed = topics.length > 0;
    return (
      <DM.Root onOpenChange={(open) => open && needed && !targets && !loading && void load()}>
        {trigger}
        <DM.Portal>
          <DM.Content side="bottom" align="end" sideOffset={4} className={`${menuContent} max-w-[340px]`}>
            {newTopic}
            {needed && (
              <>
                <DM.Separator className={menuSeparator} />
                <DM.Label className={menuLabel}>Follow its new citations in</DM.Label>
                {loading && (
                  <div className="flex items-center gap-2 px-2 py-1.5 text-[12.5px] text-muted">
                    <Spinner /> Looking up the paper…
                  </div>
                )}
                {error && retry}
                {targets && !paper && <div className="px-2 py-1.5 text-[12px] text-muted">This paper isn't on OpenAlex.</div>}
                {paper &&
                  topics.map((t) => (
                    <DM.Item key={t.id} className={menuItem} onSelect={() => void followSource(t.id, "citations", paper.id, paper.title)}>
                      <Quote size={13} />
                      <span className="truncate">{t.name}</span>
                    </DM.Item>
                  ))}
                {targets && targets.authors.length > 0 && (
                  <>
                    <DM.Separator className={menuSeparator} />
                    <DM.Label className={menuLabel}>Follow an author's new work in a topic</DM.Label>
                    {targets.authors.map((a) => (
                      <DM.Sub key={a.id}>
                        <DM.SubTrigger className={`${menuItem} data-[state=open]:bg-hover`}>
                          <UserPlus size={13} />
                          <span className="truncate">{a.name}</span>
                          <ChevronRight size={13} className="ml-auto shrink-0" />
                        </DM.SubTrigger>
                        <DM.Portal>
                          <DM.SubContent sideOffset={4} className={`${menuContent} max-w-[260px]`}>
                            {topics.map((t) => (
                              <DM.Item key={t.id} className={menuItem} onSelect={() => void followSource(t.id, "author", a.id, a.name)}>
                                <span className="truncate">{t.name}</span>
                              </DM.Item>
                            ))}
                          </DM.SubContent>
                        </DM.Portal>
                      </DM.Sub>
                    ))}
                  </>
                )}
              </>
            )}
          </DM.Content>
        </DM.Portal>
      </DM.Root>
    );
  }

  return (
    <DM.Root onOpenChange={(open) => open && !targets && !loading && void load()}>
      {trigger}
      <DM.Portal>
        <DM.Content side="bottom" align="end" sideOffset={4} className={`${menuContent} max-w-[340px]`}>
          <DM.Label className={menuLabel}>Get new items from OpenAlex</DM.Label>
          {loading && (
            <div className="flex items-center gap-2 px-2 py-1.5 text-[12.5px] text-muted">
              <Spinner /> Looking up the paper…
            </div>
          )}
          {error && retry}
          {targets && (
            <>
              {paper ? (
                <DM.Item className={menuItem} disabled={paper.following} onSelect={() => void follow("citations", paper.id, paper.title)}>
                  {paper.following ? <Check size={13} /> : <Quote size={13} />}
                  {paper.following ? "Following citations of this paper" : "Follow citations of this paper"}
                </DM.Item>
              ) : (
                <div className="px-2 py-1.5 text-[12px] text-muted">This paper isn't on OpenAlex.</div>
              )}
              {targets.authors.length > 0 && (
                <>
                  <DM.Separator className={menuSeparator} />
                  <DM.Label className={menuLabel}>Authors</DM.Label>
                  {targets.authors.map((a) => (
                    <DM.Item key={a.id} className={menuItem} disabled={a.following} onSelect={() => void follow("author", a.id, a.name)}>
                      {a.following ? <Check size={13} /> : <UserPlus size={13} />}
                      <span className="truncate">{a.following ? `Following ${a.name}` : `Follow ${a.name}`}</span>
                      {a.detail && <span className="ml-auto max-w-[140px] truncate pl-3 text-[11px] text-faint">{a.detail}</span>}
                    </DM.Item>
                  ))}
                </>
              )}
            </>
          )}
          <DM.Separator className={menuSeparator} />
          {newTopic}
        </DM.Content>
      </DM.Portal>
    </DM.Root>
  );
}
