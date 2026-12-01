import { useCallback, useEffect, useRef, useState } from "react";
import { api, errMsg } from "../api";
import { useApp } from "../context";
import { useDebounced, useLoad, useReadOnly } from "../lib/hooks";
import { fullDate, timeAgo } from "../lib/format";
import { SEV_TONE, SOURCE_NAMES, buildProfile, day, productLine, readCveInput, sevWord, wantsSuggestions } from "../lib/cve";
import type { EntityDetail, HistoryItem, LookupOutcome } from "../types";
import { EvidenceBySource } from "../components/evidence";
import { signalActivity } from "../components/EnvironmentCanvas";
import { Scanner } from "../components/art";
import { CveSummary, WhatItIs, WhatToDo } from "../components/cve";
import { ConfirmButton, Empty, Notice } from "../components/common";
import { CopyValue, SkeletonRows } from "../ui/controls";
import { Icon } from "../ui/icons";
import { useToast } from "../ui/toast";

/** One row of the sources table, from a lookup that just ran or from the stored lookup log. */
export interface SourceRow { key: string; name: string; status: "ok" | "empty" | "error"; message: string; at: string | null }

const STATUS_WORD: Record<SourceRow["status"], string> = { ok: "Answered", empty: "No Record", error: "Failed" };
const STATUS_TONE: Record<SourceRow["status"], string> = { ok: "ok", empty: "", error: "danger" };

export function rowsFromRun(out: LookupOutcome[], at: string): SourceRow[] {
  return out.map((o, i) => ({ key: `${o.source}-${i}`, name: SOURCE_NAMES[o.source] ?? o.source, status: o.status, message: o.message, at }));
}

/** Latest stored outcome per source (the lookup log keeps every attempt, newest first). */
export function rowsFromLog(d: EntityDetail): SourceRow[] {
  const seen = new Set<string>();
  const rows: SourceRow[] = [];
  for (const l of d.lookups) {
    if (seen.has(l.source_key)) continue;
    seen.add(l.source_key);
    rows.push({ key: l.source_key, name: SOURCE_NAMES[l.source_key] ?? l.source_name, status: l.status, message: l.message, at: l.created_at });
  }
  return rows;
}

/** The chip a history row carries: exploited first, else the severity. */
export function historyChip(h: HistoryItem): { tone: string; text: string } | null {
  if (h.exploited) return { tone: "danger", text: "Exploited" };
  if (h.severity && h.score !== null) return { tone: SEV_TONE[h.severity.toUpperCase()] ?? "", text: `${h.score.toFixed(1)} ${sevWord(h.severity)}` };
  return null;
}

/**
 * CVE Lookup: one field for a CVE id (or product words to find one), then one concise result: the summary row, what
 * the CVE is, what to do about it, the headlines that mention it, and every source behind it at the bottom.
 */
