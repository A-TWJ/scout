import { Search } from "lucide-react";
import { useState } from "react";
import { Label, Note } from "../../../components/forms/layout";
import { Button, Input, cx } from "../../../components/ui";
import { api, errMsg } from "../../../lib/api";
import type { FollowAuthor } from "../../../lib/types";

/** Kinds that follow one paper or author; they are set up with this picker instead of the plain form. */
export const FOLLOW_KINDS = ["citations", "author"];

const short = (s: string, n: number) => (s.length > n ? `${s.slice(0, n).trimEnd()}…` : s);

/** The label the backend gives a followed paper or author (sources/follow.rs). */
export function followLabel(kind: string, name: string): string {
  if (kind === "citations") return name ? `Citations of “${short(name, 60)}”` : "Citations";
  return name ? `New by ${name}` : "Author";
}

/** Finds the paper (DOI, arXiv id, OpenAlex URL or exact title) or the author (name or ORCID) to follow. */
export function FollowPicker({
  kind,
  params,
  onPick,
}: {
  kind: string;
  params: Record<string, unknown>;
  onPick: (params: Record<string, unknown>, label: string) => void;
}) {
  const paper = kind === "citations";
  const [q, setQ] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [authors, setAuthors] = useState<FollowAuthor[] | null>(null);

  const currentId = String((paper ? params.workId : params.authorId) ?? "");
  const currentName = String((paper ? params.title : params.name) ?? "");

  const find = async () => {
    if (!q.trim()) return;
    setBusy(true);
    setError(null);
    setAuthors(null);
    try {
      if (paper) {
        const found = await api.resolvePaper(q);
        if (!found.paper) throw new Error("OpenAlex has no id for this paper.");
        onPick({ workId: found.paper.id, title: found.paper.title }, followLabel(kind, found.paper.title));
        setQ("");
      } else {
        const list = await api.searchAuthors(q);
        setAuthors(list);
        if (!list.length) setError("No author by that name on OpenAlex.");
      }
    } catch (e) {
      setError(errMsg(e));
    } finally {
      setBusy(false);
    }
  };

  const pickAuthor = (a: FollowAuthor) => {
    onPick({ authorId: a.id, name: a.name }, followLabel(kind, a.name));
    setAuthors(null);
    setQ("");
  };

  return (
    <div className="space-y-3">
      {currentId && (
        <Note tone="good">
          {paper ? "Following new citations of " : "Following new work by "}
          <span className="font-medium">{currentName || currentId}</span>
          <span className="ml-1.5 font-mono text-[11px] text-faint">{currentId}</span>
        </Note>
      )}
      <div>
        <Label htmlFor="follow-q">{currentId ? (paper ? "Change the paper" : "Change the author") : paper ? "Paper" : "Author"}</Label>
        <form
          className="flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            void find();
          }}
        >
          <Input
            id="follow-q"
            autoFocus={!currentId}
            value={q}
            onChange={(e) => setQ(e.target.value)}
            placeholder={paper ? "DOI, arXiv id, OpenAlex URL or exact title" : "Author name or ORCID"}
          />
          <Button type="submit" loading={busy} icon={<Search size={13} />} disabled={!q.trim()}>
            {paper ? "Look up" : "Search"}
          </Button>
        </form>
        <div className="mt-1 text-xs text-muted">
          {paper
            ? "For example 10.1145/3292500.3330701, arXiv:1706.03762 or https://openalex.org/W2741809807."
            : "Pick the right person from the results: the institution and number of works help tell namesakes apart."}
        </div>
      </div>
      {error && <Note tone="bad">{error}</Note>}
      {authors && authors.length > 0 && (
        <ul className="divide-y divide-border rounded-lg border border-border">
          {authors.map((a) => (
            <li key={a.id}>
              <button
                type="button"
                onClick={() => pickAuthor(a)}
                className={cx("flex w-full items-baseline gap-3 px-3 py-2 text-left transition-colors hover:bg-hover", a.id === currentId && "bg-hover/60")}
              >
                <span className="text-[13px] font-medium text-fg">{a.name}</span>
                <span className="min-w-0 flex-1 truncate text-[12px] text-muted">{a.detail}</span>
                {a.orcid && <span className="font-mono text-[11px] text-faint">{a.orcid}</span>}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
