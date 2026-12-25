import { AlertTriangle, RefreshCw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { analyzeItems, openDocument, refreshItems, setStatus, triageItems } from "../../components/inbox/actions";
import { AnalysisBody } from "../../components/inbox/reader/AnalysisBody";
import { AskPanel } from "../../components/inbox/reader/AskPanel";
import { ReaderHeader } from "../../components/inbox/reader/ReaderHeader";
import { ErrorBanner, ReaderEmpty, ReaderSkeleton } from "../../components/inbox/reader/ReaderStates";
import { ScoreBoard } from "../../components/inbox/reader/ScoreBoard";
import { TriageBody } from "../../components/inbox/reader/TriageBody";
import { Button, EmptyState } from "../../components/ui";
import { useDeepCostHint } from "../../hooks/useDeepCostHint";
import { READER_SCROLL_ID } from "../../hooks/useUi";
import { api, errMsg } from "../../lib/api";
import { useApp } from "../../lib/store";
import type { Item } from "../../lib/types";

const MARK_READ_DELAY = 1500;

export default function Reader() {
  const id = useApp((s) => s.selectedItemId);
  const version = useApp((s) => s.itemsVersion);
  const busy = useApp((s) => id != null && s.busyItems.includes(id));
  const hasItems = useApp((s) => s.stats.some((t) => t.total > 0));
  const [item, setItem] = useState<Item | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [reload, setReload] = useState(0);
  const scrollRef = useRef<HTMLDivElement>(null);
  const shownId = useRef<number | null>(null);

  // Load on selection; refresh silently when items change.
  useEffect(() => {
    if (id == null) {
      setItem(null);
      setError(null);
      shownId.current = null;
      return;
    }
    let alive = true;
    const switched = shownId.current !== id;
    if (switched) {
      setItem(null);
      setError(null);
    }
    api
      .getItem(id)
      .then((it) => {
        if (!alive) return;
        setItem(it);
        setError(null);
        if (switched) scrollRef.current?.scrollTo({ top: 0 });
        shownId.current = id;
      })
      .catch((e) => alive && switched && setError(errMsg(e)));
    return () => {
      alive = false;
    };
  }, [id, version, reload]);

  // Mark read after the item has been on screen for a moment.
  const isNew = item?.status === "new";
  const itemId = item?.id;
  useEffect(() => {
    if (!isNew || itemId == null) return;
    const t = window.setTimeout(() => {
      api
        .setItemsStatus([itemId], "read")
        .then(() => {
          setItem((cur) => (cur && cur.id === itemId ? { ...cur, status: "read" } : cur));
          refreshItems();
        })
        .catch(() => {});
    }, MARK_READ_DELAY);
    return () => window.clearTimeout(t);
  }, [isNew, itemId]);

  const costHint = useDeepCostHint(!!(item?.pdfUrl || item?.docPath));

  let content;
  if (id == null) content = <ReaderEmpty hasItems={hasItems} />;
  else if (error)
    content = (
      <EmptyState
        icon={<AlertTriangle size={22} className="text-bad" />}
        title="Couldn't open this item"
        action={
          <Button size="sm" variant="outline" icon={<RefreshCw size={13} />} onClick={() => setReload((n) => n + 1)}>
            Try again
          </Button>
        }
      >
        <span className="selectable break-words">{error}</span>
      </EmptyState>
    );
  else if (!item || item.id !== id) content = <ReaderSkeleton />;
  else
    content = (
      <article key={item.id} className="mx-auto max-w-[760px] px-8 pb-16 pt-7 animate-fade-in">
        <ReaderHeader item={item} busy={busy} costHint={costHint} />
        {item.error && !busy && (
          // The stored error starts with the work that failed ("Analysis failed: …").
          <ErrorBanner message={item.error} onRetry={() => void (item.error?.startsWith("Analysis") ? analyzeItems : triageItems)([item.id])} />
        )}
        <div className="mt-6">
          <ScoreBoard item={item} />
        </div>
        {busy && !item.analysis ? (
          <ReaderSkeleton analyzing />
        ) : item.analysis ? (
          <AnalysisBody analysis={item.analysis} abstract={item.abstract} />
        ) : (
          <TriageBody item={item} costHint={costHint} />
        )}
        <AskPanel key={item.id} item={item} costHint={costHint} onPage={item.docPath || item.pdfUrl ? (page) => void openDocument(item.id, page) : undefined} />
        {item.status === "archived" && (
          <p className="mt-8 text-center text-[12px] text-faint">
            Archived.{" "}
            <button className="underline underline-offset-2 hover:text-fg" onClick={() => void setStatus([item.id], "read")}>
              Move back to the inbox
            </button>
          </p>
        )}
      </article>
    );

  return (
    <section ref={scrollRef} id={READER_SCROLL_ID} className="h-full min-w-0 overflow-y-auto bg-surface">
      {content}
    </section>
  );
}
