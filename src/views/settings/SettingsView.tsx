import { Bell, Cpu, Info, SlidersHorizontal, ChartColumn, Plug } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { toast } from "sonner";
import { BackToInbox } from "../../components/forms/layout";
import { Spinner, cx } from "../../components/ui";
import { errMsg } from "../../lib/api";
import { useApp } from "../../lib/store";
import AboutTab from "./AboutTab";
import GeneralTab from "./GeneralTab";
import IntegrationsTab from "./IntegrationsTab";
import ProvidersTab from "./ai/ProvidersTab";
import NotificationsTab from "./notifications/NotificationsTab";
import UsageTab from "./usage/UsageTab";

export type SettingsTab = "general" | "ai" | "notifications" | "integrations" | "usage" | "about";

const TABS: { id: SettingsTab; label: string; icon: ReactNode }[] = [
  { id: "general", label: "General", icon: <SlidersHorizontal size={15} /> },
  { id: "ai", label: "AI providers", icon: <Cpu size={15} /> },
  { id: "notifications", label: "Notifications", icon: <Bell size={15} /> },
  { id: "integrations", label: "Integrations", icon: <Plug size={15} /> },
  { id: "usage", label: "Usage", icon: <ChartColumn size={15} /> },
  { id: "about", label: "About", icon: <Info size={15} /> },
];

export default function SettingsView({ initialTab }: { initialTab?: SettingsTab }) {
  const [tab, setTab] = useState<SettingsTab>(initialTab ?? "general");
  const settings = useApp((s) => s.settings);
  const loadSettings = useApp((s) => s.loadSettings);

  useEffect(() => {
    if (initialTab) setTab(initialTab);
  }, [initialTab]);

  useEffect(() => {
    if (!settings) loadSettings().catch((e) => toast.error(`Couldn't load settings: ${errMsg(e)}`));
  }, [settings, loadSettings]);

  return (
    <div className="flex h-full bg-bg animate-fade-in">
      <nav className="flex w-56 shrink-0 flex-col border-r border-border px-3 py-4" aria-label="Settings sections">
        <div className="px-1">
          <BackToInbox />
        </div>
        <div className="mb-2 mt-5 px-2.5 text-[12px] font-medium text-faint">Settings</div>
        <ul className="space-y-px">
          {TABS.map((t) => (
            <li key={t.id}>
              <button
                type="button"
                onClick={() => setTab(t.id)}
                aria-current={tab === t.id ? "page" : undefined}
                className={cx(
                  "flex h-8 w-full items-center gap-2.5 rounded-md px-2.5 text-[13px] transition-colors",
                  tab === t.id ? "bg-hover font-medium text-fg" : "text-muted hover:bg-hover/60 hover:text-fg",
                )}
              >
                <span className={tab === t.id ? "text-fg" : "text-faint"}>{t.icon}</span>
                {t.label}
              </button>
            </li>
          ))}
        </ul>
      </nav>

      <main className="min-w-0 flex-1 overflow-y-auto">
        <div key={tab} className="mx-auto max-w-[760px] px-10 pb-20 pt-10 animate-fade-in">
          {!settings ? (
            <div className="flex justify-center py-20 text-muted">
              <Spinner />
            </div>
          ) : (
            <>
              {tab === "general" && <GeneralTab />}
              {tab === "ai" && <ProvidersTab />}
              {tab === "notifications" && <NotificationsTab />}
              {tab === "integrations" && <IntegrationsTab />}
              {tab === "usage" && <UsageTab />}
              {tab === "about" && <AboutTab />}
            </>
          )}
        </div>
      </main>
    </div>
  );
}
