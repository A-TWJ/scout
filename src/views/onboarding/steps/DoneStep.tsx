import { Check, Minus } from "lucide-react";
import type { ReactNode } from "react";
import { RadarSweep } from "../../../components/forms/brand";
import { Button, cx } from "../../../components/ui";
import type { Topic } from "../../../lib/types";
import { StepNav } from "./StepChrome";

export function DoneStep({
  aiReady,
  topic,
  notifications,
  finishing,
  onFinish,
  onBack,
}: {
  aiReady: boolean;
  topic: Topic | null;
  notifications: boolean;
  finishing: boolean;
  onFinish: () => void;
  onBack: () => void;
}) {
  return (
    <div className="flex flex-col items-center text-center">
      <RadarSweep size={112} />
      <h1 className="mt-8 text-[30px] font-semibold tracking-[-0.025em] text-fg">{topic ? "Scout is on it." : "You're all set."}</h1>
      <p className="mt-2 max-w-[46ch] text-[13.5px] leading-relaxed text-muted">
        {topic
          ? `The first scan of ${topic.name} starts when you open the inbox. New items appear as they're found and scored.`
          : "Create a topic whenever you're ready. To read a paper now, type its title, DOI or link in the inbox search box and click Find online, or drop a PDF on the window."}
      </p>

      <ul className="mt-8 w-full max-w-sm divide-y divide-border rounded-xl border border-border bg-surface text-left shadow-card">
        <Status ok={aiReady} label="AI provider" detail={aiReady ? "Connected" : "Not set up. Add one in Settings, AI providers."} />
        <Status ok={!!topic} label="First topic" detail={topic ? topic.name : "None yet"} />
        <Status ok={notifications} label="Notifications" detail={notifications ? "On" : "Off. Add channels in Settings."} />
      </ul>

      <Button variant="primary" size="lg" className="mt-10 px-6" loading={finishing} onClick={onFinish}>
        {topic ? "Start scanning" : "Open Scout"}
      </Button>
      <div className="w-full">
        <StepNav onBack={onBack} />
      </div>
    </div>
  );
}

function Status({ ok, label, detail }: { ok: boolean; label: string; detail: ReactNode }) {
  return (
    <li className="flex items-center gap-3 px-4 py-2.5">
      <span className={cx("flex h-5 w-5 items-center justify-center rounded-full", ok ? "bg-good text-white" : "bg-subtle text-faint")}>
        {ok ? <Check size={12} strokeWidth={3} /> : <Minus size={12} />}
      </span>
      <span className="text-[13px] font-medium text-fg">{label}</span>
      <span className="ml-auto truncate text-[12px] text-muted">{detail}</span>
    </li>
  );
}
