import { AlertTriangle, FileSearch, Plus, RefreshCw, SearchX } from "lucide-react";
import { useUi } from "../../hooks/useUi";
import { useApp } from "../../lib/store";
import type { ItemView } from "../../lib/types";
import { Button, EmptyState } from "../ui";
import { scanNow } from "./actions";

export function ListSkeleton() {
  return (
    <div className="animate-fade-in" aria-busy>
      {Array.from({ length: 9 }, (_, i) => (
        <div key={i} className="flex gap-2.5 border-b border-border/70 py-3 pl-[30px] pr-3" style={{ height: 78 }}>
          <div className="flex flex-1 flex-col gap-2">
            <div className="h-3 animate-pulse rounded bg-subtle" style={{ width: `${55 + ((i * 17) % 35)}%` }} />
            <div className="h-2.5 animate-pulse rounded bg-subtle/80" style={{ width: `${70 + ((i * 11) % 25)}%` }} />
            <div className="mt-auto flex justify-between">
              <div className="h-2.5 w-20 animate-pulse rounded bg-subtle/70" />
              <div className="h-3 w-16 animate-pulse rounded bg-subtle/70" />
            </div>
          </div>
        </div>
      ))}
    </div>
  );
}

export function ListError({ message }: { message: string }) {
  const bump = useApp((s) => s.bumpItems);
  return (
    <EmptyState
      icon={<AlertTriangle size={22} className="text-bad" />}
      title="Couldn't load items"
      action={
        <Button size="sm" variant="outline" onClick={bump} icon={<RefreshCw size={13} />}>
          Try again
        </Button>
      }
    >
      <span className="selectable break-words">{message}</span>
    </EmptyState>
  );
}

const VIEW_COPY: Record<ItemView, { title: string; body: string }> = {
  all: { title: "No items yet", body: "Scan now to fetch the latest from this topic's sources." },
  unread: { title: "You're all caught up", body: "New items land here after each scan." },
  starred: { title: "Nothing starred", body: "Press S on an item to keep it here." },
  "must-read": { title: "No must-reads", body: "Items the analysis rates as must-read show up here." },
  analyzed: { title: "Nothing analyzed yet", body: "Select an item and press A to run a deep analysis." },
  "not-analyzed": { title: "Everything is analyzed", body: "Items waiting for a deep analysis show up here." },
  liked: { title: "Nothing liked yet", body: "Give an item a thumbs up to tell Scout it was useful." },
  disliked: { title: "Nothing disliked", body: "Give an item a thumbs down to tell Scout it was not relevant." },
  archived: { title: "Archive is empty", body: "Press E on an item to archive it." },
};

export function ListEmpty() {
  const topics = useApp((s) => s.topics);
  const topicId = useApp((s) => s.selectedTopicId);
  const filter = useApp((s) => s.filter);
  const setFilter = useApp((s) => s.setFilter);
  const navigate = useApp((s) => s.navigate);

  if (topics.length === 0) {
    return (
      <EmptyState
        title="Start by creating a topic"
        action={
          <Button variant="primary" size="sm" icon={<Plus size={14} />} onClick={() => navigate({ name: "topic-editor", topicId: null })}>
            New topic
          </Button>
        }
      >
        A topic is anything you want to follow. Scout finds sources for it, scores every new item and tells you what's worth reading.
      </EmptyState>
    );
  }

  const narrowed = !!filter.search || filter.minValue != null || filter.maxRisk != null;
  if (narrowed) {
    return (
      <EmptyState
        icon={<SearchX size={22} />}
        title="No items match"
        action={
          <div className="flex flex-wrap justify-center gap-2">
            {filter.search && (
              <Button size="sm" variant="outline" icon={<FileSearch size={13} />} onClick={() => useUi.getState().setFindPaper(filter.search ?? "")}>
                Search online for “{filter.search.length > 40 ? `${filter.search.slice(0, 40)}…` : filter.search}”
              </Button>
            )}
            <Button size="sm" variant="outline" onClick={() => setFilter({ search: null, minValue: null, maxRisk: null })}>
              Clear search and filters
            </Button>
          </div>
        }
      >
        {filter.search ? <>Nothing matches “{filter.search}” here.</> : "No items pass the current score filter."}
      </EmptyState>
    );
  }

  const copy = VIEW_COPY[filter.view] ?? VIEW_COPY.all;
  return (
    <EmptyState
      title={copy.title}
      action={
        filter.view === "all" ? (
          <Button size="sm" variant="outline" icon={<RefreshCw size={13} />} onClick={() => void scanNow(topicId)}>
            Scan now
          </Button>
        ) : undefined
      }
    >
      {copy.body}
    </EmptyState>
  );
}
