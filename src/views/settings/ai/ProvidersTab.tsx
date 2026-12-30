import { Check, Plus } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
import { ChoiceCard } from "../../../components/forms/controls";
import { Group, Note, PageHeader, Row } from "../../../components/forms/layout";
import { Badge, Button, Dialog, EmptyState, NativeSelect, Spinner, Switch, cx } from "../../../components/ui";
import { api, errMsg } from "../../../lib/api";
import { useApp } from "../../../lib/store";
import type { ProviderConfig } from "../../../lib/types";
import { ProviderEditor } from "./ProviderEditor";
import { isUsable, knownProvider, monogram, newProviderId, providerBlurb } from "./providerMeta";

export default function ProvidersTab() {
  const activeId = useApp((s) => s.settings?.activeProvider ?? null);
  const triageId = useApp((s) => s.settings?.triageProvider ?? null);
  const scholarLookup = useApp((s) => !!s.settings?.assistantScholarLookup);
  const webSearch = useApp((s) => !!s.settings?.assistantWebSearch);
  const diagramLook = useApp((s) => s.settings?.assistantDiagramLook ?? true);
  const updateSettings = useApp((s) => s.updateSettings);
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
      toast.success(triageId && triageId !== p.id ? `${p.name} is now used for deep analysis and questions` : `${p.name} is now used for all AI work`);
    } catch (e) {
      toast.error(errMsg(e));
    }
  };

  const setTriage = async (id: string) => {
    try {
      await updateSettings({ triageProvider: id || null });
      const p = providers?.find((x) => x.id === id);
      toast.success(p ? `Quick triage now runs on ${p.name}` : "Quick triage runs on the active provider again");
    } catch (e) {
      toast.error(errMsg(e));
    }
  };
  const active = providers?.find((p) => p.id === activeId);
  // Another provider for triage is worth offering once there is more than one, and stays
  // shown while one is chosen so it can be undone.
  const others = (providers ?? []).filter((p) => p.id !== activeId);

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

      <Group title="Your providers" description="The active provider handles deep analysis, questions and, unless you choose another below, the quick triage.">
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
            <ProviderRow
              key={p.id}
              provider={p}
              active={p.id === activeId}
              triage={p.id === triageId}
              onEdit={() => setEditing({ provider: p, isNew: false })}
              onActivate={() => activate(p)}
            />
          ))
        )}
      </Group>

      {(others.length > 0 || triageId) && (
        <Group title="Quick triage">
          <Row
            label="Run the quick triage on"
            help="Triage is many small calls: one per new item, and per paper of a citation graph. A local or cheaper provider can do it while the active one keeps the deep analysis and your questions. It uses that provider's triage model."
          >
            <NativeSelect
              value={triageId ?? ""}
              onChange={(id) => void setTriage(id)}
              className="w-64"
              options={[
                { value: "", label: active ? `The active provider (${active.name})` : "The active provider" },
                ...others.map((p) => ({ value: p.id, label: isUsable(p) ? p.name : `${p.name} (needs a key)`, disabled: !isUsable(p) && p.id !== triageId })),
              ]}
            />
          </Row>
        </Group>
      )}

      <Group
        title="Looking things up online"
        description="When you ask about an item, the answer comes from the item alone. These two switches let you allow more, one question at a time. Both are off unless you turn them on here, and each then adds a switch to Ask that starts off for every item."
      >
        <Row
          label="Related papers from OpenAlex"
          help="With its switch on in Ask, Scout proposes search terms for your question, shows them to you, and sends the ones you approve to openalex.org. The titles and abstracts it finds go to your AI provider with the question. Works with every provider, local ones included."
        >
          <Switch checked={scholarLookup} onChange={(v) => void updateSettings({ assistantScholarLookup: v }).catch((e) => toast.error(errMsg(e)))} />
        </Row>
        <Row
          label="Web search by your AI provider"
          help="With its switch on in Ask, your AI provider may run up to 3 web searches for an answer. It writes the search terms itself, and they can contain words from the document you are reading. About $0.01 a search on top of the tokens. Only Anthropic's own API can do this from Scout."
        >
          <Switch checked={webSearch} onChange={(v) => void updateSettings({ assistantWebSearch: v }).catch((e) => toast.error(errMsg(e)))} />
        </Row>
        <Row
          label="Let the model look at diagrams it draws"
          help="When you ask the assistant to draw a diagram on a page, Scout draws it from the model's description and checks it. With this on, the model is then sent a picture of the result where it lies on the page, once, to confirm it or describe it again. One more request for each diagram; a model that takes no pictures is not asked."
        >
          <Switch checked={diagramLook} onChange={(v) => void updateSettings({ assistantDiagramLook: v }).catch((e) => toast.error(errMsg(e)))} />
        </Row>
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

function ProviderRow({
  provider: p,
  active,
  triage,
  onEdit,
  onActivate,
}: {
  provider: ProviderConfig;
  active: boolean;
  /** Chosen for the quick triage instead of the active provider. */
  triage: boolean;
  onEdit: () => void;
  onActivate: () => void;
}) {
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
          {triage && !active && <Badge>Triage</Badge>}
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
