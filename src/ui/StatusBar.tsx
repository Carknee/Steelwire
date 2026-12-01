import type { GoExtra, Page } from "../context";
import { timeAgo } from "../lib/format";
import { Progress } from "./controls";
import { useReadOnly } from "../lib/hooks";
import type { StatusInputs } from "./status";

/**
 * One quiet line at the bottom of the window. It says something only when there is something to say: a refresh in
 * progress (with its real progress), feeds that are failing, or a database problem. Otherwise it just says when the
 * news was last updated.
 */
export function StatusBar({ inputs, lastRefresh, go }: { inputs: StatusInputs; lastRefresh: string | null; go: (p: Page, extra?: GoExtra) => void }) {
  const enabled = (inputs.feeds ?? []).filter((s) => s.enabled);
  const failing = enabled.filter((s) => s.consecutive_failures > 0);
  const readOnly = useReadOnly();
  let body;
  if (inputs.db && !inputs.db.ok) {
    body = <span className="sb-msg" data-tone="error"><span className="dot err" />The local database could not be opened: {inputs.db.error}</span>;
  } else if (inputs.refreshing) {
    const { done, total } = inputs.refreshing;
    body = (
      <span className="sb-msg" data-tone="busy">
        <span className="spinner" />Refreshing news: {done} of {total} feeds
        <span className="sb-progress"><Progress value={total ? done / total : 0} label="News refresh progress" /></span>
      </span>
    );
  } else if (failing.length > 0) {
    body = (
      <button className="sb-msg link" data-tone="warn" onClick={() => go("settings", { section: "news" })} title="Open feed status in Settings">
        <span className="dot warn" />{failing.length === enabled.length ? "No feed could be reached" : `${failing.length} of ${enabled.length} feeds failing`}
      </button>
    );
  } else {
    body = <span className="sb-msg faint">{inputs.db === null ? "Starting…" : lastRefresh ? `News updated ${timeAgo(lastRefresh)}` : "News not fetched yet"}</span>;
  }
  return (
    <footer className="statusbar" aria-label="Status" role="status" aria-live="polite">
      {body}
      {readOnly && <span className="sb-readonly" title="Opened from another device: you can read and look up CVEs, but settings and saved data can only be changed on the PC running Steelwire.">Read-Only<span className="sb-long"> Remote Session</span></span>}
    </footer>
  );
}
