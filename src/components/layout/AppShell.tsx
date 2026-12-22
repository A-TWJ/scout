import type { ReactNode } from "react";
import { usePersistedNumber } from "../../hooks/usePersistedNumber";
import { FindPaperDialog } from "../inbox/FindPaperDialog";
import { useApp } from "../../lib/store";
import { CommandPalette } from "./CommandPalette";
import { LogPanel } from "./LogPanel";
import { Sidebar } from "./Sidebar";
import { Splitter } from "./Splitter";
import { StatusBar } from "./StatusBar";

const SIDEBAR_DEFAULT = 232;

/**
 * Sidebar, the routed main pane, the activity drawer and the status bar.
 * Settings and the topic editor are full-width pages with their own navigation, so the sidebar is inbox-only.
 */
export function AppShell({ children }: { children: ReactNode }) {
  const [sidebarWidth, setSidebarWidth] = usePersistedNumber("scout.sidebarWidth", SIDEBAR_DEFAULT, 188, 360);
  const showSidebar = useApp((s) => s.route.name === "inbox");
  return (
    <div className="flex h-full flex-col bg-bg">
      <div className="flex min-h-0 flex-1">
        {showSidebar && (
          <>
            <div style={{ width: sidebarWidth }} className="h-full shrink-0">
              <Sidebar />
            </div>
            <Splitter label="Resize sidebar" width={sidebarWidth} onResize={setSidebarWidth} onReset={() => setSidebarWidth(SIDEBAR_DEFAULT)} />
          </>
        )}
        <main className="h-full min-w-0 flex-1 overflow-hidden bg-surface">{children}</main>
      </div>
      <LogPanel />
      <StatusBar />
      <CommandPalette />
      <FindPaperDialog />
    </div>
  );
}
