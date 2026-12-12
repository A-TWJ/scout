import type { ProviderConfig } from "../../../lib/types";
import { knownProvider } from "./providerMeta";

export type ModelRole = "triage" | "deep";

export interface CatalogModel {
  id: string;
  label: string;
  /** Short plain-language note shown in the dropdown. */
  hint: string;
  /** The job this model is a good default for. */
  bestFor: ModelRole;
  /** USD per million tokens. */
  priceIn: number;
  priceOut: number;
}

/** Commonly used models per provider, cheapest first. The live list from the provider is shown as well. */
const CATALOG: Partial<Record<ReturnType<typeof knownProvider>, CatalogModel[]>> = {
  anthropic: [
    { id: "claude-haiku-5-5", label: "Claude Haiku 5.5", hint: "fast, cheap", bestFor: "triage", priceIn: 0.1, priceOut: 0.5 },
    { id: "claude-sonnet-5-5", label: "Claude Sonnet 5.5", hint: "balanced", bestFor: "deep", priceIn: 2, priceOut: 10 },
    { id: "claude-opus-5-5", label: "Claude Opus 5.5", hint: "stronger, 2× cost", bestFor: "deep", priceIn: 4, priceOut: 20 },
    { id: "claude-fable-5-2", label: "Claude Fable 5.2", hint: "strongest, 4× cost", bestFor: "deep", priceIn: 8, priceOut: 40 },
  ],
  openai: [
    { id: "gpt-5-nano", label: "GPT-5 nano", hint: "cheapest", bestFor: "triage", priceIn: 0.05, priceOut: 0.4 },
    { id: "gpt-5-mini", label: "GPT-5 mini", hint: "fast, cheap", bestFor: "triage", priceIn: 0.25, priceOut: 2 },
    { id: "gpt-5", label: "GPT-5", hint: "strongest", bestFor: "deep", priceIn: 1.25, priceOut: 10 },
  ],
};

export function catalogFor(p: ProviderConfig): CatalogModel[] {
  return CATALOG[knownProvider(p)] ?? [];
}

/** Model ids that cannot score text (embeddings, speech, images, moderation...). */
const NOT_CHAT = /(embed|tts|whisper|transcri|speech|audio|realtime|dall-e|image|moderation|davinci|babbage|search|sora|rerank)/i;

/** Keeps the models a provider lists that can be used for scoring, sorted and deduplicated. */
export function chatModels(ids: string[]): string[] {
  return [...new Set(ids.filter((id) => id.trim() && !NOT_CHAT.test(id)))].sort((a, b) => a.localeCompare(b));
}
