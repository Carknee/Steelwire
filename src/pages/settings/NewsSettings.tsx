import { useEffect, useState } from "react";
import { api, errMsg } from "../../api";
import { useApp } from "../../context";
import { useLoad } from "../../lib/hooks";
import { fullDate, statusLabel, timeAgo } from "../../lib/format";
import type { NewsSource, Settings } from "../../types";
import { ConfirmButton, Notice } from "../../components/common";
import { Progress, SkeletonRows, Toggle } from "../../ui/controls";
import { Icon } from "../../ui/icons";
import { useToast } from "../../ui/toast";

const RETENTION: [string, string][] = [["30", "30 Days"], ["60", "60 Days"], ["90", "90 Days (Default)"], ["180", "6 Months"], ["365", "1 Year"], ["0", "Keep Everything"]];

function health(s: NewsSource): { cls: string; label: string } {
  if (!s.enabled) return { cls: "off", label: "Off" };
  if (s.consecutive_failures > 0) return { cls: "err", label: `Failing (${s.consecutive_failures}×)` };
  if (!s.last_success_at) return { cls: "warn", label: "Not Fetched Yet" };
  return { cls: "ok", label: "Working" };
}

/** News: how often to refresh, which feeds to read, and what happened on recent refreshes. */
export function NewsSettings({ settings, save }: { settings: Settings; save: (c: Record<string, string>, label: string) => Promise<void> }) {
  const app = useApp();
  const toast = useToast();
  const sources = useLoad(() => api.newsSources(), [app.dataVersion]);
  const history = useLoad(() => api.newsHistory(undefined, 40), [app.dataVersion]);
  const [minutes, setMinutes] = useState(String(settings.news_refresh_minutes));
  const [busy, setBusy] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [link, setLink] = useState("");
  useEffect(() => setMinutes(String(settings.news_refresh_minutes)), [settings.news_refresh_minutes]);

  const run = async (key: string, fn: () => Promise<unknown>, ok?: string) => {
    setBusy(key);
    setErr(null);
    try {
      await fn();
      if (ok) toast.ok(ok);
      app.bumpData();
    } catch (e) {
      setErr(errMsg(e));
    } finally {
      setBusy(null);
    }
  };

  const on = (sources.data ?? []).filter((s) => s.enabled);
  const failing = on.filter((s) => s.consecutive_failures > 0).length;

  return (
    <div className="stack" style={{ gap: 16 }}>
      <div className="row wrap">
        <Toggle checked={settings.news_auto_refresh} label="Refresh news automatically" onChange={(v) => void save({ "news.auto_refresh": String(v) }, "Auto-refresh")} />
        <span>Refresh automatically every</span>
        <input type="number" min={5} max={1440} value={minutes} onChange={(e) => setMinutes(e.target.value)} aria-label="Refresh interval in minutes (5 to 1440)" style={{ width: 90 }} />
        <span>minutes</span>
        <button className="btn sm" onClick={() => void save({ "news.refresh_minutes": minutes }, "Refresh interval")} disabled={minutes === String(settings.news_refresh_minutes)}>Save</button>
      </div>
      <div className="row wrap">
        <label className="field" style={{ width: 240 }}>
          <span>Keep News For</span>
          <select value={String(settings.news_retention_days)} onChange={(e) => void save({ "news.retention_days": e.target.value }, "News retention")}>
            {RETENTION.map(([d, label]) => <option key={d} value={d}>{label}</option>)}
            {!RETENTION.some(([d]) => d === String(settings.news_retention_days)) && <option value={String(settings.news_retention_days)}>{settings.news_retention_days} days</option>}
          </select>
        </label>
        <p className="faint small" style={{ margin: "18px 0 0", flex: "1 1 200px" }}>Saved articles are always kept.</p>
      </div>

      {err && <Notice kind="error" onClose={() => setErr(null)}>{err}</Notice>}

      <div className="card">
        <div className="card-head">
          <h3 style={{ margin: 0 }}>Feeds <span className="faint small">{on.length} on{failing ? ` · ${failing} failing` : ""}</span></h3>
          <button className="btn sm" disabled={busy === "all" || !!app.refreshing} onClick={() => void run("all", async () => { const s = await api.refreshNews(); toast.ok("News refreshed", `${s.new_articles} new, ${s.failed} failed.`); })}>
            {busy === "all" || app.refreshing ? <span className="spinner" /> : <Icon name="refresh" size={14} />} Refresh all
          </button>
        </div>
        {app.refreshing && (
          <div className="card-pad" style={{ paddingBottom: 4 }}>
            <div className="row small muted" style={{ marginBottom: 6 }}><span>Fetching Feeds</span><span className="spacer" /><span>{app.refreshing.done} of {app.refreshing.total} finished</span></div>
            <Progress value={app.refreshing.total ? app.refreshing.done / app.refreshing.total : 0} label="News refresh progress" />
          </div>
        )}
        {sources.loading && !sources.data && <SkeletonRows n={5} />}
        {sources.error && <div className="card-pad"><Notice kind="error">{sources.error}</Notice></div>}
        {sources.data && (
          <div className="table-scroll"><table className="tbl feeds-tbl">
            <thead><tr><th>On</th><th>Feed</th><th>Status</th><th>Last Success</th><th>Articles</th><th /></tr></thead>
            <tbody>
              {sources.data.map((s) => {
                const h = health(s);
                return (
                  <tr key={s.id} style={{ opacity: s.enabled ? 1 : 0.6 }}>
                    <td><Toggle checked={s.enabled} label={"Read " + s.name} onChange={(v) => void run(s.id, () => api.setNewsSourceEnabled(s.id, v))} /></td>
                    <td>
                      <button className="link" style={{ fontWeight: 600 }} onClick={() => void api.openExternal(s.site_url)} title="Open the publisher's site">{s.name}</button>
                      {s.official && <span className="chip info" style={{ marginLeft: 6 }}>Official</span>}
                      {!s.builtin && <span className="chip" style={{ marginLeft: 6 }}>Custom</span>}
                      <div className="faint small mono feed-url" style={{ wordBreak: "break-all" }}>{s.feed_url}</div>
                    </td>
                    <td className="small" title={h.label}>
                      <span className={`dot ${h.cls}`} /> <span className="feed-status-label">{h.label}</span>
                      {s.last_error && <div className="small" style={{ color: "var(--danger)", maxWidth: 260 }}>{s.last_error}</div>}
                    </td>
                    <td className="small" title={s.last_success_at ? fullDate(s.last_success_at) : ""}>{s.last_success_at ? timeAgo(s.last_success_at) : "—"}</td>
                    <td className="small">{s.article_count}</td>
                    <td style={{ textAlign: "right", whiteSpace: "nowrap" }}>
                      <button className="btn ghost sm" disabled={busy === `r-${s.id}`} onClick={() => void run(`r-${s.id}`, async () => { const r = await api.refreshNews(s.id); if (r.failed) throw new Error(r.errors[0]?.message ?? "Refresh failed"); })}>
                        {busy === `r-${s.id}` ? <span className="spinner" /> : "Refresh"}
                      </button>
                      {!s.builtin && <ConfirmButton label="Remove" confirmLabel="Remove" className="btn ghost sm" onConfirm={() => void run(s.id, () => api.removeNewsSource(s.id))} />}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table></div>
        )}
        <form className="card-pad row wrap add-source" style={{ borderTop: "1px solid var(--border)" }} onSubmit={(e) => {
          e.preventDefault();
          void run("add", async () => {
            const added = await api.addNewsSource(link);
            setLink("");
            toast.ok(`Added ${added.name}`, "Fetching its headlines now.");
            await api.refreshNews(added.id);
          });
        }}>
          <input type="text" inputMode="url" placeholder="Paste a news site or feed link" value={link} onChange={(e) => setLink(e.target.value)} aria-label="Link to a news site or its feed" spellCheck={false} autoComplete="off" maxLength={2048} style={{ flex: 1, minWidth: 240 }} />
          <button className="btn" disabled={!link.trim() || busy === "add"}>{busy === "add" ? <><span className="spinner" /> Finding Feed…</> : "Add Source"}</button>
        </form>
      </div>

      <details className="card">
        <summary className="card-pad" style={{ cursor: "pointer" }}>Recent Refresh Attempts</summary>
        {history.data && history.data.length === 0 && <div className="card-pad muted small">No refresh has run yet.</div>}
        {history.data && history.data.length > 0 && (
          <div className="table-scroll"><table className="tbl">
            <tbody>
              {history.data.map((h) => (
                <tr key={h.id}>
                  <td className="small faint" style={{ whiteSpace: "nowrap" }}>{fullDate(h.finished_at)}</td>
                  <td className="small">{h.source_name}</td>
                  <td><span className={`chip ${h.status === "ok" ? "ok" : h.status === "error" ? "danger" : ""}`}>{h.status === "not_modified" ? "Unchanged" : statusLabel(h.status)}</span></td>
                  <td className="small muted">{h.status === "ok" ? `${h.new_articles} new` : h.message}</td>
                </tr>
              ))}
            </tbody>
          </table></div>
        )}
      </details>
    </div>
  );
}
