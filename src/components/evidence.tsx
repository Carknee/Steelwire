import { useState } from "react";
import { api } from "../api";
import { fullDate, statusLabel, timeAgo } from "../lib/format";
import type { Observation } from "../types";
import { Icon } from "../ui/icons";

function classChip(c: string | null) {
  if (!c) return null;
  return <span className={`chip ${c === "known_exploited" ? "danger" : ""}`}>Reported: {statusLabel(c)}</span>;
}

function prettyJson(s: string): string {
  try {
    return JSON.stringify(JSON.parse(s), null, 2);
  } catch {
    return s;
  }
}

/** One thing a source reported: what, when it was true, when Steelwire collected it, and the untouched raw record. */
export function ObservationView({ o }: { o: Observation }) {
  const [showRaw, setShowRaw] = useState(false);
  const external = o.source_ref && /^https?:\/\//.test(o.source_ref) ? o.source_ref : null;
  return (
    <div className="obs">
      <div className="obs-head">
        <span className="chip">{statusLabel(o.kind)}</span>
        {classChip(o.reported_classification)}
      </div>
      <div className="obs-summary">{o.summary}</div>
      <div className="obs-times">
        <span title={o.observed_at ? fullDate(o.observed_at) : ""}>Observed: {o.observed_at ? fullDate(o.observed_at) : "not reported by the source"}</span>
        <span title={fullDate(o.imported_at)}>Collected {timeAgo(o.imported_at)}</span>
        {external && (
          <button className="link row" style={{ display: "inline-flex", gap: 4 }} onClick={() => void api.openExternal(external)}>
            <Icon name="external" size={12} /> Source Record
          </button>
        )}
        {o.raw && (
          <button className="link" onClick={() => setShowRaw((s) => !s)} aria-expanded={showRaw}>
            {showRaw ? "Hide" : "Show"} Raw Data
          </button>
        )}
      </div>
      {showRaw && o.raw && <pre className="raw">{prettyJson(o.raw)}</pre>}
    </div>
  );
}

/** Observations grouped under the source that reported them, newest first within each source. */
export function EvidenceBySource({ observations }: { observations: Observation[] }) {
  const groups = new Map<string, Observation[]>();
  for (const o of observations) {
    const g = groups.get(o.source_name) ?? [];
    g.push(o);
    groups.set(o.source_name, g);
  }
  return (
    <div className="stack" style={{ gap: 12 }}>
      {[...groups.entries()].map(([source, list]) => (
        <div className="card evidence-group" key={source}>
          <div className="evidence-head">
            <b>{source}</b>
            <span className="faint small">{list.length} record{list.length === 1 ? "" : "s"}</span>
          </div>
          {list.map((o) => <ObservationView key={o.id} o={o} />)}
        </div>
      ))}
    </div>
  );
}
