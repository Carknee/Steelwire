import { useEffect, useMemo, useState } from "react";
import { api, errMsg } from "../api";
import { useApp } from "../context";
import { useDebounced, useLoad, useReadOnly } from "../lib/hooks";
import { fullDate, timeAgo } from "../lib/format";
import { CATEGORY_PREFIX, NEWS_VIEWS } from "../lib/news";
import type { Article, ArticleFilter, RefreshSummary } from "../types";
import { ConfirmButton, Empty, Notice } from "../components/common";
import { QuickRead } from "../components/QuickRead";
import { TopicGlyph } from "../components/art";
import { BriefingCard, WorkingCard } from "../components/Briefing";
import { listen } from "../transport";
import { Expand, Progress, SkeletonRows } from "../ui/controls";
import { MoreMenu } from "../ui/menu";
import { Icon } from "../ui/icons";
import { useToast } from "../ui/toast";

const PAGE = 50;

/**
 * One headline. What matters is always visible: the headline, publisher, time, a short description, its main topic, the
 * CVEs it names (with the ones CISA lists as known-exploited marked), and whether it is saved or read. Everything else
 * is one click away: the quick read below the row, and mark read / copy link in the "more" menu.
 */
export function ArticleRow({ a, onOpen, onToggleRead, onToggleSave, onCve }: { a: Article; onOpen: () => void; onToggleRead: () => void; onToggleSave?: () => void; onCve: (c: string) => void }) {
  const toast = useToast();
  const [quick, setQuick] = useState(false);
  const when = a.published_at ? timeAgo(a.published_at) : `retrieved ${timeAgo(a.retrieved_at)}`;
  const topic = a.categories[0];
  const copyLink = () => void navigator.clipboard.writeText(a.url).then(() => toast.ok("Link copied"), () => toast.warn("Could not copy", "Open the article and copy the address there."));
  return (
    <article className={`article ${a.is_read ? "read" : "unread"}`} aria-label={a.title}>
      <span className="article-dot" aria-hidden="true" />
      <div className="article-body">
        <button className="article-title" onClick={onOpen}>
          {a.title}
          <span className="sr-only"> (opens the publisher's page in your browser{a.is_read ? "" : "; unread"})</span>
        </button>
        <div className="article-meta">
          <b>{a.source_name}</b>
          {a.source_official && <span className="chip info sm">Official</span>}
          <span title={a.published_at ? `Published ${fullDate(a.published_at)}` : `The feed gave no publication date; first retrieved ${fullDate(a.retrieved_at)}`}>{when}</span>
          {a.also_reported_by.length > 0 && <span title={`Also reported by ${a.also_reported_by.join(", ")}`}>· also in {a.also_reported_by.length} other feed{a.also_reported_by.length > 1 ? "s" : ""}</span>}
        </div>
        {!quick && a.description && <p className="article-desc">{a.description}</p>}
        {(topic || a.cves.length > 0 || a.highlight === "exploitation" || a.relevant_to) && (
          <div className="article-chips">
            {a.relevant_to && (
              <span className="chip relevant" title={`Affects ${a.relevant_to}, from your Relevant to Me list (Settings › Local AI)`}>
                <Icon name="check" />Relevant · {a.relevant_to}
              </span>
            )}
            {topic && <span className="chip topic" title={`Steelwire's keyword topic${a.categories.length > 1 ? `; also: ${a.categories.slice(1).join(", ")}` : ""}`}><TopicGlyph topic={topic} />{topic}</span>}
            {a.highlight === "exploitation" && (
              <span className="chip warn" title="The headline or summary mentions exploitation. This is a keyword match by Steelwire, not confirmation that it is being exploited.">
                <Icon name="bolt" />Exploitation Reported
              </span>
            )}
            {a.cves.slice(0, 4).map((c) => {
              const kev = a.kev_cves.includes(c);
              return (
                <button key={c} className={`chip btnlike ${kev ? "danger" : ""}`} onClick={() => onCve(c)} title={kev ? "Listed in CISA's known-exploited vulnerabilities catalog (local copy). Click to look it up." : "Click to look up this CVE"}>
                  {kev && <Icon name="alert" />}{c}{kev && <span className="chip-note">CISA KEV</span>}
                </button>
              );
            })}
            {a.cves.length > 4 && <span className="faint small">+{a.cves.length - 4} more</span>}
          </div>
        )}
        <Expand open={quick}>{quick && <QuickRead a={a} />}</Expand>
      </div>
      <div className="article-actions">
        <button className={`btn ghost sm qr-toggle ${quick ? "on" : ""}`} onClick={() => setQuick((q) => !q)} aria-expanded={quick}>
          <Icon name="chevron" className="caret" /> {quick ? "Close" : "Quick Read"}
        </button>
        {onToggleSave && (
            <button className={`icon-btn ${a.is_bookmarked ? "on" : ""}`} onClick={onToggleSave} aria-label={a.is_bookmarked ? "Remove from saved" : "Save article"} aria-pressed={a.is_bookmarked} title={a.is_bookmarked ? "Saved" : "Save"}>
            <Icon name="bookmark" filled={a.is_bookmarked} />
          </button>
        )}
        <MoreMenu
          label={`More actions for “${a.title}”`}
          items={[
            { label: a.is_read ? "Mark as Unread" : "Mark as Read", icon: a.is_read ? "unread" : "read", onSelect: onToggleRead },
            { label: "Open in Browser", icon: "external", onSelect: onOpen },
            { label: "Copy Link", icon: "copy", onSelect: copyLink },
          ]}
        />
      </div>
    </article>
  );
}


export default function News() {
  const app = useApp();
  const toast = useToast();
  const readOnly = useReadOnly();
  const [q, setQ] = useState(app.route.query ?? "");
  // phone only: the feed, order and Mark All Read fold behind one Filters button (the desktop toolbar is always shown)
  const [filtersOpen, setFiltersOpen] = useState(false);
  const query = useDebounced(q, 300);
  const [source, setSource] = useState("");
  const [category, setCategory] = useState("");
  const [sort, setSort] = useState("newest");
  const [view, setView] = useState("all");
  const [limit, setLimit] = useState(PAGE);
  const [localRefresh, setLocalRefresh] = useState(false);
  const [summary, setSummary] = useState<RefreshSummary | null>(null);
  const [err, setErr] = useState<string | null>(null);

  // a route-provided query (for example from the header search) pre-fills the filter
  useEffect(() => {
    if (app.route.query !== undefined) {
      setQ(app.route.query);
      setLimit(PAGE);
    }
  }, [app.route.query, app.route.nonce]);

  // the menu's News entries pick a view; topics set the topic filter
  useEffect(() => {
    const k = app.route.kind;
    if (!k) return;
    if (k.startsWith(CATEGORY_PREFIX)) {
      setView("all");
      setCategory(k.slice(CATEGORY_PREFIX.length));
    } else {
      setView(k);
      setCategory("");
    }
    setLimit(PAGE);
  }, [app.route.kind, app.route.nonce]);

  const filter: ArticleFilter = useMemo(
    () => ({ source_id: source || null, category: category || null, unread_only: view === "unread", bookmarked_only: view === "saved", highlighted_only: view === "highlight", relevant_only: view === "relevant", query: query.trim() || null, sort, limit }),
    [source, category, sort, view, query, limit],
  );

  // the feed list is already loaded once for the whole window (status bar and here)
  const feeds = app.status.feeds;
  const cats = useLoad(() => api.newsCategories(), []);
  const page = useLoad(() => api.listArticles(filter), [JSON.stringify(filter), app.dataVersion]);
  // the Relevant to Me check: while it works through new articles, its view says so instead of looking empty
  const rel = useLoad(() => (view === "relevant" ? api.relevanceStatus() : Promise.resolve(null)), [view, app.dataVersion]);
  const { reload: reloadRel } = rel;
  const { reload: reloadPage } = page;
  useEffect(() => {
    if (view !== "relevant") return;
    const sub = listen("relevance-status", () => {
      reloadRel();
      reloadPage();
    });
    void sub.then(() => reloadRel()).catch(() => {}); // it may have changed before listening began
    return () => void sub.then((f) => f()).catch(() => {});
  }, [view, reloadRel, reloadPage]);
  const checking = view === "relevant" && !!rel.data?.checking;

  const resetLimit = <T,>(set: (v: T) => void) => (v: T) => {
    setLimit(PAGE);
    set(v);
  };

  const refresh = async () => {
    setLocalRefresh(true);
    setErr(null);
    try {
      const s = await api.refreshNews();
      setSummary(s);
      if (s.already_running) toast.info("A refresh is already running", "Its progress is shown at the bottom of the window.");
      else if (s.failed > 0) toast.warn(`Refreshed, but ${s.failed} feed${s.failed > 1 ? "s" : ""} failed`, `${s.new_articles} new article${s.new_articles === 1 ? "" : "s"}.`);
      else toast.ok("News refreshed", `${s.new_articles} new article${s.new_articles === 1 ? "" : "s"}${s.pruned ? `; ${s.pruned} older than your retention setting removed` : ""}.`);
      app.bumpData();
    } catch (e) {
      setErr(errMsg(e));
    } finally {
      setLocalRefresh(false);
    }
  };

  const run = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
      app.bumpData();
    } catch (e) {
      setErr(errMsg(e));
    }
  };

  const open = (a: Article) => {
    void run(async () => {
      await api.openExternal(a.url);
      if (!a.is_read) await api.markArticlesRead([a.id], true);
    });
  };

  const enabled = (feeds ?? []).filter((s) => s.enabled);
  const failing = enabled.filter((s) => s.consecutive_failures > 0);
  const allFailing = enabled.length > 0 && failing.length === enabled.length;
  const lastOk = enabled.map((s) => s.last_success_at).filter(Boolean).sort().at(-1) ?? null;
  const p = page.data;
  const busy = localRefresh || !!app.refreshing;
  const anyFilter = !!(query || source || category || view !== "all");
  // the heading names what's shown: the view ("News — Unread"), with the topic underneath
  const viewLabel = NEWS_VIEWS.find((v) => v.id === view)?.label ?? "All Headlines";

  return (
    <div className="page news-page">
      <div className="page-head">
        <div>
          <h1>News<span className="h1-sep" aria-hidden="true" /><span className="sr-only"> — </span>{viewLabel}</h1>
          <p className="sub">
            <span className="news-topic">{category ? <TopicGlyph topic={category} /> : null}{category || "All Topics"}</span>
            <span className="sub-meta">
              {" · "}{enabled.length} feed{enabled.length === 1 ? "" : "s"} · updated {lastOk ? timeAgo(lastOk) : "never"}
              {p && p.unread_total > 0 && <> · {p.unread_total > 999 ? "999+" : p.unread_total.toLocaleString()} unread</>}
            </span>
          </p>
        </div>
        <div className="page-head-actions">
          <button className={`btn filters-btn ${source || sort !== "newest" ? "narrowed" : ""}`} onClick={() => setFiltersOpen(!filtersOpen)} aria-expanded={filtersOpen} aria-controls="news-filters" aria-label="Filters" title="Filters">
            <Icon name="filter" size={15} />
          </button>
          <button className="btn" onClick={() => void refresh()} disabled={busy} aria-busy={busy} aria-label={busy ? "Refreshing" : "Refresh"}>
            {busy ? <span className="spinner" /> : <Icon name="refresh" size={15} />} <span className="btn-label">{busy ? "Refreshing…" : "Refresh"}</span>
          </button>
        </div>
      </div>

      {app.refreshing && (
        <div className="news-progress">
          <Progress value={app.refreshing.total ? app.refreshing.done / app.refreshing.total : 0} label="News refresh progress" />
        </div>
      )}

      <div className="stack" style={{ marginBottom: 12, gap: 8 }}>
        {err && <Notice kind="error" onClose={() => setErr(null)}>{err}</Notice>}
        {summary && !summary.already_running && summary.errors.length > 0 && (
          <Notice kind="warn" onClose={() => setSummary(null)}>
            {summary.failed} of {summary.attempted} feeds failed in the last refresh; the others were unaffected: {summary.errors.map((e) => e.source_name).join(", ")}.
          </Notice>
        )}
        {allFailing ? (
          <Notice kind="error">
            No feed could be reached, so nothing is updating. You may be offline. Headlines from {timeAgo(lastOk)} are still shown.{" "}
            <button className="link" onClick={() => app.navigate({ page: "settings", section: "news" })}>Feed Status</button>
          </Notice>
        ) : null}
      </div>

      <div className="news-layout">
        {/* the News rail: what to show (views) and which subject (topics). The two combine. */}
        <aside className="news-rail" aria-label="News views and topics">
          <div className="rail-group" role="group" aria-label="Show">
            <div className="rail-label">Views</div>
            {NEWS_VIEWS.map((v) => (
              <button key={v.id} className="rail-item" aria-pressed={view === v.id} onClick={() => resetLimit(setView)(v.id)}>
                <span className="rail-led" aria-hidden="true" />
                <span className="label">{v.label}</span>
                {v.id === "unread" && p && p.unread_total > 0 && <span className="rail-count">{p.unread_total > 999 ? "999+" : p.unread_total.toLocaleString()}</span>}
              </button>
            ))}
          </div>
          {(cats.data?.length ?? 0) > 0 && (
            <div className="rail-group" role="group" aria-label="Topic">
              <div className="rail-label">Topics</div>
              <button className="rail-item" aria-pressed={!category} onClick={() => resetLimit(setCategory)("")}>
                <span className="rail-led" aria-hidden="true" />
                <span className="label">All Topics</span>
              </button>
              {cats.data!.map((c) => (
                <button key={c} className="rail-item" aria-pressed={category === c} onClick={() => resetLimit(setCategory)(c)}>
                  <TopicGlyph topic={c} />
                  <span className="label">{c}</span>
                </button>
              ))}
            </div>
          )}
        </aside>

        <div className="news-main">
      {view === "all" && !anyFilter && <BriefingCard />}
      {checking && <WorkingCard title="Relevant to Me" state="Fetching New Articles" />}
      <div className="toolbar news-toolbar" id="news-filters" data-open={filtersOpen || !!q || undefined}>
        <input className="search" type="search" placeholder="Search headlines…" aria-label="Search cached headlines and summaries" value={q} onChange={(e) => resetLimit(setQ)(e.target.value)} />
        <select value={source} onChange={(e) => resetLimit(setSource)(e.target.value)} aria-label="Feed">
          <option value="">All Feeds</option>
          {enabled.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
        </select>
        <select value={sort} onChange={(e) => resetLimit(setSort)(e.target.value)} aria-label="Order">
          <option value="newest">Newest First</option>
          <option value="oldest">Oldest First</option>
          <option value="unread">Unread First</option>
        </select>
        {anyFilter && <button className="btn ghost sm" onClick={() => { setQ(""); setSource(""); setCategory(""); setView("all"); setLimit(PAGE); }}>Clear Filters</button>}
        {!readOnly && p && p.articles.some((a) => !a.is_read) && (
          <ConfirmButton label="Mark All Read" confirmLabel={`Mark ${p.total.toLocaleString()} as Read`} className="btn ghost sm" onConfirm={() => void run(() => api.markAllRead({ ...filter, limit: undefined }))} />
        )}
      </div>

      <div className="card news-list" aria-busy={page.loading}>
        {page.error && (
          <div className="card-pad stack">
            <Notice kind="error">Could not load headlines: {page.error}</Notice>
            <div><button className="btn" onClick={page.reload}>Try Again</button></div>
          </div>
        )}
        {page.loading && !p && !page.error && <SkeletonRows n={6} />}
        {p && p.articles.length === 0 && checking && <SkeletonRows n={3} />}
        {p && p.articles.length === 0 && view === "relevant" && !checking && !query && !source && !category && (
          <Empty title="Nothing Relevant Yet">
            Headlines that affect what you use show up here. Add your products and vendors in{" "}
            <button className="link" onClick={() => app.navigate({ page: "settings", section: "ai" })}>Settings › Local AI</button>.
          </Empty>
        )}
        {p && p.articles.length === 0 && !(view === "relevant" && !query && !source && !category) && (
          <Empty title={!anyFilter ? "No Headlines Yet" : "Nothing Matches"}>
            {enabled.length === 0 ? "Every feed is turned off. Turn some on in Settings › News." : anyFilter ? "Try clearing a filter or searching different words." : "Press Refresh to fetch the latest headlines."}
          </Empty>
        )}
        {p?.articles.map((a) => (
          <ArticleRow
            key={a.id}
            a={a}
            onOpen={() => open(a)}
            onToggleRead={() => void run(() => api.markArticlesRead([a.id], !a.is_read))}
            onToggleSave={readOnly ? undefined : () => void run(() => api.setBookmark(a.id, !a.is_bookmarked))}
            onCve={(c) => app.navigate({ page: "cve", query: c })}
          />
        ))}
      </div>
      {p && p.articles.length < p.total && (
        <div className="row" style={{ justifyContent: "center", marginTop: 14 }}>
          <button className="btn" onClick={() => setLimit((l) => l + PAGE)}>Show more ({(p.total - p.articles.length).toLocaleString()} more)</button>
        </div>
      )}
      {p && p.total > 0 && (
        <p className="faint small" style={{ textAlign: "center", marginTop: 12 }}>
          Topics and “exploitation reported” are Steelwire's keyword matching, not the publisher's labels. A red CVE is on CISA's known-exploited list. Headlines are third-party reporting.
        </p>
      )}
        </div>
      </div>
    </div>
  );
}
