import { createContext, useContext } from "react";
/** The three places in the app. News is where Steelwire opens. */
export type Page = "news" | "cve" | "settings";

export interface Route {
  page: Page;
  /** News: a prefilled search. CVE Lookup: a CVE id to look up straight away. */
  query?: string;
  /** CVE Lookup: show a stored result without running anything. */
  entity?: number;
  /** News view: "all" | "unread" | "saved" | "highlight" | "cat:<category>" */
  kind?: string;
  /** Settings: the section to scroll to. */
  section?: SettingsSection;
  /** Set on every navigation, so arriving twice with the same value still acts. */
  nonce?: number;
}

export type SettingsSection = "appearance" | "news" | "cve" | "ai" | "remote" | "privacy";

/** Everything a navigation can carry besides the page itself. */
export type GoExtra = Omit<Route, "page" | "nonce">;

export interface AppCtx {
  /** The route parameters for the page this provider wraps (pages stay mounted, so each keeps its own). */
  route: Route;
  navigate: (r: Route) => void;
  /** Bumped whenever stored data may have changed so lists can refresh. */
  dataVersion: number;
  bumpData: () => void;
  /** Real progress of a running news refresh, or null when none is running. */
  refreshing: { done: number; total: number } | null;
  /** True while this page is the visible one. */
  active: boolean;
  /** Shared aggregates (also feed the status bar); null until first loaded. */
  stats: import("./types").DashboardStats | null;
  /** Real status inputs (database, feeds, intel catalog, Ollama) shared with the header. */
  status: import("./ui/status").StatusInputs;
}

export const Ctx = createContext<AppCtx | null>(null);

export function useApp(): AppCtx {
  const c = useContext(Ctx);
  if (!c) throw new Error("AppCtx missing");
  return c;
}
