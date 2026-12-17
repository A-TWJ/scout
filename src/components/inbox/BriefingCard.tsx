import { Sparkles, X } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { api, errMsg } from "../../lib/api";
import { useApp } from "../../lib/store";
import type { TopicBriefing } from "../../lib/types";
import { Tip } from "../ui";
import { shortAgo, toMs } from "./format";

/** The latest digest briefing of the selected topic, above its item list, until dismissed. */
export function BriefingCard() {
  const topicId = useApp((s) => s.selectedTopicId);
  const version = useApp((s) => s.itemsVersion);
  const [briefing, setBriefing] = useState<TopicBriefing | null>(null);

  useEffect(() => {
    if (topicId == null) {
      setBriefing(null);
      return;
    }
    let live = true;
    api
      .topicBriefing(topicId)
      .then((b) => live && setBriefing(b))
      .catch(() => live && setBriefing(null));
    return () => {
      live = false;
    };
  }, [topicId, version]);

  if (!briefing || briefing.topicId !== topicId) return null;

  const dismiss = () => {
    setBriefing(null);
    api.dismissBriefing(briefing.topicId).catch((e) => toast.error(errMsg(e)));
  };

  const lines = briefing.text.split("\n").filter((l) => l.trim());
  const bullets = lines.filter((l) => l.startsWith("- ")).map((l) => l.slice(2));
  const prose = lines.filter((l) => !l.startsWith("- "));

  return (
    <div className="animate-fade-in border-b border-border bg-accent-soft/40 px-4 py-3">
      <div className="mb-1 flex items-center gap-1.5 text-[11.5px] text-muted">
        <Sparkles size={12} className="text-accent" />
        <span className="font-medium text-fg">Briefing</span>
        <span>
          · {briefing.itemCount} items · {shortAgo(new Date(toMs(briefing.createdAt)))}
        </span>
        <Tip label="Dismiss">
          <button
            type="button"
            onClick={dismiss}
            aria-label="Dismiss briefing"
            className="ml-auto flex h-5 w-5 items-center justify-center rounded text-faint hover:bg-hover hover:text-fg"
          >
            <X size={12} />
          </button>
        </Tip>
      </div>
      <div className="selectable space-y-1 text-[12.5px] leading-relaxed text-fg">
        {prose.map((l, i) => (
          <p key={i}>{l}</p>
        ))}
        {bullets.length > 0 && (
          <ul className="list-disc space-y-0.5 pl-4">
            {bullets.map((l, i) => (
              <li key={i}>{l}</li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}
