import { useEffect } from "react";
import { canLeaveEditor, scanNow } from "../components/inbox/actions";
import { useApp } from "../lib/store";
import { focusSearch, isTypingTarget, useUi } from "./useUi";

export const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
export const MOD = isMac ? "⌘" : "Ctrl";

/** App-wide shortcuts: Mod+R scan, Mod+, settings, Mod+K palette, "/" search, "?" the list of them. */
export function useGlobalHotkeys() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = isMac ? e.metaKey : e.ctrlKey;
      const key = e.key.toLowerCase();
      if (mod && !e.altKey && key === "k") {
        e.preventDefault();
        const ui = useUi.getState();
        ui.setPaletteOpen(!ui.paletteOpen);
        return;
      }
      if (mod && !e.altKey && !e.shiftKey && key === "r") {
        // Always swallow it: reloading the webview would drop the app state.
        e.preventDefault();
        void scanNow(useApp.getState().selectedTopicId);
        return;
      }
      if (mod && e.key === ",") {
        e.preventDefault();
        void canLeaveEditor().then((ok) => ok && useApp.getState().navigate({ name: "settings" }));
        return;
      }
      if (e.key === "?" && !mod && !e.altKey && !isTypingTarget(e.target)) {
        e.preventDefault();
        useUi.getState().setShortcutsOpen(true);
        return;
      }
      if (e.key === "/" && !mod && !e.altKey && !isTypingTarget(e.target)) {
        const app = useApp.getState();
        if (app.route.name !== "inbox") app.navigate({ name: "inbox" });
        e.preventDefault();
        requestAnimationFrame(focusSearch);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}
