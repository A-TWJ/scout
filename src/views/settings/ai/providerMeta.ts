import type { ProviderConfig } from "../../../lib/types";

type Known = "anthropic" | "openai" | "openrouter" | "ollama" | "lmstudio" | "custom";

/** Best-effort identification of a provider from its id, name or base URL. */
export function knownProvider(p: Pick<ProviderConfig, "id" | "name" | "baseUrl" | "kind">): Known {
  const hay = `${p.id} ${p.name} ${p.baseUrl}`.toLowerCase();
  if (hay.includes("openrouter")) return "openrouter";
  if (hay.includes("ollama") || hay.includes(":11434")) return "ollama";
  if (hay.includes("lm studio") || hay.includes("lmstudio") || hay.includes(":1234")) return "lmstudio";
  if (p.kind === "anthropic" || hay.includes("anthropic")) return "anthropic";
  if (hay.includes("openai")) return "openai";
  return "custom";
}

const KEY_LINKS: Partial<Record<Known, string>> = {
  anthropic: "https://console.anthropic.com/settings/keys",
  openai: "https://platform.openai.com/api-keys",
  openrouter: "https://openrouter.ai/keys",
};

export function keyLink(p: ProviderConfig): string | undefined {
  return KEY_LINKS[knownProvider(p)];
}

const BLURBS: Record<Known, string> = {
  anthropic: "Claude models. Reads PDFs natively, which gives the best deep analysis.",
  openai: "GPT models through the OpenAI API.",
  openrouter: "One key for hundreds of models from many vendors.",
  ollama: "Run open models on this computer. Free and private, no key needed.",
  lmstudio: "Local models served by LM Studio. No key needed.",
  custom: "Any OpenAI-compatible endpoint: Groq, Together, Mistral, vLLM…",
};

export function providerBlurb(p: ProviderConfig): string {
  return BLURBS[knownProvider(p)];
}

/** Two-letter monogram used as a neutral provider icon. */
export function monogram(name: string): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  if (words.length >= 2) return (words[0][0] + words[1][0]).toUpperCase();
  return (name.trim().slice(0, 2) || "AI").replace(/^./, (c) => c.toUpperCase());
}

/** A provider can be used once it has a key, or doesn't need one. */
export function isUsable(p: ProviderConfig): boolean {
  return p.hasKey || p.keyOptional;
}

/** A fresh id for a provider created from a preset, avoiding collisions. */
export function newProviderId(base: string, taken: string[]): string {
  const clean = base.toLowerCase().replace(/[^a-z0-9-]+/g, "-").replace(/^-|-$/g, "") || "provider";
  if (!taken.includes(clean)) return clean;
  let i = 2;
  while (taken.includes(`${clean}-${i}`)) i++;
  return `${clean}-${i}`;
}
