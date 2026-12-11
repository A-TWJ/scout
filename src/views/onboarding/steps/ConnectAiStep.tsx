import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, ExternalLink } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import { ChoiceCard, InlineResult } from "../../../components/forms/controls";
import { Label } from "../../../components/forms/layout";
import { Badge, Button, Input, Spinner } from "../../../components/ui";
import { api, errMsg } from "../../../lib/api";
import { useApp } from "../../../lib/store";
import type { ProviderConfig } from "../../../lib/types";
import { isUsable, keyLink, knownProvider, monogram, newProviderId, providerBlurb } from "../../settings/ai/providerMeta";
import { StepHeader, StepNav } from "./StepChrome";

type Choice = "anthropic" | "openai" | "ollama" | "other";

export function ConnectAiStep({ onNext, onBack }: { onNext: () => void; onBack: () => void }) {
  const loadSettings = useApp((s) => s.loadSettings);
  const activeId = useApp((s) => s.settings?.activeProvider ?? null);
  const [presets, setPresets] = useState<ProviderConfig[] | null>(null);
  const [existing, setExisting] = useState<ProviderConfig[]>([]);
  const [choice, setChoice] = useState<Choice>("anthropic");
  const [otherId, setOtherId] = useState<string | null>(null);
  const [key, setKey] = useState("");
  const [baseUrl, setBaseUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null);
  const [connected, setConnected] = useState<ProviderConfig | null>(null);

  useEffect(() => {
    Promise.all([api.providerPresets(), api.listProviders()])
      .then(([p, list]) => {
        setPresets(p);
        setExisting(list);
        const active = list.find((x) => x.id === activeId);
        if (active && isUsable(active)) setConnected(active);
      })
      .catch((e) => {
        toast.error(`Couldn't load providers: ${errMsg(e)}`);
        setPresets([]);
      });
  }, [activeId]);

  const byKind = (k: string) => presets?.find((p) => knownProvider(p) === k);
  const others = useMemo(() => (presets ?? []).filter((p) => !["anthropic", "openai", "ollama"].includes(knownProvider(p))), [presets]);
  const preset = choice === "other" ? others.find((p) => p.id === otherId) ?? others[0] : byKind(choice);

  useEffect(() => {
    setResult(null);
    setKey("");
    setBaseUrl(preset?.baseUrl ?? "");
  }, [preset?.id]);

  const connect = async () => {
    if (!preset) return;
    if (!preset.keyOptional && !key.trim()) {
      toast.error("Paste your API key first.");
      return;
    }
    setBusy(true);
    setResult(null);
    try {
      const id = newProviderId(preset.id || preset.name, existing.map((p) => p.id));
      const saved = await api.saveProvider({ ...preset, id, baseUrl: baseUrl.trim() || preset.baseUrl, hasKey: false }, key.trim() || null);
      setExisting((e) => [...e, saved]);
      try {
        const msg = await api.testProvider(saved.id);
        await api.setActiveProvider(saved.id);
        await loadSettings();
        setResult({ ok: true, text: msg || "Connected." });
        setConnected(saved);
      } catch (e) {
        setResult({ ok: false, text: errMsg(e) });
        // Remove the failed provider so retrying doesn't leave duplicates behind.
        await api.deleteProvider(saved.id).catch(() => undefined);
        setExisting((list) => list.filter((p) => p.id !== saved.id));
      }
    } catch (e) {
      setResult({ ok: false, text: errMsg(e) });
    } finally {
      setBusy(false);
    }
  };

  const link = preset ? keyLink(preset) : undefined;

  return (
    <div>
      <StepHeader title="Connect your AI" subtitle="Scout uses your own AI account to score and summarize. Your key goes into the OS keychain and requests go straight to the provider." />

      {connected ? (
        <div className="flex items-center gap-3 rounded-xl border border-good/30 bg-good/10 px-4 py-3.5">
          <span className="flex h-8 w-8 items-center justify-center rounded-full bg-good text-white">
            <Check size={16} strokeWidth={3} />
          </span>
          <div className="flex-1">
            <div className="text-[13.5px] font-semibold text-fg">{connected.name} is connected</div>
            <div className="text-[12px] text-muted">You can add more providers or change models later in Settings.</div>
          </div>
          <Button size="sm" variant="ghost" onClick={() => setConnected(null)}>
            Use another
          </Button>
        </div>
      ) : presets === null ? (
        <div className="flex justify-center py-12 text-muted">
          <Spinner />
        </div>
      ) : (
        <>
          <div className="grid grid-cols-2 gap-2">
            <ChoiceCard title="Anthropic" badge={<Badge>Recommended</Badge>} description="Claude reads PDFs natively for the best analysis." icon={<span className="text-[11.5px] font-semibold">An</span>} selected={choice === "anthropic"} onClick={() => setChoice("anthropic")} />
            <ChoiceCard title="OpenAI" description="GPT models with an OpenAI API key." icon={<span className="text-[11.5px] font-semibold">Op</span>} selected={choice === "openai"} onClick={() => setChoice("openai")} />
            <ChoiceCard title="Ollama" badge={<Badge>Local</Badge>} description="Free open models on this computer. No key." icon={<span className="text-[11.5px] font-semibold">Ol</span>} selected={choice === "ollama"} onClick={() => setChoice("ollama")} />
            <ChoiceCard title="Other" description="OpenRouter, LM Studio or any OpenAI-compatible API." icon={<span className="text-[11.5px] font-semibold">…</span>} selected={choice === "other"} onClick={() => setChoice("other")} />
          </div>

          {choice === "other" && others.length > 0 && (
            <div className="mt-3 flex flex-wrap gap-1.5 animate-fade-in">
              {others.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => setOtherId(p.id)}
                  className={
                    "inline-flex h-7 items-center gap-1.5 rounded-full border px-3 text-[12.5px] transition-colors " +
                    (preset?.id === p.id ? "border-accent bg-accent text-accent-fg" : "border-border bg-surface text-muted hover:text-fg")
                  }
                >
                  {monogram(p.name)} {p.name}
                </button>
              ))}
            </div>
          )}

          {preset && (
            <div className="mt-5 rounded-xl border border-border bg-surface p-4 shadow-card animate-fade-in">
              <div className="mb-3 text-[12.5px] text-muted">{providerBlurb(preset)}</div>
              {preset.keyOptional ? (
                <div>
                  <Label>Server address</Label>
                  <Input value={baseUrl} onChange={(e) => setBaseUrl(e.target.value)} placeholder="http://localhost:11434/v1" className="font-mono text-[12.5px]" />
                  <div className="mt-1 text-xs text-muted">
                    Make sure the server is running and has a model pulled ({preset.triageModel || "any model"}).
                  </div>
                </div>
              ) : (
                <div>
                  <div className="flex items-end justify-between">
                    <Label required>API key</Label>
                    {link && (
                      <button type="button" onClick={() => openUrl(link).catch(() => undefined)} className="mb-1.5 inline-flex items-center gap-1 text-[12px] text-muted hover:text-fg">
                        Get a key <ExternalLink size={11} />
                      </button>
                    )}
                  </div>
                  <Input
                    autoFocus
                    type="password"
                    autoComplete="off"
                    value={key}
                    onChange={(e) => setKey(e.target.value)}
                    onKeyDown={(e) => e.key === "Enter" && void connect()}
                    placeholder="Paste your API key"
                    className="font-mono"
                  />
                </div>
              )}
              <div className="mt-3 flex items-center justify-between gap-3">
                <span className="font-mono text-[11.5px] text-faint">
                  {preset.triageModel} / {preset.deepModel}
                </span>
                <Button variant="primary" loading={busy} onClick={connect}>
                  Test and connect
                </Button>
              </div>
              <InlineResult result={result} />
            </div>
          )}
        </>
      )}

      <StepNav onBack={onBack} onNext={onNext} nextLabel="Continue" nextDisabled={!connected} skipLabel={connected ? undefined : "Skip for now"} onSkip={onNext} />
    </div>
  );
}
