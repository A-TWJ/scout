import { open, save } from "@tauri-apps/plugin-dialog";
import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import { relaunch } from "@tauri-apps/plugin-process";
import { FolderOpen, HardDriveDownload, HardDriveUpload, Monitor, Moon, Sun } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { confirmDestructive } from "../../components/forms/confirm";
import { CommitNumber, Segmented } from "../../components/forms/controls";
import { SourceKeysGroup } from "./SourceKeysGroup";
import { Group, PageHeader, Row } from "../../components/forms/layout";
import { announceUpdate } from "../../components/layout/UpdateDialog";
import { Button, Input, Switch, Textarea } from "../../components/ui";
import { api, errMsg } from "../../lib/api";
import { applyTheme, useApp } from "../../lib/store";
import type { LibrarySettings, Settings } from "../../lib/types";
import { useSettingsPatch } from "./useSettingsPatch";

const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

export default function GeneralTab() {
  const settings = useApp((s) => s.settings) as Settings;
  const patch = useSettingsPatch();

  // Turning betas on looks for one right away, so the choice has a visible effect.
  const setBeta = async (betaUpdates: boolean) => {
    if (!(await patch({ betaUpdates })) || !betaUpdates) return;
    api
      .checkUpdates()
      .then((u) => (u.available ? announceUpdate(u) : toast(`You're up to date (${u.current})`, { description: "Scout will offer the next beta when it's out." })))
      .catch((e) => toast.error(`Couldn't check for updates: ${errMsg(e)}`));
  };

  const setTheme = (theme: Settings["theme"]) => {
    applyTheme(theme);
    void patch({ theme });
  };

  return (
    <>
      <PageHeader title="General" description="How Scout looks, starts and where it keeps your documents." />

      <Group title="Appearance">
        <Row label="Theme" help="System follows your OS light or dark setting.">
          <Segmented
            value={settings.theme}
            onChange={setTheme}
            options={[
              { value: "system", label: "System", icon: <Monitor size={13} /> },
              { value: "light", label: "Light", icon: <Sun size={13} /> },
              { value: "dark", label: "Dark", icon: <Moon size={13} /> },
            ]}
          />
        </Row>
      </Group>

      <Group title="Startup and window">
        <Row label="Start with your computer" help="Scout launches when you sign in so scheduled scans keep running.">
          <Switch checked={settings.startWithOs} onChange={(v) => void patch({ startWithOs: v })} />
        </Row>
        <Row label="Start minimized" help="Open straight to the tray instead of showing the window.">
          <Switch checked={settings.startMinimized} onChange={(v) => void patch({ startMinimized: v })} />
        </Row>
        <Row label="Keep running in the tray when closed" help="Closing the window hides it. Quit from the tray menu.">
          <Switch checked={settings.minimizeToTray} onChange={(v) => void patch({ minimizeToTray: v })} />
        </Row>
      </Group>

      <Group title="Sources">
        <ContactEmailRow value={settings.contactEmail} onSave={(contactEmail) => patch({ contactEmail })} />
        <DocumentFolderRow value={settings.downloadDir} onSave={(downloadDir) => patch({ downloadDir })} />
        <Row
          label="Look for open-access PDFs"
          help={`When a paper has no PDF Scout can download (no link, a paywall), ask Unpaywall for a free copy before falling back to the abstract. Sends the paper's DOI and your contact email to unpaywall.org.${
            settings.contactEmail ? "" : " Needs the contact email above."
          }`}
        >
          <Switch checked={settings.openAccessLookup} onChange={(v) => void patch({ openAccessLookup: v })} />
        </Row>
      </Group>

      <SourceKeysGroup />

      <LibraryGroup />

      <Group title="AI">
        <Row label="Parallel AI requests" help="How many items are scored at once. Lower it if your provider rate-limits you. The monthly budget is in Usage.">
          <CommitNumber value={settings.aiConcurrency} min={1} max={16} onCommit={(aiConcurrency) => patch({ aiConcurrency })} className="w-24" />
        </Row>
      </Group>

      <BackupGroup />

      <Group title="Updates">
        <Row label="Check for updates" help="Look for a new release on start. Nothing else is sent.">
          <Switch checked={settings.checkUpdates} onChange={(v) => void patch({ checkUpdates: v })} />
        </Row>
        <Row
          label="Get beta versions"
          help={`Also offer beta versions, with new features early. They may have bugs. Turning this off keeps your beta until a newer regular release.${
            settings.checkUpdates ? "" : " With the check above off, look for one in About → Check now."
          }`}
        >
          <Switch checked={settings.betaUpdates} onChange={(v) => void setBeta(v)} />
        </Row>
      </Group>
    </>
  );
}

const mb = (bytes: number) => `${(bytes / 1_048_576).toFixed(bytes < 10_485_760 ? 1 : 0)} MB`;

