// Dropping a PDF anywhere on the window opens "Find a paper" on it.

import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { useApp } from "../lib/store";
import { useUi } from "./useUi";

const isPdf = (path: string) => /\.pdf$/i.test(path);

/** Listens for files dragged onto the window. True while a PDF is dragged over it. */
export function useFileDrop(): boolean {
  const [dragging, setDragging] = useState(false);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    // Onboarding has no "Find a paper" dialog to open.
    const enabled = () => useApp.getState().route.name !== "onboarding";
    getCurrentWebview()
      .onDragDropEvent(({ payload }) => {
        if (payload.type === "enter") setDragging(enabled() && payload.paths.some(isPdf));
        else if (payload.type === "leave") setDragging(false);
        else if (payload.type === "drop") {
          setDragging(false);
          if (!enabled() || payload.paths.length === 0) return;
          const pdfs = payload.paths.filter(isPdf);
          if (pdfs.length === 0) {
            toast("Scout can only read PDFs.");
            return;
          }
          if (pdfs.length > 1) toast("Scout opened the first PDF; drop the others one at a time.");
          useUi.getState().setFindPaperFile(pdfs[0]);
        }
      })
      .then((un) => (disposed ? un() : (unlisten = un)))
      .catch((e) => console.warn("Scout: file drop unavailable", e));
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  return dragging;
}
