import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink, RefreshCw, Trash2, Zap } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Combobox } from "../../../components/forms/Combobox";
import { confirmDestructive } from "../../../components/forms/confirm";
import { InlineResult, NumberInput, Segmented } from "../../../components/forms/controls";
import { Label } from "../../../components/forms/layout";
import { SecretInput } from "../../../components/forms/SecretInput";
import { Button, Dialog, Input, NativeSelect, Switch } from "../../../components/ui";
import { api, errMsg } from "../../../lib/api";
import type { ProviderConfig } from "../../../lib/types";
import { catalogFor, chatModels, type CatalogModel, type ModelRole } from "./modelCatalog";
import { keyLink } from "./providerMeta";

export interface ProviderEditorProps {
  provider: ProviderConfig | null;
  isNew: boolean;
  isActive: boolean;
  onClose: () => void;
  /** Called after any successful save, test-save, delete or activation so the list can reload. */
  onChanged: () => void;
}

export function ProviderEditor({ provider, isNew, isActive, onClose, onChanged }: ProviderEditorProps) {
  const [draft, setDraft] = useState<ProviderConfig | null>(provider);
  const [apiKey, setApiKey] = useState<string | undefined>(undefined);
  const [persisted, setPersisted] = useState(!isNew);
  const [models, setModels] = useState<string[]>([]);
  const [busy, setBusy] = useState<"save" | "test" | "models" | "active" | "delete" | null>(null);
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null);

  useEffect(() => {
    setDraft(provider);
    setApiKey(undefined);
    setPersisted(!isNew);
    setModels([]);
    setResult(null);
    // Fill the model list quietly when the provider can already be asked for it.
    if (provider && !isNew && (provider.hasKey || provider.keyOptional)) {
      let live = true;
      api
        .listModels(provider.id)
        .then((list) => live && setModels(chatModels(list)))
        .catch(() => {});
      return () => {
        live = false;
      };
    }
  }, [provider, isNew]);

  if (!draft) return null;
  const set = (patch: Partial<ProviderConfig>) => setDraft({ ...draft, ...patch });
  const link = keyLink(draft);

  /** Persist the draft (and pending key) so backend commands that take an id can run. */
  const persist = async (): Promise<ProviderConfig | null> => {
    if (!draft.name.trim()) {
      toast.error("Give the provider a name.");
      return null;
    }
    try {
      const saved = await api.saveProvider({ ...draft, name: draft.name.trim(), baseUrl: draft.baseUrl.trim() }, apiKey);
      setDraft(saved);
      setApiKey(undefined);
      setPersisted(true);
      onChanged();
      return saved;
    } catch (e) {
      toast.error(`Couldn't save provider: ${errMsg(e)}`);
      return null;
    }
  };

  const run = async (kind: NonNullable<typeof busy>, fn: () => Promise<void>) => {
    setBusy(kind);
    try {
      await fn();
    } finally {
      setBusy(null);
    }
  };

  const save = () =>
    run("save", async () => {
      const saved = await persist();
      if (!saved) return;
      toast.success(`${saved.name} saved`);
      onClose();
    });

  const test = () =>
    run("test", async () => {
      setResult(null);
      const saved = await persist();
      if (!saved) return;
      try {
        setResult({ ok: true, text: await api.testProvider(saved.id) });
      } catch (e) {
        setResult({ ok: false, text: errMsg(e) });
      }
    });

  const loadModels = () =>
    run("models", async () => {
      const saved = await persist();
      if (!saved) return;
      try {
        const list = chatModels(await api.listModels(saved.id));
        setModels(list);
        toast.success(list.length ? `${list.length} models available` : "The provider returned no models");
      } catch (e) {
        toast.error(`Couldn't load models: ${errMsg(e)}`);
      }
    });

  const activate = () =>
    run("active", async () => {
      const saved = await persist();
      if (!saved) return;
      try {
        await api.setActiveProvider(saved.id);
        onChanged();
        toast.success(`${saved.name} is now used for all AI work`);
      } catch (e) {
        toast.error(errMsg(e));
      }
    });

  const remove = () =>
    run("delete", async () => {
      if (!(await confirmDestructive(`Delete ${draft.name}? Its stored API key is removed too.`, "Delete provider"))) return;
      try {
        await api.deleteProvider(draft.id);
        onChanged();
        toast.success(`${draft.name} deleted`);
        onClose();
      } catch (e) {
        toast.error(errMsg(e));
      }
    });

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      width={640}
      title={isNew && !persisted ? `Add ${draft.name || "provider"}` : draft.name || "Provider"}
      description="Scout talks to this provider directly with your key."
      footer={
        <div className="flex w-full items-center gap-2">
          {persisted && (
            <Button variant="ghost" className="hover:text-bad" icon={<Trash2 size={14} />} loading={busy === "delete"} onClick={remove}>
              Delete
            </Button>
          )}
          <div className="flex-1" />
          <Button icon={<Zap size={14} />} loading={busy === "test"} onClick={test}>
            Test
          </Button>
          {!isActive && (
            <Button loading={busy === "active"} onClick={activate}>
              Set active
            </Button>
          )}
          <Button variant="primary" loading={busy === "save"} onClick={save}>
            Save
          </Button>
        </div>
      }
    >
      <div className="space-y-4">
        <div className="grid grid-cols-[1fr_auto] gap-3">
          <div>
            <Label required>Name</Label>
            <Input value={draft.name} onChange={(e) => set({ name: e.target.value })} />
          </div>
          <div>
            <Label>API format</Label>
            <Segmented
              value={draft.kind}
              onChange={(kind) => set({ kind })}
              options={[
                { value: "anthropic", label: "Anthropic" },
                { value: "openai-compatible", label: "OpenAI-compatible" },
              ]}
            />
          </div>
        </div>

        <div>
          <Label>Base URL</Label>
          <Input
            value={draft.baseUrl}
            spellCheck={false}
            placeholder="Leave empty for the provider's default"
            onChange={(e) => set({ baseUrl: e.target.value })}
            className="font-mono text-[12.5px]"
          />
        </div>

        <div>
          <div className="flex items-end justify-between">
            <Label>{draft.keyOptional ? "API key (optional)" : "API key"}</Label>
            {link && (
              <button type="button" onClick={() => openUrl(link).catch(() => undefined)} className="mb-1.5 inline-flex items-center gap-1 text-[12px] text-muted hover:text-fg">
                Get a key <ExternalLink size={11} />
              </button>
            )}
          </div>
          <SecretInput stored={draft.hasKey} value={apiKey} onChange={setApiKey} placeholder={draft.keyOptional ? "Not needed for local servers" : "Paste your API key"} />
          <div className="mt-1 text-xs text-muted">Stored in your operating system's keychain, never in Scout's database or exports.</div>
        </div>

        <div className="rounded-lg border border-border bg-subtle/50 p-3.5">
          <div className="mb-3 flex items-center justify-between">
            <div className="text-[12.5px] font-medium text-fg">Models</div>
            <Button size="sm" variant="ghost" icon={<RefreshCw size={12} />} loading={busy === "models"} onClick={loadModels}>
              {models.length ? "Refresh list" : "Load models from provider"}
            </Button>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <ModelField
              label="Triage model"
              help="Scores every new item from its abstract. Pick a fast, cheap model."
              value={draft.triageModel}
              onChange={(triageModel) => set({ triageModel })}
              role="triage"
              catalog={catalogFor(draft)}
              models={models}
              priceIn={draft.triagePriceIn}
              priceOut={draft.triagePriceOut}
              onPrice={(triagePriceIn, triagePriceOut) => set({ triagePriceIn, triagePriceOut })}
            />
            <ModelField
              label="Deep model"
              help="Reads the full document for items worth it. Pick your strongest model."
              value={draft.deepModel}
              onChange={(deepModel) => set({ deepModel })}
              role="deep"
              catalog={catalogFor(draft)}
              models={models}
              priceIn={draft.deepPriceIn}
              priceOut={draft.deepPriceOut}
              onPrice={(deepPriceIn, deepPriceOut) => set({ deepPriceIn, deepPriceOut })}
            />
          </div>
          <div className="mt-2 text-xs text-muted">Prices are in USD per million tokens and only feed the usage meter. Use 0 for free or local models.</div>
        </div>

        <div className="flex items-start justify-between gap-6">
          <div>
            <div className="text-[12.5px] font-medium text-fg">Send PDFs natively</div>
            <div className="mt-0.5 text-xs text-muted">The model reads the original PDF, figures and tables included. Otherwise Scout sends extracted text. Supported by Anthropic.</div>
          </div>
          <Switch checked={draft.nativePdf} onChange={(nativePdf) => set({ nativePdf })} />
        </div>

        <InlineResult result={result} />
      </div>
    </Dialog>
  );
}

