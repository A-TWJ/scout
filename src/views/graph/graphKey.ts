// Kept apart from GraphView, which loads lazily with React Flow.

import type { PaperRef } from "../../lib/types";

/** A stable key for a seed, so a new seed starts a fresh view. */
export function graphKey(seed: PaperRef): string {
  switch (seed.kind) {
    case "item":
      return `item:${seed.id}`;
    case "ref":
      return `ref:${seed.input}`;
    case "file":
      return `file:${seed.path}`;
    case "paper":
      return `paper:${seed.paper.openalexId ?? seed.paper.local?.fileId ?? seed.paper.externalId}`;
  }
}
