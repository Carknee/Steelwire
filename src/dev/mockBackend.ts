// DEVELOPMENT PREVIEW ONLY. Loaded by main.tsx when running `vite` in a normal browser (no Tauri shell).
// All data below is fabricated sample data for layout checks. It is never bundled into the app
// (dynamic import behind import.meta.env.DEV) and never touches the real database.
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { Article, Entity, NewsSource, Observation } from "../types";

const iso = (minAgo: number) => new Date(Date.now() - minAgo * 60_000).toISOString();

let webOn = false;
let webHosts: string[] = [];
let webTok = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const webStatus = () => ({ running: webOn, port: 47321, url: webOn ? `http://127.0.0.1:47321/?k=${webTok}` : null, headless: false, error: null, hosts: webHosts, remote_urls: webOn ? webHosts.map((h) => `https://${h}/?k=${webTok}`) : [] });

export function installDevMock() {
  mockWindows("main");
  let nextId = 100;
  const entities: Entity[] = [
    { id: 3, type: "cve", value: "CVE-2021-44228", original: "cve-2021-44228", created_at: iso(2000), observation_count: 3, last_investigated_at: iso(35) },
    { id: 5, type: "cve", value: "CVE-2024-3094", original: "CVE-2024-3094", created_at: iso(1500), observation_count: 0, last_investigated_at: iso(20) },
  ];
  // sample records in the shapes the three sources store (see lib/cve.ts)
  const obs = (id: number, entity_id: number, source_key: string, source_name: string, kind: string, details: unknown): Observation => ({ id, entity_id, source_key, source_name, kind, summary: `[SAMPLE] ${source_name} record`, normalized_value: null, reported_classification: source_key === "cisa_kev" ? "known_exploited" : null, observed_at: iso(5000), imported_at: iso(35), source_ref: source_key === "nvd" ? "https://nvd.nist.gov/vuln/detail/CVE-2021-44228" : null, raw: null, details });
  const sampleObservations = (e: Entity): Observation[] => e.value !== "CVE-2021-44228" ? [] : [
    obs(1, e.id, "cisa_kev", "CISA KEV", "threat_report", { cve_id: e.value, vendor: "Apache", product: "Log4j2", name: "[SAMPLE] Apache Log4j2 Remote Code Execution Vulnerability", date_added: "2021-12-10", short_description: "Sample.", required_action: "[SAMPLE] Apply updates per vendor instructions.", due_date: "2021-12-24", ransomware_use: "Known" }),
    obs(2, e.id, "nvd", "NIST NVD", "vulnerability_record", { id: e.value, status: "Analyzed", published: "2021-12-10T10:15:00Z", last_modified: "2025-02-04T00:00:00Z", description: "[SAMPLE] JNDI features used in configuration, log messages, and parameters do not protect against attacker-controlled LDAP endpoints.", metrics: [{ version: "3.1", score: 10, severity: "CRITICAL", vector: "CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:C/C:H/I:H/A:H", kind: "Primary", source: "nvd@nist.gov" }, { version: "2.0", score: 9.3, severity: "HIGH", vector: "AV:N/AC:M/Au:N/C:C/I:C/A:C", kind: "Primary", source: "nvd@nist.gov" }], cwes: ["CWE-917", "CWE-20"], affected: [{ vendor: "apache", product: "log4j", version: null, from_including: "2.0.1", from_excluding: null, to_including: null, to_excluding: "2.3.1" }], affected_total: 1, references: [{ url: "https://logging.apache.org/log4j/2.x/security.html", tags: ["Vendor Advisory"] }], references_total: 1 }),
    obs(3, e.id, "epss", "FIRST EPSS", "exploit_prediction", { cve: e.value, score: 0.944, percentile: 0.9999, date: "2026-11-01" }),
  ];
  const sources: NewsSource[] = [
    { id: "krebs", name: "Krebs on Security", feed_url: "https://krebsonsecurity.com/feed/", site_url: "https://krebsonsecurity.com", kind: "publication", official: false, builtin: true, enabled: true, last_attempt_at: iso(3), last_success_at: iso(3), last_error: null, consecutive_failures: 0, article_count: 10, unread_count: 4 },
    { id: "cisa-alerts", name: "CISA Alerts", feed_url: "https://www.cisa.gov/cybersecurity-advisories/alerts.xml", site_url: "https://www.cisa.gov", kind: "official", official: true, builtin: true, enabled: true, last_attempt_at: iso(3), last_success_at: iso(3), last_error: null, consecutive_failures: 0, article_count: 30, unread_count: 2 },
    { id: "therecord", name: "The Record", feed_url: "https://therecord.media/feed", site_url: "https://therecord.media", kind: "publication", official: false, builtin: true, enabled: true, last_attempt_at: iso(3), last_success_at: iso(900), last_error: "HTTP 503", consecutive_failures: 2, article_count: 5, unread_count: 5 },
  ];
  const art = (id: number, over: Partial<Article>): Article => ({
    id, source_id: "krebs", source_name: "Krebs on Security", source_official: false, title: "", url: "https://example.com/", description: "", author: null,
    published_at: iso(id * 40), retrieved_at: iso(5), categories: [], feed_tags: [], highlight: null, cves: [], kev_cves: [], is_read: false, is_bookmarked: false, also_reported_by: [], ...over,
  });
  const articles: Article[] = [
    art(1, { title: "[SAMPLE] Critical VPN flaw actively exploited in the wild", source_id: "cisa-alerts", source_name: "CISA Alerts", source_official: true, description: "Sample description text. Attackers are chaining CVE-2025-1234 for initial access; patches are available from the vendor.", categories: ["Vulnerabilities", "Industry & Advisories"], highlight: "exploitation", cves: ["CVE-2025-1234", "CVE-2021-44228"], kev_cves: ["CVE-2021-44228"], feed_tags: ["Alert"], also_reported_by: ["Krebs on Security"] }),
    art(2, { title: "[SAMPLE] Ransomware crew leaks data from regional hospital", description: "Sample description. The group claims to have exfiltrated patient records.", categories: ["Malware", "Data Breaches"], author: "Sample Author" }),
    art(3, { title: "[SAMPLE] Technical analysis of a new loader family", description: "Sample research summary with reverse engineering notes.", is_read: true, categories: ["Security Research"], is_bookmarked: true }),
    art(4, { title: "[SAMPLE] Undated item from a feed without publication dates", description: "", published_at: null }),
  ];

  // a sample lookup takes a moment, like the real one, so the scanner can be seen in the preview
  const mockLookup = (entityId: number) => { const e = entities.find((x) => x.id === entityId); const o = (source: string, status: string, message: string) => ({ source, status, message: `[SAMPLE] ${message}`, observations_added: 0 }); if (e) e.last_investigated_at = iso(0); return [o("cisa_kev", e?.value === "CVE-2021-44228" ? "ok" : "empty", e?.value === "CVE-2021-44228" ? "Listed in CISA KEV (catalog 2026.10.23)" : "Not listed in CISA KEV"), o("nvd", e?.value === "CVE-2021-44228" ? "ok" : "error", e?.value === "CVE-2021-44228" ? "NVD record retrieved" : "NVD rate limit reached (HTTP 403)."), o("epss", e?.value === "CVE-2021-44228" ? "ok" : "empty", e?.value === "CVE-2021-44228" ? "EPSS score 94.4%" : "EPSS has no score for this CVE")]; };

  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, any>;
      switch (cmd) {
        case "suggest_cves": { const q = String((args as Record<string, unknown> | undefined)?.query ?? "").toUpperCase(); const all = [{ id: "CVE-2021-44228", title: "Apache Log4j2 Remote Code Execution Vulnerability", detail: "Apache Log4j2 · added to the list 2021-12-10", source: "Known Exploited" }, { id: "CVE-2024-3094", title: "XZ Utils Embedded Malicious Code", detail: "Tukaani XZ Utils · added to the list 2024-04-01", source: "Known exploited · Your lookups" }, { id: "CVE-2024-3400", title: "PAN-OS Command Injection", detail: "Palo Alto PAN-OS · added to the list 2024-04-12", source: "Known Exploited" }]; return all.filter((s) => !q || s.id.includes(q.replace(/^CVE-?/, "CVE-")) || s.title.toUpperCase().includes(q)); }
        case "article_text": return { title: "Sample", text: "Attackers are chaining CVE-2025-1234 for initial access. Patches are available from the vendor. Administrators should apply them before the weekend.", full: false };
        case "web_status": return webStatus();
        case "web_set": webOn = Boolean((args as Record<string, unknown> | undefined)?.enabled); return webStatus();
        case "web_new_token": webTok = webTok === "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef" ? "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210" : "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"; return webStatus();
        case "web_set_hosts": webHosts = String((args as Record<string, unknown> | undefined)?.hosts ?? "").split(/[\s,]+/).filter(Boolean).map((h) => h.toLowerCase()); if (webHosts.some((h) => !/^[a-z0-9-]+(\.[a-z0-9-]+)+$/.test(h) || /^[0-9.]+$/.test(h))) { webHosts = []; throw "“" + String((args as Record<string, unknown> | undefined)?.hosts) + "” is not a valid host name. Use a name such as my-pc.tailnet-name.ts.net (no http://, no port, no wildcards, no IP addresses)."; } return webStatus();
        case "lookup_cve": return new Promise((res) => setTimeout(() => res(mockLookup(a.entityId)), 2600));
        case "add_cve": {
          const raw = String(a.raw).trim();
          const value = raw.toUpperCase();
          if (!/^CVE-\d{4}-\d{4,}$/.test(value)) throw "Not a CVE id. A CVE id looks like CVE-2024-3094.";
          const found = entities.find((x) => x.value === value);
          if (found) { found.last_investigated_at = iso(0); return found; }
          const e: Entity = { id: nextId++, type: "cve", value, original: raw, created_at: iso(0), observation_count: 0, last_investigated_at: iso(0) };
          entities.unshift(e);
          return e;
        }
        case "get_cve": {
          const e = entities.find((x) => x.id === a.id)!;
          return { entity: e, observations: sampleObservations(e), lookups: [], relevant_to: e.value === "CVE-2021-44228" ? "Log4j" : null };
        }
        case "delete_cve": { const k = entities.findIndex((x) => x.id === a.entityId); if (k >= 0) entities.splice(k, 1); return null; }
        case "news_briefing": return { gathering: false, active: true, nothing_new_at: iso(1), briefing: { created_at: iso(30), model: "dev-sample", article_count: articles.length, stories: [{ headline: "[SAMPLE] VPN Flaw Exploited For Initial Access", articles: articles.slice(0, 2).map((x) => ({ id: x.id, title: x.title, source_name: x.source_name, url: x.url })) }] } };
        case "list_articles": {
          const f = a.filter ?? {};
          let list = articles.filter((x) => (!f.unread_only || !x.is_read) && (!f.bookmarked_only || x.is_bookmarked) && (!f.highlighted_only || x.highlight) && (!f.relevant_only || x.relevant_to) && (!f.source_id || x.source_id === f.source_id) && (!f.category || x.categories.includes(f.category)) && (!f.query || (x.title + x.description).toLowerCase().includes(String(f.query).toLowerCase())));
          if (f.cve) list = list.filter((x) => x.cves.includes(f.cve));
          return { articles: list.slice(0, f.limit ?? 50), total: list.length, unread_total: articles.filter((x) => !x.is_read).length };
        }
        case "mark_articles_read": for (const x of articles) if (a.ids.includes(x.id)) x.is_read = a.read; return null;
        case "set_bookmark": for (const x of articles) if (x.id === a.id) x.is_bookmarked = a.bookmarked; return null;
        case "news_categories": return ["Vulnerabilities", "Threat Intelligence", "Malware", "Data Breaches", "Security Research", "Industry & Advisories"];
        case "list_news_sources": return sources;
        case "add_news_source": return { id: "custom-sample", name: "[SAMPLE] Example Feed", feed_url: "https://example.com/feed" };
        case "relevance_status": return { checking: false, watching: true };
        case "news_history": return [{ id: 1, source_id: "therecord", source_name: "The Record", started_at: iso(3), finished_at: iso(3), status: "error", new_articles: 0, message: "HTTP 503" }, { id: 2, source_id: "krebs", source_name: "Krebs on Security", started_at: iso(3), finished_at: iso(3), status: "ok", new_articles: 2, message: null }];
        case "refresh_news": return { already_running: false, attempted: 3, ok: 2, unchanged: 0, failed: 1, new_articles: 2, pruned: 0, errors: [{ source_id: "therecord", source_name: "The Record", message: "HTTP 503" }] };
        case "kev_status": return { entries: 1756, catalog_version: "2026.10.23", date_released: iso(100), synced_at: iso(90), source_url: "https://www.cisa.gov" };
        case "get_settings": return { news_auto_refresh: true, news_refresh_minutes: 15, news_retention_days: 90, ollama_url: "http://localhost:11434", ollama_model: null, web_enabled: false, web_port: 47321, web_allowed_hosts: [], ai_briefing: true, watchlist: ["Fortinet", "Chrome"] };
        case "ollama_status": return { reachable: true, url: "http://localhost:11434", models: [{ name: "qwen3:30b", size: 1, parameter_size: "30.5B", quantization: "Q4_K_M" }], error: null };
        case "cve_history": return entities.map((e) => ({ id: e.id, value: e.value, last_investigated_at: e.last_investigated_at ?? iso(1), exploited: e.value === "CVE-2021-44228", score: e.value === "CVE-2021-44228" ? 10 : null, severity: e.value === "CVE-2021-44228" ? "CRITICAL" : null }));
        case "clear_lookup_history": { const n = entities.length; entities.length = 0; return n; }
        case "dashboard_stats": return { cves: entities.length, unread_articles: articles.filter((x) => !x.is_read).length, last_news_refresh: iso(3), db_path: "C:/Users/you/AppData/Roaming/io.github.carknee.steelwire/steelwire.db (sample)" };
        case "search": return { query: a.query, entities: entities.filter((e) => e.value.includes(String(a.query).toUpperCase())), articles: [] };
        case "api_key_status": return { nvd: true };
        case "set_api_key": case "clear_api_key": return null;
        case "update_settings": return null;
        case "open_external": console.info("[dev preview] would open", a.url); return null;
        default:
          if (cmd.startsWith("plugin:event")) return 0;
          if (cmd.startsWith("plugin:window")) return cmd.endsWith("is_maximized") ? false : null;
          throw `Not available in the dev preview: ${cmd}`;
      }
    },
    { shouldMockEvents: true },
  );
}
