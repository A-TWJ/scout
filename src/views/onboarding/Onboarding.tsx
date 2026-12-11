import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Button, cx } from "../../components/ui";
import { api, errMsg } from "../../lib/api";
import { useApp } from "../../lib/store";
import type { Topic } from "../../lib/types";
import { isUsable } from "../settings/ai/providerMeta";
import { ConnectAiStep } from "./steps/ConnectAiStep";
import { DoneStep } from "./steps/DoneStep";
import { NotifyStep } from "./steps/NotifyStep";
import { TopicStep } from "./steps/TopicStep";
import { WelcomeStep } from "./steps/WelcomeStep";

const STEPS = [
  { id: "welcome", label: "Welcome" },
  { id: "ai", label: "Connect AI" },
  { id: "topic", label: "First topic" },
  { id: "notify", label: "Notifications" },
  { id: "done", label: "Done" },
] as const;

export default function Onboarding() {
  const settings = useApp((s) => s.settings);
  const loadSettings = useApp((s) => s.loadSettings);
  const updateSettings = useApp((s) => s.updateSettings);
  const loadTopics = useApp((s) => s.loadTopics);
  const selectTopic = useApp((s) => s.selectTopic);
  const navigate = useApp((s) => s.navigate);

  const [step, setStep] = useState(0);
  const [topic, setTopic] = useState<Topic | null>(null);
  const [notifications, setNotifications] = useState(false);
  const [aiReady, setAiReady] = useState(false);
  const [finishing, setFinishing] = useState(false);

  useEffect(() => {
    if (!settings) loadSettings().catch(() => undefined);
  }, [settings, loadSettings]);

  // Re-check the active provider whenever the AI step may have changed it.
  useEffect(() => {
    api
      .listProviders()
      .then((list) => setAiReady(list.some((p) => p.id === settings?.activeProvider && isUsable(p))))
      .catch(() => setAiReady(false));
  }, [settings?.activeProvider, step]);

  const next = () => setStep((s) => Math.min(s + 1, STEPS.length - 1));
  const back = () => setStep((s) => Math.max(s - 1, 0));

  const finish = async () => {
    setFinishing(true);
    try {
      await updateSettings({ onboardingDone: true });
    } catch (e) {
      toast.error(`Couldn't save settings: ${errMsg(e)}`);
    }
    await loadTopics().catch(() => undefined);
    if (topic) {
      api.scanNow(topic.id).catch((e) => toast.error(`Couldn't start the scan: ${errMsg(e)}`));
      selectTopic(topic.id);
    } else {
      navigate({ name: "inbox" });
    }
    setFinishing(false);
  };

  return (
    <div className="flex h-full flex-col bg-bg">
      <header className="flex h-14 shrink-0 items-center gap-6 px-6">
        <ol className="flex flex-1 items-center gap-1.5" aria-label="Setup progress">
          {STEPS.map((s, i) => (
            <li key={s.id} className="flex max-w-36 flex-1 flex-col gap-1.5" aria-current={i === step ? "step" : undefined}>
              <span className={cx("h-[3px] rounded-full transition-colors duration-300", i <= step ? "bg-fg" : "bg-border")} />
              <span className={cx("text-[11.5px] transition-colors", i === step ? "font-medium text-fg" : "text-faint")}>{s.label}</span>
            </li>
          ))}
        </ol>
        {step < STEPS.length - 1 && (
          <Button variant="ghost" size="sm" onClick={finish} loading={finishing}>
            Skip setup
          </Button>
        )}
      </header>

      <main className="min-h-0 flex-1 overflow-y-auto">
        <div key={step} className="mx-auto w-full max-w-[680px] px-8 pb-16 pt-[8vh] animate-slide-up">
          {step === 0 && <WelcomeStep onNext={next} />}
          {step === 1 && <ConnectAiStep onNext={next} onBack={back} />}
          {step === 2 && <TopicStep created={topic} onCreated={setTopic} onNext={next} onBack={back} onConfigureAi={() => setStep(1)} />}
          {step === 3 && (
            <NotifyStep topic={topic} onTopicChange={setTopic} onChannelAdded={() => setNotifications(true)} onNext={next} onBack={back} />
          )}
          {step === 4 && <DoneStep aiReady={aiReady} topic={topic} notifications={notifications} finishing={finishing} onFinish={finish} onBack={back} />}
        </div>
      </main>
    </div>
  );
}
