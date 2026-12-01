// The pieces of a CVE result: the summary row (severity, exploitation, prediction, ransomware), what the CVE is, and
// what to do about it. Each panel names its source. A missing value is said plainly and is never presented as a sign
// that the CVE is harmless.
import type { ReactNode } from "react";
import { api } from "../api";
import { fullDate, timeAgo } from "../lib/format";
import { SEV_TONE, day, headlineCvss, pct, scoredBy, sevWord, versionRange, type CveProfile, type Fact, type KevDetails, type NvdDetails } from "../lib/cve";
import type { Observation } from "../types";
import { Icon, type IconName } from "../ui/icons";

const web = (u: string | null | undefined) => (u && /^https?:\/\//i.test(u) ? u : null);

function ExtLink({ href, children }: { href: string; children: ReactNode }) {
  return (
    <button type="button" className="link ext-link" onClick={() => void api.openExternal(href)} title={href}>
      {children} <Icon name="external" size={11} />
    </button>
  );
}

type Row = [label: string, value: ReactNode | null | undefined | false];

/** A two-column list of facts; rows without a value are left out. */
function Facts({ rows }: { rows: Row[] }) {
  const shown = rows.filter(([, v]) => v !== null && v !== undefined && v !== false && v !== "");
  if (!shown.length) return null;
  return (
    <dl className="facts">
      {shown.map(([label, value]) => (
        <div className="fact" key={label}>
          <dt>{label}</dt>
          <dd>{value}</dd>
        </div>
      ))}
    </dl>
  );
}

/** Where a panel's facts came from, and when. */
function SourceLine({ obs }: { obs: Observation }) {
  const ref = web(obs.source_ref);
  return (
    <div className="panel-source">
      <span>Source: <b>{obs.source_name}</b></span>
      <span title={fullDate(obs.imported_at)}>checked {timeAgo(obs.imported_at)}</span>
      {ref && <ExtLink href={ref}>Source Record</ExtLink>}
    </div>
  );
}

function Panel({ title, icon, children, source }: { title: string; icon: IconName; children: ReactNode; source?: ReactNode }) {
  return (
    <div className="card panel">
      <div className="panel-head"><Icon name={icon} size={16} /><h4>{title}</h4></div>
      <div className="panel-body">{children}</div>
      {source}
    </div>
  );
}

function Stat({ label, children, note }: { label: string; children: ReactNode; note?: ReactNode }) {
  return (
    <div className="cve-stat">
      <dt>{label}</dt>
      <dd>{children}{note && <span className="faint small">{note}</span>}</dd>
    </div>
  );
}

/**
 * The four facts that answer "how worried should I be": how bad it could be (CVSS), whether it is confirmed exploited
 * (CISA), how likely exploitation is soon (EPSS), and, only when CISA says so, ransomware use.
 */
export function CveSummary({ p, nvdFailed = false }: { p: CveProfile; nvdFailed?: boolean }) {
  const head = p.nvd ? headlineCvss(p.nvd.data.metrics) : null;
  const kev = p.kev?.data;
  const epss = p.epss?.data;
  return (
    <dl className="cve-summary">
      <Stat label="Severity" note={head ? `CVSS v${head.version} · potential impact` : p.nvd ? "NVD hasn't scored it yet" : nvdFailed ? "NVD didn't answer" : "No NVD record"}>
        {head ? <span className={`chip ${SEV_TONE[head.severity.toUpperCase()] ?? ""}`}>{head.score.toFixed(1)} {sevWord(head.severity)}</span> : <span className="muted">Not Scored</span>}
      </Stat>
      <Stat label="Exploited" note={kev ? `On CISA's list since ${day(kev.date_added)}` : "Not on CISA's known-exploited list"}>
        {kev ? <span className="chip danger"><Icon name="alert" size={12} /> Yes</span> : <span className="muted">Not Reported</span>}
      </Stat>
      <Stat label="EPSS" note={epss ? `Chance of exploitation in 30 days` : "No score yet"}>
        {epss ? <b className="cve-stat-num">{pct(epss.score)}</b> : <span className="muted">—</span>}
      </Stat>
      {kev?.ransomware_use === "Known" && (
        <Stat label="Ransomware" note="Used in ransomware campaigns">
          <span className="chip danger">Known</span>
        </Stat>
      )}
    </dl>
  );
}

const AFFECTED_SHOWN = 5;

function AffectedTable({ n }: { n: NvdDetails }) {
  return (
    <div className="table-scroll">
      <table className="tbl compact">
        <thead><tr><th>Vendor</th><th>Product</th><th>Versions</th></tr></thead>
        <tbody>{n.affected.map((a, i) => <tr key={i}><td>{a.vendor}</td><td>{a.product}</td><td className="mono small">{versionRange(a)}</td></tr>)}</tbody>
      </table>
      {n.affected_total > n.affected.length && <p className="small faint">Showing {n.affected.length} of {n.affected_total}. The full list is on the NVD page.</p>}
    </div>
  );
}

/** What the CVE is: NVD's description, weakness, affected products and references. */
export function WhatItIs({ nvd, failed = false }: { nvd?: Fact<NvdDetails>; failed?: boolean }) {
  const n = nvd?.data;
  return (
    <Panel title="What It Is" icon="bug" source={nvd ? <SourceLine obs={nvd.obs} /> : undefined}>
      {!n ? (
        <p className="small muted">{failed ? "NVD didn't answer, so the description and affected products aren't available. Try Run Again later." : "NVD has no record of this CVE yet. It may be reserved, rejected or very new."}</p>
      ) : (
        <>
          {n.description && <p className="vuln-desc">{n.description}</p>}
          <Facts
            rows={[
              ["Weakness", n.cwes.length ? n.cwes.join(", ") : null],
              ["Published", n.published ? <span title={fullDate(n.published)}>{day(n.published)}</span> : null],
              ["Affected", n.affected.length === 0 ? <span className="muted">NVD hasn't listed affected products yet</span> : null],
            ]}
          />
          {n.affected.length > 0 && n.affected.length <= AFFECTED_SHOWN && <AffectedTable n={n} />}
          {n.affected.length > AFFECTED_SHOWN && (
            <details className="sub-details">
              <summary>Affected Products ({n.affected_total})</summary>
              <AffectedTable n={n} />
            </details>
          )}
          {n.metrics.length > 1 && (
            <details className="sub-details">
              <summary>All CVSS Scores ({n.metrics.length})</summary>
              <div className="table-scroll">
                <table className="tbl compact cvss-tbl">
                  <thead><tr><th>Version</th><th>Score</th><th>Scored By</th><th>Vector</th></tr></thead>
                  <tbody>
                    {n.metrics.map((m, i) => (
                      <tr key={i}><td>v{m.version}</td><td>{m.score.toFixed(1)} {sevWord(m.severity)}</td><td className="small" title={m.source ?? undefined}>{scoredBy(m)}</td><td className="mono small selectable cvss-vector">{m.vector}</td></tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </details>
          )}
          {n.references.length > 0 && (
            <details className="sub-details">
              <summary>Advisories and References ({n.references_total})</summary>
              <ul className="ref-list">
                {n.references.map((r) => (
                  <li key={r.url}>
                    <ExtLink href={r.url}>{r.url.replace(/^https?:\/\//, "").slice(0, 90)}</ExtLink>
                    {r.tags.map((t) => <span key={t} className={`chip ${t === "Vendor Advisory" || t === "Patch" ? "ok" : t === "Exploit" ? "warn" : ""}`}>{t}</span>)}
                  </li>
                ))}
              </ul>
              {n.references_total > n.references.length && <p className="small faint">Showing {n.references.length} of {n.references_total}.</p>}
            </details>
          )}
        </>
      )}
    </Panel>
  );
}

/** What to do: CISA's required action and deadline. Only shown for a CVE on CISA's list. */
export function WhatToDo({ kev }: { kev: Fact<KevDetails> }) {
  const k = kev.data;
  return (
    <Panel title="What To Do" icon="check-circle" source={<SourceLine obs={kev.obs} />}>
      <Facts
        rows={[
          ["Required Action", k.required_action],
          ["Federal Due Date", k.due_date ? day(k.due_date) : null],
        ]}
      />
      <p className="small faint">The due date binds U.S. federal agencies; for everyone else it is a sensible deadline.</p>
    </Panel>
  );
}
