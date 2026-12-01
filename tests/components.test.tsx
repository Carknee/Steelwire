// Component tests: render real components to HTML with React's own server renderer (no extra test libraries) and
// check what a person would see. Interaction is covered by the pure-logic tests and by manual checks in the app.
import { describe, expect, it } from "vitest";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { ArticleRow } from "../src/pages/News";
import { EvidenceBySource } from "../src/components/evidence";
import { BriefingPanel, WorkingCard } from "../src/components/Briefing";
import { StatusBar } from "../src/ui/StatusBar";
import { ToastProvider } from "../src/ui/toast";
import { Ctx, type AppCtx } from "../src/context";
import type { Article, BriefingView, NewsSource, Observation } from "../src/types";
import type { StatusInputs } from "../src/ui/status";

const noop = () => {};
const ctx: AppCtx = { route: { page: "news" }, navigate: noop, dataVersion: 0, bumpData: noop, refreshing: null, active: true, stats: null, status: { db: { ok: true }, feeds: [], refreshing: null, kev: null, ollama: null, settings: null } };
const html = (node: ReactNode) => renderToStaticMarkup(<ToastProvider><Ctx.Provider value={ctx}>{node}</Ctx.Provider></ToastProvider>);
const count = (s: string, needle: string) => s.split(needle).length - 1;

const article = (over: Partial<Article> = {}): Article => ({
  id: 1, source_id: "cisa", source_name: "CISA Alerts", source_official: true, title: "Critical VPN flaw exploited", url: "https://e.com/a", description: "Patch now.",
  author: null, published_at: new Date(Date.now() - 3_600_000).toISOString(), retrieved_at: new Date().toISOString(), categories: ["Vulnerabilities", "Industry & Advisories"],
  feed_tags: ["Alert"], highlight: "exploitation", cves: ["CVE-2025-1234", "CVE-2021-44228"], kev_cves: ["CVE-2021-44228"], is_read: false, is_bookmarked: false, also_reported_by: [], ...over,
});
const row = (a: Article) => html(<ArticleRow a={a} onOpen={noop} onToggleRead={noop} onToggleSave={noop} onCve={noop} />);

describe("news row", () => {
  it("shows the headline, publisher, main topic and CVEs, and marks only CVEs that CISA lists", () => {
    const h = row(article());
    expect(h).toContain("Critical VPN flaw exploited");
    expect(h).toContain("CISA Alerts");
    expect(h).toContain(">Vulnerabilities<");
    expect(h).not.toContain(">Industry &amp; Advisories<"); // only the main topic is a chip; the rest is in its tooltip
    expect(count(h, "CISA KEV")).toBe(1);
    expect(h).toContain("CVE-2025-1234");
    expect(h).not.toContain(">Alert<"); // publisher tags are not shown on rows
  });
  it("words the exploitation flag as a report, never as confirmation", () => {
    const h = row(article());
    expect(h).toContain("Exploitation Reported");
    expect(h).toContain("not confirmation");
    expect(h).not.toMatch(/actively exploited|confirmed exploitation/i);
    expect(row(article({ highlight: null }))).not.toContain("Exploitation Reported");
  });
  it("shows read and saved state and keeps the main actions reachable", () => {
    expect(row(article())).toContain('class="article unread"');
    expect(row(article({ is_read: true }))).toContain('class="article read"');
    const saved = row(article({ is_bookmarked: true }));
    expect(saved).toContain('aria-label="Remove from saved"');
    expect(saved).toContain('aria-pressed="true"');
    const h = row(article());
    expect(h).toContain("Quick Read");
    expect(h).toContain("More actions for");
  });
});


describe("CVE evidence", () => {
  const obs = (id: number, source: string, cls: string | null): Observation => ({ id, entity_id: 1, source_key: source, source_name: source, kind: "threat_report", summary: `${source} record`, normalized_value: null, reported_classification: cls, observed_at: null, imported_at: new Date().toISOString(), source_ref: null, raw: '{"a":1}' });
  it("groups evidence under the source that reported it, with the raw record available", () => {
    const h = html(<EvidenceBySource observations={[obs(1, "CISA KEV", "known_exploited"), obs(2, "NIST NVD", null), obs(3, "CISA KEV", null)]} />);
    expect(count(h, 'class="evidence-head"')).toBe(2);
    expect(h).toContain("2 records");
    expect(h).toContain("Reported: Known Exploited");
    expect(h).toContain("Show Raw Data");
    expect(h).toContain("not reported by the source"); // no observed time is said plainly, not invented
  });
});

