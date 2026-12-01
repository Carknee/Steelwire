import { call as invoke, isWeb, openLink } from "./transport";
import type * as T from "./types";

/** Tauri rejects with the serialized Rust error (a plain string). */
export function errMsg(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Unexpected error";
}

export const api = {
  // CVE lookups
  addCve: (raw: string) => invoke<T.Entity>("add_cve", { raw }),
  lookupCve: (entityId: number) => invoke<T.LookupOutcome[]>("lookup_cve", { entityId }),
  cveHistory: (limit?: number) => invoke<T.HistoryItem[]>("cve_history", { limit: limit ?? 30 }),
  getCve: (id: number) => invoke<T.EntityDetail>("get_cve", { id }),
  deleteCve: (entityId: number) => invoke<void>("delete_cve", { entityId }),
  clearLookupHistory: () => invoke<number>("clear_lookup_history"),

  // search
  search: (query: string) => invoke<T.SearchResults>("search", { query }),

  // news
  newsSources: () => invoke<T.NewsSource[]>("list_news_sources"),
  setNewsSourceEnabled: (id: string, enabled: boolean) => invoke<void>("set_news_source_enabled", { id, enabled }),
  /** Add a source from a link to a site or its feed; the feed and its name are found for you. */
  addNewsSource: (link: string) => invoke<{ id: string; name: string; feed_url: string }>("add_news_source", { link }),
  removeNewsSource: (id: string) => invoke<void>("remove_news_source", { id }),
  newsCategories: () => invoke<string[]>("news_categories"),
  listArticles: (filter: T.ArticleFilter) => invoke<T.ArticlePage>("list_articles", { filter }),
  markArticlesRead: (ids: number[], read: boolean) => invoke<void>("mark_articles_read", { ids, read }),
  markAllRead: (filter: T.ArticleFilter) => invoke<number>("mark_all_read", { filter }),
  setBookmark: (id: number, bookmarked: boolean) => invoke<void>("set_bookmark", { id, bookmarked }),
  newsHistory: (sourceId?: string, limit?: number) => invoke<T.RefreshRecord[]>("news_history", { sourceId: sourceId ?? null, limit: limit ?? 100 }),
  refreshNews: (sourceId?: string) => invoke<T.RefreshSummary>("refresh_news", { sourceId: sourceId ?? null }),
  newsBriefing: () => invoke<T.BriefingView>("news_briefing"),
  relevanceStatus: () => invoke<T.RelevanceStatus>("relevance_status"),

  // CVE sources
  syncKev: () => invoke<number>("sync_kev"),
  kevStatus: () => invoke<T.KevStatus>("kev_status"),
  suggestCves: (query: string, limit?: number) => invoke<T.CveSuggestion[]>("suggest_cves", { query, limit: limit ?? 8 }),

  articleText: (id: number) => invoke<T.ArticleText>("article_text", { id }),

  // API keys (write-only: the UI can never read one back)
  setApiKey: (service: "nvd", key: string) => invoke<void>("set_api_key", { service, key }),
  clearApiKey: (service: "nvd") => invoke<void>("clear_api_key", { service }),
  apiKeyStatus: () => invoke<{ nvd: boolean }>("api_key_status"),

  // settings / AI / app
  getSettings: () => invoke<T.Settings>("get_settings"),
  updateSettings: (changes: Record<string, string>) => invoke<T.Settings>("update_settings", { changes }),
  ollamaStatus: () => invoke<T.OllamaStatus>("ollama_status"),
  /** Download one of the recommended models through the local Ollama; progress arrives as `model-pull` events. */
  ollamaPull: (model: string) => invoke<void>("ollama_pull", { model }),
  // in the browser a link opens in a new tab; in the desktop app the backend opens the system browser
  openExternal: (url: string) => (isWeb() ? Promise.resolve(openLink(url)) : invoke<void>("open_external", { url })),
  dashboardStats: () => invoke<T.DashboardStats>("dashboard_stats"),

  // the local web interface (desktop window only: a browser can never manage the server that serves it)
  webStatus: () => invoke<T.WebStatus>("web_status"),
  webSet: (enabled: boolean, port?: number) => invoke<T.WebStatus>("web_set", { enabled, port: port ?? null }),
  webNewToken: () => invoke<T.WebStatus>("web_new_token"),
  webSetHosts: (hosts: string) => invoke<T.WebStatus>("web_set_hosts", { hosts }),
  /** The QR code for a remote link (desktop window only). */
  webQr: (link: string) => invoke<{ size: number; dark: boolean[] }>("web_qr", { link }),
};
