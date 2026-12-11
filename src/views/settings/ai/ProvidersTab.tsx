import { Check, Plus } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
import { ChoiceCard } from "../../../components/forms/controls";
import { Group, Note, PageHeader } from "../../../components/forms/layout";
import { Badge, Button, Dialog, EmptyState, Spinner, cx } from "../../../components/ui";
import { api, errMsg } from "../../../lib/api";
import { useApp } from "../../../lib/store";
import type { ProviderConfig } from "../../../lib/types";
import { ProviderEditor } from "./ProviderEditor";
import { isUsable, knownProvider, monogram, newProviderId, providerBlurb } from "./providerMeta";

export default function ProvidersTab() {
  const activeId = useApp((s) => s.settings?.activeProvider ?? null);
  const loadSettings = useApp((s) => s.loadSettings);
  const [providers, setProviders] = useState<ProviderConfig[] | null>(null);
  const [editing, setEditing] = useState<{ provider: ProviderConfig; isNew: boolean } | null>(null);
  const [adding, setAdding] = useState(false);

  const reload = useCallback(async () => {
    try {
      setProviders(await api.listProviders());
      await loadSettings();
    } catch (e) {
      toast.error(`Couldn't load providers: ${errMsg(e)}`);
      setProviders((p) => p ?? []);
    }
  }, [loadSettings]);

  useEffect(() => {
    void reload();
  }, [reload]);

  const activate = async (p: ProviderConfig) => {
    try {
      await api.setActiveProvider(p.id);
      await reload();
      toast.success(`${p.name} is now used for all AI work`);
    } catch (e) {
      toast.error(errMsg(e));
    }
  };

  const startFromPreset = (preset: ProviderConfig) => {
    setAdding(false);
    const id = newProviderId(preset.id || preset.name, (providers ?? []).map((p) => p.id));
    setEditing({ provider: { ...preset, id, hasKey: false }, isNew: true });
  };

  return (
    <>
      <PageHeader
        title="AI providers"
        description="Scout uses your own AI account. Keys stay in your OS keychain and requests go straight from this computer to the provider."
        action={
          <Button variant="primary" icon={<Plus size={14} />} onClick={() => setAdding(true)}>
            Add provider
          </Button>
        }
      />

      <TwoPassExplainer />

      <Group title="Your providers" description="The active provider handles all scoring and analysis.">
        {providers === null ? (
          <div className="flex justify-center py-10 text-muted">
            <Spinner />
          </div>
        ) : providers.length === 0 ? (
          <div className="py-10">
            <EmptyState title="No provider yet" action={<Button icon={<Plus size={14} />} onClick={() => setAdding(true)}>Add provider</Button>}>
              Add one to let Scout score and summarize what it finds.
            </EmptyState>
          </div>
        ) : (
          providers.map((p) => (
            <ProviderRow key={p.id} provider={p} active={p.id === activeId} onEdit={() => setEditing({ provider: p, isNew: false })} onActivate={() => activate(p)} />
          ))
        )}
      </Group>

      <AddProviderDialog open={adding} onOpenChange={setAdding} onPick={startFromPreset} />

      {editing && (
        <ProviderEditor
          provider={editing.provider}
          isNew={editing.isNew}
          isActive={editing.provider.id === activeId}
          onClose={() => setEditing(null)}
          onChanged={() => void reload()}
        />
      )}
    </>
  );
}

function TwoPassExplainer() {
  return (
    <Note className="mb-8">
      <div className="grid grid-cols-2 gap-5">
        <div>
          <div className="mb-0.5 font-medium text-fg">1. Triage: cheap and fast</div>
          Every new item is scored for value and risk from its title and abstract with a small model. Costs fractions of a cent.
        </div>
        <div>
          <div className="mb-0.5 font-medium text-fg">2. Deep analysis: only what matters</div>
          Items that pass triage, or that you pick, are read in full by a stronger model for a summary, claims and red flags.
        </div>
      </div>
    </Note>
  );
}

function ProviderRow({ provider: p, active, onEdit, onActivate }: { provider: ProviderConfig; active: boolean; onEdit: () => void; onActivate: () => void }) {
  const usable = isUsable(p);
  return (
    <div className={cx("group flex items-center gap-3 px-4 py-3", active && "bg-subtle/60")}>
      <span
        className={cx(
          "flex h-9 w-9 shrink-0 items-center justify-center rounded-lg text-[12px] font-semibold",
          active ? "bg-accent text-accent-fg" : "border border-border bg-subtle text-fg",
        )}
      >
        {monogram(p.name)}
      </span>
      <button type="button" onClick={onEdit} className="min-w-0 flex-1 text-left">
        <div className="flex items-center gap-2">
          <span className="text-[13px] font-semibold text-fg">{p.name}</span>
          {active && (
            <Badge tone="accent">
              <Check size={10} /> Active
            </Badge>
          )}
          {!usable && <Badge tone="warn">Needs a key</Badge>}
        </div>
        <div className="mt-0.5 truncate font-mono text-[11.5px] text-muted">
          {p.triageModel || "no triage model"} <span className="text-faint">/</span> {p.deepModel || "no deep model"}
        </div>
      </button>
      <div className="flex items-center gap-1.5">
        {!active && (
          <Button size="sm" variant="ghost" onClick={onActivate} disabled={!usable} title={usable ? undefined : "Add an API key first"}>
            Set active
          </Button>
        )}
        <Button size="sm" onClick={onEdit}>
          Edit
        </Button>
      </div>
    </div>
  );
}

function AddProviderDialog({ open, onOpenChange, onPick }: { open: boolean; onOpenChange: (o: boolean) => void; onPick: (p: ProviderConfig) => void }) {
  const [presets, setPresets] = useState<ProviderConfig[] | null>(null);

  useEffect(() => {
    if (!open || presets) return;
    api
      .providerPresets()
      .then(setPresets)
      .catch((e) => {
        toast.error(`Couldn't load presets: ${errMsg(e)}`);
        setPresets([]);
      });
  }, [open, presets]);

  return (
    <Dialog open={open} onOpenChange={onOpenChange} title="Add a provider" description="Pick where your AI runs. You can change models and prices next." width={620}>
      {presets === null ? (
        <div className="flex justify-center py-10 text-muted">
          <Spinner />
        </div>
      ) : (
        <div className="grid grid-cols-2 gap-2">
          {presets.map((p) => (
            <ChoiceCard
              key={p.id}
              title={p.name}
              description={providerBlurb(p)}
              icon={<span className="text-[11.5px] font-semibold">{monogram(p.name)}</span>}
              badge={knownProvider(p) === "anthropic" ? <Badge>Recommended</Badge> : p.keyOptional ? <Badge>Local</Badge> : undefined}
              onClick={() => onPick(p)}
            />
          ))}
        </div>
      )}
    </Dialog>
  );
}
