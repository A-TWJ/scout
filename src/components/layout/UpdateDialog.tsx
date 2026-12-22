// The in-app update flow: release notes, then download, install and restart
// through the signed Tauri updater. Falls back to the release page when this
// copy can't update itself (Linux .deb/.rpm, no signed update, any error).

import { openUrl } from "@tauri-apps/plugin-opener";
import { relaunch } from "@tauri-apps/plugin-process";
import { Update } from "@tauri-apps/plugin-updater";
import { Download, ExternalLink } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { create } from "zustand";
import { api, errMsg } from "../../lib/api";
import type { UpdateInfo } from "../../lib/types";
import { Markdown } from "../forms/Markdown";
import { Note } from "../forms/layout";
import { Button, Dialog, Spinner } from "../ui";

const useUpdateDialog = create<{ info: UpdateInfo | null }>(() => ({ info: null }));

/** Opens the update dialog for a release found by `api.checkUpdates`. */
export const showUpdate = (info: UpdateInfo) => useUpdateDialog.setState({ info });

/** The notice for a newer release, with an Update button that opens the dialog. */
export function announceUpdate(info: UpdateInfo) {
  toast(`Scout ${info.latest} is available`, {
    description: `You have ${info.current}.`,
    duration: 15000,
    action: { label: "Update", onClick: () => showUpdate(info) },
  });
}

type Step =
  | { name: "checking" }
  | { name: "ready"; update: Update }
  | { name: "manual"; reason: string }
  | { name: "downloading"; done: number; total?: number }
  | { name: "restarting" };

const MANUAL_HINT = "This copy of Scout can't update itself. Download the new version from the release page.";

const mb = (bytes: number) => (bytes / 1048576).toFixed(1);

export function UpdateDialog() {
  const info = useUpdateDialog((s) => s.info);
  const [step, setStep] = useState<Step>({ name: "checking" });
  // The pending update holds a resource in the backend; released on close unless installed.
  const pending = useRef<Update | null>(null);

  useEffect(() => {
    if (!info) return;
    let cancelled = false;
    if (!info.installable) {
      setStep({ name: "manual", reason: MANUAL_HINT });
      return;
    }
    setStep({ name: "checking" });
    api
      .prepareUpdate()
      .then((meta) => meta && new Update(meta))
      .then((update) => {
        if (cancelled) {
          void update?.close();
        } else if (update) {
          pending.current = update;
          setStep({ name: "ready", update });
        } else {
          setStep({ name: "manual", reason: "No signed update for this system was found. Download it from the release page." });
        }
      })
      .catch((e) => {
        if (!cancelled) setStep({ name: "manual", reason: `The update can't be installed from here (${errMsg(e)}). Download it from the release page.` });
      });
    return () => {
      cancelled = true;
      void pending.current?.close().catch(() => {});
      pending.current = null;
    };
  }, [info]);

  const busy = step.name === "downloading" || step.name === "restarting";
  const close = () => {
    if (!busy) useUpdateDialog.setState({ info: null });
  };

  const install = async (update: Update) => {
    pending.current = null;
    let done = 0;
    let total: number | undefined;
    let shown = -1;
    setStep({ name: "downloading", done: 0 });
    try {
      await update.downloadAndInstall((e) => {
        if (e.event === "Started") total = e.data.contentLength;
        else if (e.event === "Progress") done += e.data.chunkLength;
        // One render per percent (or per MB when the size is unknown).
        const mark = total ? Math.floor((done / total) * 100) : Math.floor(done / 1048576);
        if (mark !== shown || e.event === "Finished") {
          shown = mark;
          setStep({ name: "downloading", done, total });
        }
      });
      // On Windows the installer has already closed Scout and starts it again.
      setStep({ name: "restarting" });
      await relaunch();
    } catch (e) {
      setStep({ name: "manual", reason: `The update failed: ${errMsg(e)}. You can download it from the release page instead.` });
    }
  };

  if (!info) return null;
  // The release's own notes say what changed. Its download list and checksums are for the
  // release page, and the beta note is shown above already.
  const notes = (info.notes || (step.name === "ready" && step.update.body) || "")
    .split(/^#{2,3} Downloads\s*$/m)[0]
    .replace(/^\s*\*\*This is a beta version\*\*[^\n]*\n+/, "")
    .trim();
  const pct = step.name === "downloading" && step.total ? Math.min(100, Math.round((step.done / step.total) * 100)) : null;

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && close()}
      title={`Scout ${info.latest} is available`}
      description={`You have ${info.current}.`}
      width={520}
      footer={
        step.name === "manual" ? (
          <>
            <Button variant="ghost" onClick={close}>
              Close
            </Button>
            <Button
              variant="primary"
              icon={<ExternalLink size={13} />}
              onClick={() => openUrl(info.url).catch((e) => toast.error(errMsg(e)))}
            >
              Open release page
            </Button>
          </>
        ) : (
          <>
            <Button variant="ghost" disabled={busy} onClick={close}>
              Later
            </Button>
            <Button
              variant="primary"
              icon={<Download size={13} />}
              loading={step.name !== "ready"}
              onClick={() => step.name === "ready" && void install(step.update)}
            >
              Download and install
            </Button>
          </>
        )
      }
    >
      <div className="space-y-3">
        {info.prerelease && (
          <Note>This is a beta version, for trying new features before everyone else. It may have bugs.</Note>
        )}
        {notes ? (
          <div className="max-h-64 overflow-y-auto rounded-lg border border-border bg-subtle px-3.5 py-3">
            <Markdown>{notes}</Markdown>
          </div>
        ) : (
          <p className="text-[12.5px] text-muted">See the release page for what changed.</p>
        )}
        {step.name === "manual" && <Note tone="warn">{step.reason}</Note>}
        {step.name === "downloading" && (
          <div className="flex items-center gap-3 text-[12px] text-muted">
            <div
              className="h-1.5 flex-1 overflow-hidden rounded-full bg-subtle"
              role="progressbar"
              aria-valuenow={pct ?? undefined}
              aria-valuemin={0}
              aria-valuemax={100}
            >
              <div className="h-full rounded-full bg-fg transition-[width] duration-300" style={{ width: `${pct ?? 0}%` }} />
            </div>
            <span className="font-mono tabular-nums">
              {step.total ? `${mb(step.done)} / ${mb(step.total)} MB` : `${mb(step.done)} MB`}
            </span>
          </div>
        )}
        {step.name === "restarting" && (
          <div className="flex items-center gap-2 text-[12.5px] text-muted">
            <Spinner className="h-3.5 w-3.5" /> Installed. Restarting Scout…
          </div>
        )}
      </div>
    </Dialog>
  );
}
