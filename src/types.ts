// Mirrors the serde structs in src-tauri. Field names are snake_case as serialized by Rust.

/** A looked-up CVE (stored by the backend as an "entity"). */
export interface Entity {
  id: number;
  type: "cve";
  value: string;
  /** What was typed, before normalizing (for example lower case). */
  original: string;
  created_at: string;
  observation_count: number;
  /** When you last looked it up. */
  last_investigated_at: string | null;
}

/** One line of lookup history: the CVE, whether it is known-exploited, and its severity. */
export interface HistoryItem {
  id: number;
  value: string;
  last_investigated_at: string;
  exploited: boolean;
  score: number | null;
  severity: string | null;
}

export interface Observation {
  id: number;
  entity_id: number;
  source_key: string;
  source_name: string;
  kind: string;
  summary: string;
  normalized_value: string | null;
  reported_classification: string | null;
  observed_at: string | null;
  imported_at: string;
  source_ref: string | null;
  raw: string | null;
  /** Structured facts from the source (validated and size-capped by the backend). Shape depends on the source; see lib/cve.ts. */
  details?: unknown;
}

export interface LookupRecord {
  id: number;
  source_key: string;
  source_name: string;
  status: "ok" | "empty" | "error";
  message: string;
  created_at: string;
}

export interface LookupOutcome {
  source: string;
  status: "ok" | "empty" | "error";
  message: string;
  observations_added: number;
}

export interface EntityDetail {
  entity: Entity;
  observations: Observation[];
  lookups: LookupRecord[];
  /** The Relevant to Me item the CVE's vendor, product or description names, if any. */
  relevant_to: string | null;
}

export interface SearchResults {
  query: string;
  entities: Entity[];
  articles: {
    article_id: number;
    title: string;
    source_name: string;
    url: string;
    published_at: string | null;
    snippet: string;
  }[];
}

export interface NewsSource {
  id: string;
  name: string;
  feed_url: string;
  site_url: string;
  kind: "publication" | "official" | "research" | "custom";
  official: boolean;
  builtin: boolean;
  enabled: boolean;
  last_attempt_at: string | null;
  last_success_at: string | null;
  last_error: string | null;
  consecutive_failures: number;
  article_count: number;
  unread_count: number;
}

export interface Article {
  id: number;
  source_id: string;
  source_name: string;
  source_official: boolean;
  title: string;
  url: string;
  description: string;
  author: string | null;
  published_at: string | null;
  retrieved_at: string;
  categories: string[];
  feed_tags: string[];
  /** Steelwire keyword flags: "exploitation" means exploitation is mentioned, not confirmed. */
  highlight: "exploitation" | "official" | null;
  cves: string[];
  /** The article's CVEs that are on CISA's known-exploited list (local copy). */
  kev_cves: string[];
  is_read: boolean;
  is_bookmarked: boolean;
  also_reported_by: string[];
  /** The Relevant to Me item this article affects, when it matched one. */
  relevant_to?: string | null;
}

export interface ArticleFilter {
  source_id?: string | null;
  category?: string | null;
  unread_only?: boolean;
  bookmarked_only?: boolean;
  highlighted_only?: boolean;
  relevant_only?: boolean;
  query?: string | null;
  cve?: string | null;
  sort?: string;
  limit?: number;
  offset?: number;
}

export interface ArticlePage {
  articles: Article[];
  total: number;
  unread_total: number;
}

export interface RefreshSummary {
  already_running: boolean;
  attempted: number;
  ok: number;
  unchanged: number;
  failed: number;
  new_articles: number;
  pruned: number;
  errors: { source_id: string; source_name: string; message: string }[];
}

export interface RefreshRecord {
  id: number;
  source_id: string;
  source_name: string;
  started_at: string;
  finished_at: string;
  status: "ok" | "not_modified" | "error";
  new_articles: number;
  message: string | null;
}

export interface CveSuggestion {
  id: string;
  title: string;
  detail: string;
  /** Where it came from ("Known Exploited", "Your Lookups", "In the News"), joined with " · " when several know it. */
  source: string;
}

export interface ArticleText {
  title: string;
  text: string;
  /** True when the feed itself supplied more than the short excerpt. */
  full: boolean;
}

export interface KevStatus {
  entries: number;
  catalog_version: string | null;
  date_released: string | null;
  synced_at: string | null;
  source_url: string;
}

export interface Settings {
  news_auto_refresh: boolean;
  news_refresh_minutes: number;
  /** Days to keep news; 0 keeps everything. Saved articles are never removed. */
  news_retention_days: number;
  ollama_url: string;
  ollama_model: string | null;
  web_enabled: boolean;
  web_port: number;
  web_allowed_hosts: string[];
  /** Make the News briefing in the background when local AI is available. */
  ai_briefing: boolean;
  /** The Relevant to Me list: products, vendors and services. */
  watchlist: string[];
}

export interface WebStatus {
  running: boolean;
  port: number;
  /** Full link including the secret; only ever shown inside the desktop window. */
  url: string | null;
  headless: boolean;
  error: string | null;
  /** Private-network host names the server accepts, and the matching links (only ever shown inside the desktop window). */
  hosts: string[];
  remote_urls: string[];
}

export interface OllamaStatus {
  reachable: boolean;
  url: string;
  models: { name: string; size: number | null; parameter_size: string | null; quantization: string | null }[];
  error: string | null;
}

/** The few shared figures the window shows. */
export interface DashboardStats {
  /** CVEs you have looked up. */
  cves: number;
  /** Unread headlines from feeds that are on (the News tab's badge). */
  unread_articles: number;
  last_news_refresh: string | null;
  db_path: string | null;
}

// ---------- local AI ----------

/** The News briefing: the last day's headlines grouped into the stories that matter, made by local AI. */
export interface Briefing {
  created_at: string;
  model: string;
  article_count: number;
  stories: { headline: string; articles: { id: number; title: string; source_name: string; url: string }[] }[];
}

/** Whether the Relevant to Me check is going through new articles right now. */
export interface RelevanceStatus {
  checking: boolean;
  /** There is a Relevant to Me list to check against. */
  watching: boolean;
}

/** The newest briefing (null until one exists) and what the briefing is doing right now. */
export interface BriefingView {
  briefing: Briefing | null;
  /** A briefing is being made right now. */
  gathering: boolean;
  /** Local AI is available and the briefing is on. */
  active: boolean;
  /** When the last check found nothing new to brief (null once a new briefing is made). */
  nothing_new_at: string | null;
}

