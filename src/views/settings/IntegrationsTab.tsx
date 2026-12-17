import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { InlineResult } from "../../components/forms/controls";
import { Group, PageHeader, Row } from "../../components/forms/layout";
import { SecretInput } from "../../components/forms/SecretInput";
import { Button, NativeSelect, Switch } from "../../components/ui";
import { api, errMsg } from "../../lib/api";
import { useApp } from "../../lib/store";
import type { Settings, ZoteroCollection } from "../../lib/types";
import { useSettingsPatch } from "./useSettingsPatch";

const NEW_KEY_URL = "https://www.zotero.org/settings/keys/new";
const ROOT = "";

export default function IntegrationsTab() {
  return (
    <>
      <PageHeader title="Integrations" description="Send items from Scout to the tools where you keep your reading." />
      <ZoteroGroup />
    </>
  );
}

function ZoteroGroup() {
  const settings = useApp((s) => s.settings) as Settings;
  const zotero = settings.zotero;
  const ready = zotero.userId > 0;
  const patch = useSettingsPatch();
  const [value, setValue] = useState<string | undefined>(undefined);
  const [saving, setSaving] = useState(false);
  const [checking, setChecking] = useState(false);
  const [check, setCheck] = useState<{ ok: boolean; text: string } | null>(null);
  const removing = ready && value === "";

  const save = async () => {
    setSaving(true);
    setCheck(null);
    try {
      const saved = await api.setZoteroKey(value ?? "");
      useApp.setState({ settings: saved });
      setValue(undefined);
      if (removing) toast.success("Zotero key removed");
      else setCheck({ ok: true, text: `Connected to the Zotero library of ${saved.zotero.username || `user ${saved.zotero.userId}`}.` });
    } catch (e) {
      setCheck({ ok: false, text: errMsg(e) });
    } finally {
      setSaving(false);
    }
  };

  const runCheck = async () => {
    setChecking(true);
    try {
      const account = await api.checkZotero();
      setCheck({ ok: true, text: `The key works. Library of ${account.username || `user ${account.userId}`}, with write access.` });
      await useApp.getState().loadSettings();
    } catch (e) {
      setCheck({ ok: false, text: errMsg(e) });
    } finally {
      setChecking(false);
    }
  };

  return (
    <Group
      title="Zotero"
      description="Send papers and articles to your Zotero library with their authors, abstract, DOI or arXiv id, and Scout's summary."
    >
      <Row
        stacked
        label="API key"
        help={
          <>
            Create a key with <em>Allow library access</em> and <em>Allow write access</em>. It is kept in your system's keychain.
          </>
        }
      >
        <div className="flex items-start gap-2">
          <div className="min-w-0 flex-1">
            <SecretInput stored={ready} value={value} onChange={setValue} placeholder="Paste your Zotero API key" />
          </div>
          {value !== undefined && (
            <Button size="md" type="button" variant={removing ? "danger" : "primary"} loading={saving} onClick={() => void save()}>
              {removing ? "Remove" : "Save"}
            </Button>
          )}
          {ready && value === undefined && (
            <Button size="md" type="button" variant="outline" loading={checking} onClick={() => void runCheck()}>
              Check
            </Button>
          )}
          <Button size="md" type="button" variant="ghost" icon={<ExternalLink size={13} />} onClick={() => void openUrl(NEW_KEY_URL).catch(() => {})}>
            Get a key
          </Button>
        </div>
        <InlineResult result={check} />
        {ready && !check && (
          <div className="mt-2 text-[12px] text-muted">
            Connected to {zotero.username ? <span className="font-medium text-fg">{zotero.username}</span> : `user ${zotero.userId}`}.
          </div>
        )}
      </Row>

      {ready && (
        <>
          <CollectionRow
            value={zotero.collectionKey}
            name={zotero.collectionName}
            onPick={(c) => void patch({ zotero: { ...zotero, collectionKey: c?.key ?? ROOT, collectionName: c?.name ?? "" } })}
          />
          <Row label="Add tags" help="Scout's tags and the Value and Risk scores (for example “Value: 80”) become Zotero tags.">
            <Switch checked={zotero.includeTags} onChange={(v) => void patch({ zotero: { ...zotero, includeTags: v } })} />
          </Row>
          <Row label="Attach the summary as a note" help="The TL;DR from Scout's analysis is added as a child note of the item.">
            <Switch checked={zotero.attachNote} onChange={(v) => void patch({ zotero: { ...zotero, attachNote: v } })} />
          </Row>
        </>
      )}
    </Group>
  );
}

function CollectionRow({ value, name, onPick }: { value: string; name: string; onPick: (c: ZoteroCollection | null) => void }) {
  const [collections, setCollections] = useState<ZoteroCollection[] | null>(null);
  const [loading, setLoading] = useState(false);

  const load = async () => {
    setLoading(true);
    try {
      setCollections(await api.zoteroCollections());
    } catch (e) {
      toast.error(`Couldn't load Zotero collections: ${errMsg(e)}`);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
  }, []);

  const options = [{ value: ROOT, label: "Library root" }];
  for (const c of collections ?? []) options.push({ value: c.key, label: c.name });
  // Keep the saved choice visible while loading or if it is beyond the first 100.
  if (value && !options.some((o) => o.value === value)) options.push({ value, label: name || value });

  return (
    <Row label="Collection" help="Where new items are added. Scout loads up to 100 of your collections.">
      <NativeSelect
        value={value}
        onChange={(key) => onPick(key === ROOT ? null : (collections?.find((c) => c.key === key) ?? { key, name }))}
        options={options}
        className="w-64"
      />
      <Button size="icon" variant="ghost" aria-label="Reload collections" title="Reload collections" loading={loading} icon={<RefreshCw size={14} />} onClick={() => void load()} />
    </Row>
  );
}
