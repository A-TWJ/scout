import { openPath, openUrl } from "@tauri-apps/plugin-opener";
import { Bug, Download, ExternalLink, FolderOpen, CodeXml, KeyRound, HardDrive, Send } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { toast } from "sonner";
import { Logo } from "../../components/forms/brand";
import { showUpdate } from "../../components/layout/UpdateDialog";
import { Group, Row } from "../../components/forms/layout";
import { Badge, Button } from "../../components/ui";
import { api, errMsg } from "../../lib/api";
import { useApp } from "../../lib/store";
import type { UpdateInfo } from "../../lib/types";

export const REPO_URL = "https://github.com/A-TWJ/scout";

const open = (url: string) => openUrl(url).catch((e) => toast.error(errMsg(e)));

export default function AboutTab() {
  const [version, setVersion] = useState<string>("");
  const [dataDir, setDataDir] = useState<string>("");

  useEffect(() => {
    api.appVersion().then(setVersion).catch(() => setVersion("unknown"));
    api.dataDir().then(setDataDir).catch(() => setDataDir(""));
  }, []);

  return (
    <>
      <div className="mb-10 flex items-center gap-5">
        <Logo size={72} />
        <div>
          <h1 className="text-[26px] font-semibold tracking-[-0.02em] text-fg">Scout</h1>
          <p className="mt-0.5 text-[13px] text-muted">Follow any field. Read only what's worth it.</p>
          <div className="mt-2 flex items-center gap-2 text-[12px] text-muted">
            <span className="font-mono tabular-nums">v{version || "…"}</span>
            <Badge>Apache-2.0</Badge>
          </div>
        </div>
      </div>

      <Group>
        <UpdateRow />
        <Row label="Source code" help="Scout is open source. Issues and contributions are welcome.">
          <Button icon={<CodeXml size={14} />} onClick={() => open(REPO_URL)}>
            GitHub
          </Button>
        </Row>
        <Row label="Report a problem" help="Found a bug, or something in a beta that isn't right? Open an issue on GitHub; say which version you have.">
          <Button variant="ghost" icon={<Bug size={13} />} onClick={() => open(`${REPO_URL}/issues/new`)}>
            Report
          </Button>
        </Row>
        <Row label="License" help="Apache License 2.0">
          <Button variant="ghost" icon={<ExternalLink size={13} />} onClick={() => open(`${REPO_URL}/blob/main/LICENSE`)}>
            Read
          </Button>
        </Row>
        <Row stacked label="Data folder" help="Your topics, items, settings and logs.">
          <div className="flex items-center gap-2">
            <div className="flex h-8 min-w-0 flex-1 items-center rounded-md border border-border bg-subtle px-2.5 font-mono text-[12px] text-muted selectable">
              <span className="truncate" title={dataDir}>
                {dataDir || "…"}
              </span>
            </div>
            <Button icon={<FolderOpen size={14} />} disabled={!dataDir} onClick={() => openPath(dataDir).catch((e) => toast.error(errMsg(e)))}>
              Open
            </Button>
          </div>
        </Row>
      </Group>

      <Group title="Privacy">
        <PrivacyLine icon={<KeyRound size={15} />} title="Keys stay in your OS keychain">
          API keys and channel secrets are stored by your operating system, never in Scout's database or exports.
        </PrivacyLine>
        <PrivacyLine icon={<HardDrive size={15} />} title="Your data stays on this computer">
          Topics, items, documents and scores live in the data folder above. There is no Scout account and no telemetry.
        </PrivacyLine>
        <PrivacyLine icon={<Send size={15} />} title="AI calls go straight to your provider">
          Requests travel from this computer to the provider you chose, with your key. Nothing passes through a Scout server.
        </PrivacyLine>
      </Group>
    </>
  );
}

function UpdateRow() {
  const [checking, setChecking] = useState(false);
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const beta = useApp((s) => !!s.settings?.betaUpdates);

  const check = async () => {
    setChecking(true);
    try {
      const u = await api.checkUpdates();
      setInfo(u);
      if (u.available) showUpdate(u);
      else toast.success(`You're on the latest version (${u.current})`);
    } catch (e) {
      toast.error(`Couldn't check for updates: ${errMsg(e)}`);
    } finally {
      setChecking(false);
    }
  };

  return (
    <Row
      label="Updates"
      help={
        info?.available ? (
          <span className="text-fg">
            Version {info.latest} is available. You have {info.current}.
          </span>
        ) : info ? (
          `Up to date (${info.current}).`
        ) : (
          beta ? "Scout checks GitHub releases, beta versions included. Nothing else is sent." : "Scout checks GitHub releases. Nothing else is sent."
        )
      }
    >
      {info?.available && (
        <Button variant="primary" icon={<Download size={13} />} onClick={() => showUpdate(info)}>
          Update to {info.latest}
        </Button>
      )}
      <Button loading={checking} onClick={check}>
        Check now
      </Button>
    </Row>
  );
}

function PrivacyLine({ icon, title, children }: { icon: ReactNode; title: string; children: ReactNode }) {
  return (
    <div className="flex gap-3 px-4 py-3">
      <span className="mt-0.5 text-muted">{icon}</span>
      <div>
        <div className="text-[13px] font-medium text-fg">{title}</div>
        <div className="mt-0.5 text-[12px] leading-relaxed text-muted">{children}</div>
      </div>
    </div>
  );
}