const CUSTOM = "__custom__";

function ModelField({
  label,
  help,
  value,
  onChange,
  role,
  catalog,
  models,
  priceIn,
  priceOut,
  onPrice,
}: {
  label: string;
  help: string;
  value: string;
  onChange: (v: string) => void;
  role: ModelRole;
  catalog: CatalogModel[];
  models: string[];
  priceIn: number;
  priceOut: number;
  onPrice: (inPrice: number, outPrice: number) => void;
}) {
  const known = catalog.some((m) => m.id === value) || models.includes(value);
  const [custom, setCustom] = useState(value !== "" && !known);
  useEffect(() => {
    if (value !== "" && !known) setCustom(true);
  }, [value, known]);
  // A saved model that shows up once the provider's list loads goes back to the dropdown.
  useEffect(() => {
    if (models.includes(value)) setCustom(false);
  }, [models]);

  // Recommended models for this job first, then the rest of the curated list, then what the provider offers.
  const ordered = [...catalog.filter((m) => m.bestFor === role), ...catalog.filter((m) => m.bestFor !== role)];
  const recommended = ordered[0]?.bestFor === role ? ordered[0].id : undefined;
  const options = [
    ...(value === "" && !custom ? [{ value: "", label: "Choose a model…", disabled: true }] : []),
    ...ordered.map((m) => ({
      value: m.id,
      label: `${m.label} · ${m.hint}${m.id === recommended ? " ★" : ""}`,
      group: catalog.length ? "Common models" : undefined,
    })),
    ...models.filter((id) => !catalog.some((m) => m.id === id)).map((id) => ({ value: id, label: id, group: "Available from this provider" })),
    { value: CUSTOM, label: "Custom model name…" },
  ];

  const pick = (v: string) => {
    if (v === CUSTOM) {
      setCustom(true);
      return;
    }
    setCustom(false);
    onChange(v);
    const m = catalog.find((c) => c.id === v);
    if (m) onPrice(m.priceIn, m.priceOut);
  };

  return (
    <div>
      <Label required>{label}</Label>
      <NativeSelect value={custom ? CUSTOM : value} onChange={pick} options={options} className="w-full" />
      {!custom && value !== "" && value === recommended && <div className="mt-1 text-[11.5px] text-faint">★ Recommended for this job</div>}
      {custom && (
        <Combobox value={value} onChange={onChange} options={models} placeholder="exact model id, e.g. llama3.1:8b" className="mt-1.5" />
      )}
      <div className="mt-1 min-h-8 text-xs leading-snug text-muted">{help}</div>
      <div className="mt-1 grid grid-cols-2 gap-2">
        <div>
          <div className="mb-1 text-[11.5px] text-faint">Input $/MTok</div>
          <NumberInput value={priceIn} min={0} step={0.01} onChange={(v) => onPrice(v, priceOut)} className="w-full" />
        </div>
        <div>
          <div className="mb-1 text-[11.5px] text-faint">Output $/MTok</div>
          <NumberInput value={priceOut} min={0} step={0.01} onChange={(v) => onPrice(priceIn, v)} className="w-full" />
        </div>
      </div>
    </div>
  );
}