/** One file with everything Scout keeps, and the way back from it. */
function BackupGroup() {
  const [withDocuments, setWithDocuments] = useState(true);
  const [busy, setBusy] = useState<"backup" | "restore" | null>(null);

  const backUp = async () => {
    try {
      const day = new Date().toISOString().slice(0, 10);
      const path = await save({ title: "Back up Scout", defaultPath: `scout-backup-${day}.zip`, filters: [{ name: "Scout backup", extensions: ["zip"] }] });
      if (!path) return;
      setBusy("backup");
      const info = await api.createBackup(path, withDocuments);
      toast.success("Backup written", {
        description: `${info.items} items${info.withDocuments ? `, ${info.documents} documents` : ""}, ${mb(info.bytes)}. API keys are not in it.`,
        action: { label: "Show", onClick: () => void revealItemInDir(info.path).catch(() => {}) },
      });
    } catch (e) {
      toast.error(`Couldn't write the backup: ${errMsg(e)}`);
    } finally {
      setBusy(null);
    }
  };

  const restore = async () => {
    try {
      const path = await open({ multiple: false, title: "Restore a Scout backup", filters: [{ name: "Scout backup", extensions: ["zip"] }] });
      if (typeof path !== "string") return;
      setBusy("restore");
      const info = await api.inspectBackup(path);
      const made = new Date(info.createdAt * 1000).toLocaleString();
      const holds = `${info.topics} topics, ${info.items} items${info.withDocuments ? `, ${info.documents} documents` : " (no documents)"}`;
      const ok = await confirmDestructive(
        `Replace everything in Scout with the backup of ${made} (${holds})? Scout restarts. What it holds now is moved to a folder beside its data, so you can go back. API keys are not part of a backup: on another computer, enter them again.`,
        "Restore this backup?",
        "Restore and restart",
      );
      if (!ok) return;
      await api.restoreBackup(path);
      await relaunch();
    } catch (e) {
      toast.error(`Couldn't restore the backup: ${errMsg(e)}`);
    } finally {
      setBusy(null);
    }
  };

  return (
    <Group title="Backup" description="Topics, items, scores, analyses, questions and settings in one zip file, to keep safe or to move to another computer. API keys stay in this computer's keychain.">
      <Row label="Include downloaded documents" help="The PDFs Scout downloaded or you attached. Without them the file is small, and items keep their links.">
        <Switch checked={withDocuments} onChange={setWithDocuments} />
      </Row>
      <Row label="Back up" help="Scout keeps running while the file is written.">
        <Button icon={<HardDriveDownload size={14} />} loading={busy === "backup"} disabled={busy !== null} onClick={() => void backUp()}>
          Back up…
        </Button>
      </Row>
      <Row label="Restore" help="Replaces what Scout holds with a backup and restarts. The current data is kept in a folder beside it.">
        <Button icon={<HardDriveUpload size={14} />} loading={busy === "restore"} disabled={busy !== null} onClick={() => void restore()}>
          Restore…
        </Button>
      </Row>
    </Group>
  );
}

/** The two things that can be set for My papers, which otherwise needs no setup. */
function LibraryGroup() {
  const library = useApp((s) => s.library);
  const saveLibrary = useApp((s) => s.saveLibrary);
  const profile = library?.profile ?? "";
  const [draft, setDraft] = useState(profile);
  useEffect(() => setDraft(profile), [profile]);
  if (!library) return null;

  // Only what changed is sent, so the note and the switch never undo each other.
  const save = (patch: LibrarySettings) => saveLibrary(patch).catch((e) => toast.error(`Couldn't save: ${errMsg(e)}`));

  return (
    <Group title="My papers">
      <Row
        stacked
        label="About you"
        help="Optional. Who you are and what you look for in a paper. The Value of the papers you save then takes it into account; without it, each paper is judged as an expert in its own field would."
      >
        <Textarea
          value={draft}
          rows={3}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={() => draft.trim() !== library.profile && void save({ profile: draft })}
          placeholder="For example: an engineer who builds measurement tools and cares about results that were tested on real data."
        />
      </Row>
      <Row label="Analyze papers when I save them" help="Runs the deep analysis of the full document right away, with your deep analysis model, instead of the quick triage.">
        <Switch checked={library.automation.autoAnalyze} onChange={(v) => void save({ autoAnalyze: v })} />
      </Row>
    </Group>
  );
}

function ContactEmailRow({ value, onSave }: { value: string; onSave: (v: string) => Promise<boolean> }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const invalid = draft.trim() !== "" && !EMAIL_RE.test(draft.trim());

  const commit = () => {
    const v = draft.trim();
    if (v === value || invalid) return;
    void onSave(v).then((ok) => ok && toast.success(v ? "Contact email saved" : "Contact email removed"));
  };

  return (
    <Row
      stacked
      label="Contact email"
      help="Scholarly APIs such as Crossref and PubMed ask apps to identify themselves. With an email Crossref gives you faster, more reliable access. It is only sent to scholarly sources, and to Unpaywall when the lookup below is on."
    >
      <Input
        type="email"
        value={draft}
        placeholder="you@example.org"
        onChange={(e) => setDraft(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
        className={invalid ? "max-w-sm border-bad focus:border-bad" : "max-w-sm"}
      />
      {invalid && <div className="mt-1 text-xs text-bad">That doesn't look like an email address.</div>}
    </Row>
  );
}

function DocumentFolderRow({ value, onSave }: { value: string; onSave: (v: string) => Promise<boolean> }) {
  const choose = async () => {
    try {
      const picked = await open({ directory: true, multiple: false, defaultPath: value || undefined, title: "Choose document folder" });
      if (typeof picked === "string" && picked !== value) {
        if (await onSave(picked)) toast.success("Document folder changed");
      }
    } catch (e) {
      toast.error(errMsg(e));
    }
  };

  return (
    <Row stacked label="Document folder" help="Where downloaded PDFs and articles are saved.">
      <div className="flex items-center gap-2">
        <div className="flex h-8 min-w-0 flex-1 items-center rounded-md border border-border bg-subtle px-2.5 font-mono text-[12px] text-muted selectable">
          <span className="truncate" title={value}>
            {value || "Default (inside Scout's data folder)"}
          </span>
        </div>
        <Button onClick={choose}>Choose…</Button>
        {value && (
          <Button
            variant="ghost"
            size="icon"
            aria-label="Open folder"
            title="Open folder"
            onClick={() => openPath(value).catch((e) => toast.error(errMsg(e)))}
          >
            <FolderOpen size={15} />
          </Button>
        )}
      </div>
    </Row>
  );
}
