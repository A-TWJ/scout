import type { Topic } from "../../lib/types";

export const EXAMPLE_TOPICS = [
  "RISC-V CPU microarchitecture",
  "EU AI regulation",
  "Longevity & aging research",
  "Rust ecosystem releases",
  "Solid-state battery breakthroughs",
];

export const TOPIC_EMOJI = [
  "🔭", "🧠", "🧬", "🔬", "🧪", "⚛️", "🛰️", "🚀", "💻", "🖥️",
  "🔌", "🔋", "⚡", "🌱", "🌍", "🌊", "🔥", "❄️", "🧊", "🏛️",
  "⚖️", "📜", "📈", "💰", "🏦", "🏥", "💊", "🩺", "🦀", "🐍",
  "🤖", "🛡️", "🔐", "📡", "🎮", "🎧", "📚", "📰", "🗳️", "🚗",
];

export const TOPIC_COLORS = [
  "#71717a", "#ef4444", "#f97316", "#eab308", "#22c55e",
  "#14b8a6", "#0ea5e9", "#6366f1", "#a855f7", "#ec4899",
];

export const INTERVAL_PRESETS = [
  { value: 60, label: "1h" },
  { value: 180, label: "3h" },
  { value: 360, label: "6h" },
  { value: 720, label: "12h" },
  { value: 1440, label: "24h" },
];

export const SCORING_KINDS = [
  {
    value: "research",
    label: "Research",
    help: "Papers and preprints. Value rewards novelty and rigor. Risk flags weak methods, small samples and claims the data doesn't support.",
  },
  {
    value: "news",
    label: "News",
    help: "Articles, announcements and policy. Value rewards real developments. Risk flags hype, missing sources and press-release spin.",
  },
  {
    value: "general",
    label: "General",
    help: "A mix of posts, releases and discussions. Balanced scoring for usefulness and credibility.",
  },
];

export const WEEKDAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

export const SECTIONS = [
  { id: "basics", label: "Basics" },
  { id: "profile", label: "Your profile" },
  { id: "keywords", label: "Keywords" },
  { id: "sources", label: "Sources" },
  { id: "schedule", label: "Schedule" },
  { id: "scoring", label: "Scoring" },
  { id: "automation", label: "Automation" },
  { id: "notifications", label: "Notifications" },
] as const;

export type TopicPatch = (patch: Partial<Topic>) => void;

export interface SectionProps {
  topic: Topic;
  set: TopicPatch;
}

export function fmtInterval(min: number): string {
  if (min % 1440 === 0) return `${min / 1440} day${min === 1440 ? "" : "s"}`;
  if (min % 60 === 0) return `${min / 60} hour${min === 60 ? "" : "s"}`;
  return `${min} min`;
}
