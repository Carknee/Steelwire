import { useState } from "react";
import { api, errMsg } from "../../api";
import { useApp } from "../../context";
import { useLoad } from "../../lib/hooks";
import { timeAgo } from "../../lib/format";
import { Notice } from "../../components/common";
import { KeyForm } from "../../components/KeyForm";
import { useToast } from "../../ui/toast";

/** The three sources CVE Lookup asks: what each one is sent, its status, and the optional NVD key. */
export function CveSettings() {
  const app = useApp();
  const toast = useToast();
  const kev = useLoad(() => api.kevStatus(), [app.dataVersion]);
  const keys = useLoad(() => api.apiKeyStatus(), [app.dataVersion]);
  const [err, setErr] = useState<string | null>(null);
  const [syncing, setSyncing] = useState(false);

  return (
    <div className="stack" style={{ gap: 12 }}>
      {err && <Notice kind="error" onClose={() => setErr(null)}>{err}</Notice>}
      <div className="card">
        <div className="table-scroll"><table className="tbl intel-tbl">
          <thead><tr><th>Source</th><th>Gives</th><th>What Leaves This Computer</th><th>Status</th></tr></thead>
          <tbody>
            <tr className="has-actions">
              <td><strong>CISA Known Exploited Vulnerabilities</strong><div className="faint small">Public List · No Key</div></td>
              <td className="small" data-label="Gives">Confirmed exploitation, required action and due date</td>
              <td className="small muted" data-label="Sends">Nothing about what you look up. The whole public list is downloaded and matched on this computer.</td>
              <td className="small">
                {kev.data && kev.data.entries > 0 ? (
                  <><span className="dot ok" /> {kev.data.entries} entries<div className="faint">updated {timeAgo(kev.data.synced_at)}</div></>
                ) : (<><span className="dot warn" /> Not Downloaded Yet</>)}
              </td>
            </tr>
            <tr className="tbl-actions">
              <td colSpan={4}>
                <button className="btn sm" disabled={syncing} onClick={() => { setSyncing(true); void api.syncKev().then((n) => { toast.ok("Known-exploited list updated", `${n} entries.`); app.bumpData(); }, (e) => setErr(errMsg(e))).finally(() => setSyncing(false)); }}>
                  {syncing ? <span className="spinner" /> : "Update Now"}
                </button>
              </td>
            </tr>
            <tr className="has-actions">
              <td><strong>NIST NVD</strong><div className="faint small">Key Optional</div></td>
              <td className="small" data-label="Gives">Description, severity, weakness and affected products</td>
              <td className="small muted" data-label="Sends">The CVE id. A free key only raises the rate limit.</td>
              <td className="small"><span className="dot ok" /> Ready{keys.data?.nvd ? " · key saved" : ""}</td>
            </tr>
            <tr className="tbl-actions">
              <td colSpan={4}><KeyForm service="nvd" configured={!!keys.data?.nvd} onChanged={app.bumpData} onError={setErr} placeholder="Optional NVD API key" /></td>
            </tr>
            <tr>
              <td><strong>FIRST EPSS</strong><div className="faint small">No Key</div></td>
              <td className="small" data-label="Gives">The chance of exploitation in the next 30 days</td>
              <td className="small muted" data-label="Sends">The CVE id.</td>
              <td className="small"><span className="dot ok" /> Ready</td>
            </tr>
          </tbody>
        </table></div>
      </div>
      <p className="faint small" style={{ margin: 0 }}>The key is kept in Windows Credential Manager and is never shown again.</p>
    </div>
  );
}
