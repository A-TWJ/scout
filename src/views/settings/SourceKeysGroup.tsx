import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Group, Row } from "../../components/forms/layout";
import { SecretInput } from "../../components/forms/SecretInput";
import { Button } from "../../components/ui";
import { api, errMsg } from "../../lib/api";
import type { SourceInfo } from "../../lib/types";
import { useSourceKinds } from "../topic/sources/useSourceKinds";

/** Optional API keys that raise a source's rate limit. Shared by every topic. */
export function SourceKeysGroup() {
  const kinds = useSourceKinds();
  const [stored, setStored] = useState<string[] | null>(null);

  const reload = async () => {
    try {
      setStored(await api.sourceKeysStored());
    } catch (e) {
      toast.error(`Couldn't load source keys: ${errMsg(e)}`);
    }
  };

  useEffect(() => {
    void reload();
  }, []);

  const withKeys = (kinds ?? []).filter((k) => k.apiKey);
  if (!stored || withKeys.length === 0) return null;

  return (
    <Group title="Source API keys">
      {withKeys.map((info) => (
        <SourceKeyRow key={info.kind} info={info} stored={stored.includes(info.kind)} onSaved={reload} />
      ))}
    </Group>
  );
}

function SourceKeyRow({ info, stored, onSaved }: { info: SourceInfo; stored: boolean; onSaved: () => Promise<void> }) {
  const [value, setValue] = useState<string | undefined>(undefined);
  const [saving, setSaving] = useState(false);
  const removing = stored && value === "";

  const save = async () => {
    setSaving(true);
    try {
      await api.setSourceKey(info.kind, value ?? "");
      await onSaved();
      toast.success(removing ? `${info.name} key removed` : `${info.name} key saved`);
      setValue(undefined);
    } catch (e) {
      toast.error(`Couldn't save the ${info.name} key: ${errMsg(e)}`);
    } finally {
      setSaving(false);
    }
  };

  return (
    <Row stacked label={info.name} help={info.apiKey?.help}>
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <SecretInput stored={stored} value={value} onChange={setValue} placeholder="Paste a key (optional)" />
        </div>
        {value !== undefined && (
          <Button size="md" type="button" variant={removing ? "danger" : "primary"} loading={saving} onClick={() => void save()}>
            {removing ? "Remove" : "Save"}
          </Button>
        )}
        {info.apiKey?.url && (
          <Button size="md" type="button" variant="ghost" icon={<ExternalLink size={13} />} onClick={() => void openUrl(info.apiKey!.url).catch(() => {})}>
            Get a key
          </Button>
        )}
      </div>
    </Row>
  );
}
