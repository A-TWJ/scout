// Dropping PDFs anywhere on the window opens "Find a paper" on them.

import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { openPdfs } from "../components/inbox/actions";
import { useApp } from "../lib/store";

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
          openPdfs(pdfs);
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
