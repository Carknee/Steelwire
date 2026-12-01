import type { KevStatus, NewsSource, OllamaStatus, Settings } from "../types";

/** The real state behind the status strip and Settings: database, feeds, CISA's catalog, Ollama. `null` means "check still running". */
export interface StatusInputs {
  db: { ok: boolean; error?: string } | null;
  feeds: NewsSource[] | null;
  refreshing: { done: number; total: number } | null;
  kev: KevStatus | null;
  ollama: OllamaStatus | null;
  settings: Settings | null;
}

export type NavKey = "ArrowDown" | "ArrowUp" | "Home" | "End";
/** Pure list-navigation helper for menus and search results (wraps around). */
export function moveIndex(current: number, key: NavKey, count: number): number {
  if (count <= 0) return -1;
  if (key === "Home") return 0;
  if (key === "End") return count - 1;
  if (current < 0) return key === "ArrowDown" ? 0 : count - 1;
  return (current + (key === "ArrowDown" ? 1 : -1) + count) % count;
}
