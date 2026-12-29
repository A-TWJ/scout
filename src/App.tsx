// Routes between the inbox and the views owned by the settings UI.
import * as RTooltip from "@radix-ui/react-tooltip";
import { Suspense, lazy, useEffect, useRef } from "react";
import { Toaster, toast } from "sonner";
import { AppShell } from "./components/layout/AppShell";
import { Spinner } from "./components/ui";
import { DropOverlay } from "./components/layout/DropOverlay";
import { ShortcutsDialog } from "./components/layout/ShortcutsDialog";
import { UpdateDialog, announceUpdate } from "./components/layout/UpdateDialog";
import { openImportedTopic } from "./components/inbox/actions";
import { usd } from "./components/inbox/format";
import { useBackendEvents } from "./hooks/useBackendEvents";
import { useFileDrop } from "./hooks/useFileDrop";
import { useGlobalHotkeys } from "./hooks/useHotkeys";
import { useTheme } from "./hooks/useTheme";
import { useUi } from "./hooks/useUi";
import { api, errMsg } from "./lib/api";
import { useApp } from "./lib/store";
import { graphKey } from "./views/graph/graphKey";
import InboxView from "./views/inbox/InboxView";
import Onboarding from "./views/onboarding/Onboarding";
import SettingsView from "./views/settings/SettingsView";
import TopicEditor from "./views/topic/TopicEditor";
import { ImportTopicDialog } from "./views/topic/TopicJsonDialogs";

// The citation graph brings React Flow, loaded the first time a graph is opened.
const GraphView = lazy(() => import("./views/graph/GraphView"));
// The document reader brings PDF.js, loaded the first time a document is opened.
const DocumentView = lazy(() => import("./views/reader/DocumentView"));

export default function App() {
  const route = useApp((s) => s.route);
  const theme = useTheme();
  useInitialLoad();
  useBackendEvents();
  const dropping = useFileDrop();
  useGlobalHotkeys();
  useBudgetAlerts();
  const importing = useUi((s) => s.importTopicOpen);

  return (
    <RTooltip.Provider delayDuration={350}>
      {route.name === "onboarding" ? (
        <Onboarding />
      ) : (
        <AppShell>
          {route.name === "settings" && <SettingsView initialTab={route.tab} />}
          {route.name === "topic-editor" && <TopicEditor topicId={route.topicId} />}
          {route.name === "inbox" && <InboxView />}
          {route.name === "reader" && (
            <Suspense
              fallback={
                <div className="flex h-full items-center justify-center text-muted">
                  <Spinner />
                </div>
              }
            >
              <DocumentView key={route.itemId} itemId={route.itemId} page={route.page} note={route.note} />
            </Suspense>
          )}
          {route.name === "graph" && (
            <Suspense
              fallback={
                <div className="flex h-full items-center justify-center text-muted">
                  <Spinner />
                </div>
              }
            >
              <GraphView key={graphKey(route.seed)} topicId={route.topicId} seed={route.seed} basis={route.basis} back={route.back} pick={route.pick} />
            </Suspense>
          )}
        </AppShell>
      )}
      <UpdateDialog />
      <ShortcutsDialog />
      <ImportTopicDialog open={importing} onOpenChange={useUi.getState().setImportTopicOpen} onImported={(t) => void openImportedTopic(t)} />
      {dropping && <DropOverlay />}
      <Toaster
        theme={theme}
        position="bottom-right"
        offset={40}
        gap={8}
        visibleToasts={4}
        toastOptions={{
          classNames: {
            toast: "!rounded-lg !border !border-border !bg-elevated !text-fg !shadow-pop !font-sans !text-[13px] !gap-2.5 !py-3",
            title: "!font-medium !text-fg",
            description: "!text-muted !text-[12px] ![overflow-wrap:anywhere]",
            actionButton: "!bg-fg !text-bg !rounded-md !text-[12px] !font-medium",
            cancelButton: "!bg-subtle !text-muted !rounded-md",
            error: "[&_[data-icon]]:!text-bad",
            success: "[&_[data-icon]]:!text-good",
            warning: "[&_[data-icon]]:!text-warn",
          },
        }}
      />
    </RTooltip.Provider>
  );
}

/** Says so when this month's AI spend passes four fifths of the budget, and when it reaches it.
 *  Only as it happens: what was already spent at start is shown in the status bar. */
function useBudgetAlerts() {
  const month = useApp((s) => s.scan?.monthCostUsd ?? null);
  const budget = useApp((s) => s.settings?.monthlyBudgetUsd ?? 0);
  const stops = useApp((s) => !!s.settings?.budgetStopsScans);
  const before = useRef<number | null>(null);
  useEffect(() => {
    const was = before.current;
    before.current = month;
    if (month == null || was == null || budget <= 0 || month <= was) return;
    const crossed = (share: number) => was < budget * share && month >= budget * share;
    const show = { action: { label: "Usage", onClick: () => useApp.getState().navigate({ name: "settings", tab: "usage" }) } };
    if (crossed(1)) {
      toast.warning(`AI budget reached: ${usd(month)} of ${usd(budget)} this month`, {
        ...show,
        description: stops ? "Scans stop scoring and analyzing on their own until next month." : "Scout keeps working; this is only a warning.",
        duration: 15_000,
      });
    } else if (crossed(0.8)) {
      toast(`AI spend is at ${usd(month)} of your ${usd(budget)} budget this month`, show);
    }
  }, [month, budget, stops]);
}

/** Loads settings, topics and stats once, then routes to onboarding if needed. */
function useInitialLoad() {
  const done = useRef(false);
  useEffect(() => {
    if (done.current) return;
    done.current = true;
    const s = useApp.getState();
    s.loadSettings()
      .then(() => {
        const settings = useApp.getState().settings;
        if (settings && !settings.onboardingDone) useApp.getState().navigate({ name: "onboarding" });
        if (settings?.checkUpdates) {
          api
            .checkUpdates()
            .then((u) => u.available && announceUpdate(u))
            .catch(() => {});
        }
      })
      .catch((e) => toast.error(`Couldn't load settings: ${errMsg(e)}`));
    s.loadTopics().catch((e) => toast.error(`Couldn't load topics: ${errMsg(e)}`));
    s.loadStats().catch(() => {});
  }, []);
}