describe("Today's Briefing", () => {
  const ago = (min: number) => new Date(Date.now() - min * 60_000).toISOString();
  const briefing = { created_at: ago(90), model: "m", article_count: 30, stories: [{ headline: "Chrome Fixes An Exploited Zero-Day", articles: [{ id: 1, title: "t", source_name: "CISA Alerts", url: "https://e.com" }] }] };
  const view = (over: Partial<BriefingView> = {}): BriefingView => ({ briefing, gathering: false, active: true, nothing_new_at: null, ...over });
  const card = (v: BriefingView) => html(<BriefingPanel view={v} />);
  it("says it is gathering, with or without an earlier briefing", () => {
    expect(card(view({ gathering: true }))).toContain("Gathering Brief");
    const first = card(view({ briefing: null, gathering: true }));
    expect(first).toContain("Gathering Brief");
    expect(first).not.toContain("<button"); // nothing to open yet
  });
  it("says when the last check found no new stories, and otherwise when it was updated", () => {
    const quiet = card(view({ nothing_new_at: ago(3) }));
    expect(quiet).toContain("No New Stories");
    expect(quiet).toContain("Chrome Fixes An Exploited Zero-Day"); // the last briefing still shows
    expect(card(view({ briefing: null, nothing_new_at: ago(3) }))).toContain("No New Stories");
    const fresh = card(view());
    expect(fresh).toContain("Updated 2h ago");
    expect(fresh).not.toMatch(/No New Stories|Gathering Brief/);
  });
  it("stays out of the way when local AI isn't set up", () => {
    expect(card(view({ briefing: null, active: false }))).toBe(html(null));
    expect(card(view({ briefing: null, active: false, nothing_new_at: ago(3) }))).toBe(html(null));
  });
});

describe("Relevant to Me", () => {
  it("says it is fetching new articles while the check runs, in the briefing's style", () => {
    const h = html(<WorkingCard title="Relevant to Me" state="Fetching New Articles" />);
    expect(h).toContain("Relevant to Me");
    expect(h).toContain("Fetching New Articles");
    expect(h).toContain('role="status"'); // announced to screen readers
    expect(h).toContain("briefing-head");
  });
  it("badges a headline that matched your list, and says which item", () => {
    expect(row(article({ relevant_to: "Fortinet" }))).toContain("Relevant · Fortinet");
    expect(row(article())).not.toContain("Relevant ·");
  });
});

const feed = (over: Partial<NewsSource> = {}): NewsSource => ({ id: "f", name: "Feed", feed_url: "", site_url: "", kind: "publication", official: false, builtin: true, enabled: true, last_attempt_at: null, last_success_at: "x", last_error: null, consecutive_failures: 0, article_count: 1, unread_count: 0, ...over });
const status = (over: Partial<StatusInputs> = {}): StatusInputs => ({ db: { ok: true }, feeds: [feed()], refreshing: null, kev: null, ollama: null, settings: null, ...over });

describe("status bar", () => {
  it("is quiet when all is well", () => {
    const h = html(<StatusBar inputs={status()} lastRefresh={new Date(Date.now() - 120_000).toISOString()} go={noop} />);
    expect(h).toContain("News updated");
    expect(h).not.toMatch(/fail|error/i);
  });
  it("speaks up for a refresh, failing feeds and a database problem, in that order of importance", () => {
    expect(html(<StatusBar inputs={status({ refreshing: { done: 3, total: 19 } })} lastRefresh={null} go={noop} />)).toContain("Refreshing news: 3 of 19 feeds");
    expect(html(<StatusBar inputs={status({ feeds: [feed(), feed({ id: "g", consecutive_failures: 2 })] })} lastRefresh={null} go={noop} />)).toContain("1 of 2 feeds failing");
    expect(html(<StatusBar inputs={status({ feeds: [feed({ consecutive_failures: 1 })] })} lastRefresh={null} go={noop} />)).toContain("No feed could be reached");
    const db = html(<StatusBar inputs={status({ db: { ok: false, error: "locked" }, refreshing: { done: 1, total: 2 } })} lastRefresh={null} go={noop} />);
    expect(db).toContain("could not be opened: locked");
    expect(db).not.toContain("Refreshing");
  });
});