export default function CveLookup() {
  const app = useApp();
  const readOnly = useReadOnly();
  const toast = useToast();
  const [input, setInput] = useState("");
  const [entityId, setEntityId] = useState<number | null>(null);
  const [run, setRun] = useState<{ entity: number; rows: SourceRow[] } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const field = useRef<HTMLInputElement>(null);
  /** One lookup at a time, even if a click, Enter and an arriving link land together. */
  const inFlight = useRef(false);
  const [focused, setFocused] = useState(false);
  const [sel, setSel] = useState(-1);
  const [syncing, setSyncing] = useState(false);

  const res = readCveInput(input);
  const showSuggest = wantsSuggestions(input);
  const q = useDebounced(input.trim(), 120);
  const sugg = useLoad(() => (showSuggest && q ? api.suggestCves(q, 8) : Promise.resolve([])), [showSuggest, q, app.dataVersion]);
  const kev = useLoad(() => api.kevStatus(), [app.dataVersion]);
  const history = useLoad<HistoryItem[]>(() => api.cveHistory(30), [app.dataVersion]);
  const kevRecent = useLoad(() => api.suggestCves("", 20), [app.dataVersion]);
  const detail = useLoad(() => (entityId === null ? Promise.resolve(null) : api.getCve(entityId)), [entityId, app.dataVersion]);
  const news = useLoad(() => (detail.data ? api.listArticles({ cve: detail.data.entity.value, limit: 6 }) : Promise.resolve(null)), [detail.data?.entity.value]);
  const options = showSuggest && focused && !busy ? (sugg.data ?? []) : [];
  useEffect(() => setSel(-1), [input]);

  const lookUp = useCallback(async (raw: string) => {
    const r = readCveInput(raw);
    if (!r.value || inFlight.current) return;
    if (!r.valid) return setErr(r.hint);
    inFlight.current = true;
    field.current?.blur(); // the suggestions close once a lookup starts
    setBusy(r.value);
    signalActivity(true);
    setErr(null);
    try {
      const ent = await api.addCve(r.value);
      setEntityId(ent.id);
      setRun(null);
      const out = await api.lookupCve(ent.id);
      setRun({ entity: ent.id, rows: rowsFromRun(out, new Date().toISOString()) });
      app.bumpData();
      if (out.some((o) => o.status === "error")) toast.warn("Some sources didn't answer", "The result is incomplete. Sources & Raw Data says which.");
    } catch (e) {
      setErr(errMsg(e));
    } finally {
      inFlight.current = false;
      setBusy(null);
      signalActivity(false);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Arriving from elsewhere: a CVE id runs straight away; a stored result opens without contacting anything.
  useEffect(() => {
    const r = app.route;
    if (r.entity) {
      setEntityId(r.entity);
      setRun(null);
      setErr(null);
    } else if (r.query) {
      setInput(r.query);
      void lookUp(r.query);
    } else if (app.active) {
      field.current?.focus();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [app.route.nonce]);

  const openStored = (id: number) => {
    setEntityId(id);
    setRun(null);
    setErr(null);
  };
  const choose = (id: string) => {
    setInput(id);
    void lookUp(id);
  };

  const d = detail.data;
  const e = d?.entity;
  const rows = d ? (run && run.entity === d.entity.id ? run.rows : rowsFromLog(d)) : [];
  const failed = rows.filter((r) => r.status === "error");
  const profile = d ? buildProfile(d.observations) : null;
  const product = profile ? productLine(profile) : null;
  const nvdFailed = !profile?.nvd && rows.some((r) => r.name === SOURCE_NAMES.nvd && r.status === "error");

  return (
    <div className="page inv-page">
      <div className="inv-frame">
        <div className="page-head">
          <div>
            <h1>CVE Lookup</h1>
            <p className="sub">
              <span className="sub-long">Severity, exploitation and what to do for any CVE, from CISA, NIST NVD and FIRST EPSS. Every fact names its source.</span>
              <span className="sub-short">Look up any CVE.</span>
            </p>
          </div>
        </div>

        <div className="inv-layout">
          <div className="inv-main">
            <form className="card card-pad stack inv-form" onSubmit={(ev) => { ev.preventDefault(); if (sel >= 0 && options[sel]) choose(options[sel].id); else void lookUp(input); }}>
              <div className="inv-input">
                <Icon name="bug" />
                <input
                  ref={field}
                  type="text"
                  value={input}
                  onChange={(ev) => { setInput(ev.target.value); setErr(null); }}
                  onFocus={() => setFocused(true)}
                  onBlur={() => setFocused(false)}
                  onKeyDown={(ev) => {
                    if (!options.length) return;
                    if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
                      ev.preventDefault();
                      setSel((s) => (s + (ev.key === "ArrowDown" ? 1 : -1) + options.length) % options.length);
                    } else if (ev.key === "Escape") {
                      setFocused(false);
                    }
                  }}
                  placeholder="CVE-2024-3094, or a product to search"
                  aria-label="CVE id, or a product to search"
                  role="combobox"
                  aria-expanded={options.length > 0}
                  aria-controls="cve-suggestions"
                  aria-activedescendant={sel >= 0 ? `cve-opt-${sel}` : undefined}
                  aria-describedby="inv-hint"
                  aria-invalid={!!input.trim() && !res.valid && !res.search}
                  spellCheck={false}
                  autoComplete="off"
                  maxLength={200}
                  disabled={!!busy}
                />
                <button className="btn primary" disabled={!!busy || !res.valid} aria-busy={!!busy}>
                  {busy ? <span className="spinner" /> : <Icon name="search" size={15} />} {busy ? "Looking Up…" : "Look Up"}
                </button>
              </div>
              <p id="inv-hint" className={`tool-hint ${input.trim() ? (res.valid || res.search ? "ok" : "bad") : ""}`} role="status">
                {res.hint}
                {res.valid && res.value !== input.trim().toUpperCase() && <> · will look up <span className="mono">{res.value}</span></>}
              </p>

              {options.length > 0 || (showSuggest && focused && input.trim() && !sugg.loading && !res.valid) ? (
                <div className="sugg" role="listbox" id="cve-suggestions" aria-label="Matching CVEs">
                  {options.map((o, i) => (
                    <button type="button" key={o.id} id={`cve-opt-${i}`} role="option" aria-selected={i === sel} className="sugg-row" onMouseDown={(ev) => ev.preventDefault()} onMouseEnter={() => setSel(i)} onClick={() => choose(o.id)}>
                      <span className="value">{o.id}</span>
                      <span className="sugg-main">{o.title && <b>{o.title}</b>}<small>{o.detail}</small></span>
                      <span className="chip">{o.source}</span>
                    </button>
                  ))}
                  {options.length === 0 && <div className="sugg-empty">No matching CVEs on this computer. You can still type a full CVE id.</div>}
                  {kev.data && kev.data.entries === 0 && (
                    <div className="sugg-empty">
                      Suggestions come from CISA's list of known-exploited vulnerabilities, which isn't on this computer yet.{" "}
                      <button type="button" className="link" onMouseDown={(ev) => ev.preventDefault()} disabled={syncing} onClick={() => { setSyncing(true); void api.syncKev().then(() => app.bumpData(), (x) => setErr(errMsg(x))).finally(() => setSyncing(false)); }}>
                        {syncing ? "Downloading…" : "Download It (Nothing Is Sent)"}
                      </button>
                    </div>
                  )}
                </div>
              ) : null}
              {err && <Notice kind="error" onClose={() => setErr(null)}>{err}</Notice>}
            </form>

            {busy && <div className="card scan-card" style={{ marginTop: 14 }} role="status"><Scanner target={busy} /><p className="faint small">Asking all three sources at once.</p></div>}
            {detail.error && <Notice kind="error">{detail.error}</Notice>}

            {d && e && profile && (
              <div className="inv-result stack" aria-busy={!!busy}>
                <div className="card card-pad inv-subject">
                  <div className="row wrap">
                    <CopyValue value={e.value} className="selectable inv-value" />
                    {d.relevant_to && <span className="chip relevant" title="Matches your Relevant to Me list (Settings › Local AI)">Relevant · {d.relevant_to}</span>}
                    <span className="spacer" />
                    <button className="btn ghost sm" onClick={() => choose(e.value)} disabled={!!busy}><Icon name="refresh" size={14} /> Run Again</button>
                    {!readOnly && (
                      <ConfirmButton
                        label="Remove"
                        confirmLabel="Remove It"
                        className="btn ghost sm"
                        dialog={{ title: "Remove This from Your History?", body: <>This deletes <span className="value">{e.value}</span> and everything stored about it. You can look it up again at any time.</> }}
                        onConfirm={() => void api.deleteCve(e.id).then(() => { setEntityId(null); setRun(null); app.bumpData(); }, (x) => setErr(errMsg(x)))}
                      />
                    )}
                  </div>
                  {product && <div className="cve-product">{product}</div>}
                  <div className="faint small cve-meta">
                    {e.last_investigated_at && <span title={fullDate(e.last_investigated_at)}>Checked {timeAgo(e.last_investigated_at)}</span>}
                    {profile.nvd?.data.published && <span>Published {day(profile.nvd.data.published)}</span>}
                  </div>
                  <CveSummary p={profile} nvdFailed={nvdFailed} />
                </div>

                {failed.length > 0 && (
                  <Notice kind="warn">{failed.map((r) => r.name).join(" and ")} didn't answer, so this result is incomplete. Try Run Again later.</Notice>
                )}

                <WhatItIs nvd={profile.nvd} failed={nvdFailed} />
                {profile.kev && <WhatToDo kev={profile.kev} />}

                <section className="section">
                  <h3>In the News</h3>
                  {news.data && news.data.articles.length > 0 ? (
                    <div className="card">
                      {news.data.articles.map((a) => (
                        <div className="note" key={a.id}>
                          <button className="link" onClick={() => void api.openExternal(a.url)}>{a.title}</button>
                          <div className="faint small">{a.source_name} · {timeAgo(a.published_at ?? a.retrieved_at)}</div>
                        </div>
                      ))}
                    </div>
                  ) : (
                    <div className="muted small">No cached headline mentions this CVE.</div>
                  )}
                </section>

                <details className="card tech-details">
                  <summary>Sources & Raw Data</summary>
                  <div className="tech-body stack">
                    {rows.length > 0 && (
                      <table className="tbl inv-sources">
                        <tbody>
                          {rows.map((r) => (
                            <tr key={r.key}>
                              <td className="src-name"><b>{r.name}</b></td>
                              <td className="src-status"><span className={`chip ${STATUS_TONE[r.status]}`}>{STATUS_WORD[r.status]}</span></td>
                              <td className="small muted">{r.message}</td>
                              <td className="small faint src-time" title={r.at ? fullDate(r.at) : ""}>{r.at ? timeAgo(r.at) : ""}</td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    )}
                    <p className="small faint src-legend">“No Record” means the source answered and had nothing. That is not evidence the CVE is harmless, and a failed source tells nothing either way.</p>
                    {d.observations.length > 0 && <EvidenceBySource observations={d.observations} />}
                  </div>
                </details>
              </div>
            )}

            {!entityId && !busy && !err && (
              <div className="card inv-empty">
                <Empty title="Nothing Looked Up Yet">
                  Type a CVE id above, or a product name to find one. Only the CVE id ever leaves this computer.
                </Empty>
              </div>
            )}
          </div>

          <aside className="inv-aside stack">
            <div className="card">
              <div className="card-head">
                <h2><Icon name="clock" />History</h2>
                {!readOnly && (history.data?.length ?? 0) > 0 && (
                  <ConfirmButton
                    label="Clear"
                    confirmLabel="Clear History"
                    className="btn ghost sm"
                    dialog={{ title: "Clear Your Lookup History?", body: "This deletes every CVE you looked up and everything Steelwire stored about them. News, settings and saved keys are not affected." }}
                    onConfirm={() => void api.clearLookupHistory().then(() => { setEntityId(null); setRun(null); app.bumpData(); toast.ok("History cleared"); }, (x) => setErr(errMsg(x)))}
                  />
                )}
              </div>
              {history.loading && !history.data && <SkeletonRows n={4} />}
              {history.data && history.data.length === 0 && <div className="card-pad muted small">CVEs you look up appear here.</div>}
              {history.data?.map((h) => {
                const chip = historyChip(h);
                return (
                  <button key={h.id} className={`list-row ${h.id === entityId ? "on" : ""}`} onClick={() => openStored(h.id)} aria-current={h.id === entityId ? "true" : undefined} title={`Show the stored result (nothing is contacted). Looked up ${fullDate(h.last_investigated_at)}`}>
                    <span className="list-row-main"><b className="value">{h.value}</b><small>{timeAgo(h.last_investigated_at)}</small></span>
                    {chip && <span className={`chip ${chip.tone}`}>{chip.text}</span>}
                  </button>
                );
              })}
            </div>

            {!e && (
              <div className="card">
                <div className="card-head"><h2><Icon name="alert" />Recently Known-Exploited</h2></div>
                {(() => {
                  const list = (kevRecent.data ?? []).filter((s) => s.source.includes("Known Exploited")).slice(0, 6);
                  if (list.length === 0) return <div className="card-pad muted small">{kevRecent.loading ? "Loading…" : "CISA's known-exploited list isn't on this computer yet. Looking up any CVE downloads it (nothing about you is sent)."}</div>;
                  return list.map((s) => (
                    <button key={s.id} className="list-row" onClick={() => choose(s.id)}>
                      <span className="list-row-main"><b className="value">{s.id}</b><small>{s.title}</small></span>
                    </button>
                  ));
                })()}
              </div>
            )}
          </aside>
        </div>
      </div>
    </div>
  );
}
