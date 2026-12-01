import { useCallback, useEffect, useState, type ReactNode } from "react";
import { api, errMsg } from "../api";
import { useApp, type SettingsSection } from "../context";
import { useLoad, useReadOnly } from "../lib/hooks";
import { ConfirmButton, Notice } from "../components/common";
import { WebCard } from "../components/WebCard";
import { isWeb } from "../transport";
import { SkeletonRows, Toggle } from "../ui/controls";
import { Icon, type IconName } from "../ui/icons";
import { useMotionPref, type MotionPref } from "../ui/motion";
import { useToast } from "../ui/toast";
import { NewsSettings } from "./settings/NewsSettings";
import { CveSettings } from "./settings/CveSettings";
import { ModelDownload } from "./settings/ModelDownload";

const SECTIONS: { id: SettingsSection; label: string; icon: IconName }[] = [
  { id: "appearance", label: "Appearance", icon: "sparkle" },
  { id: "news", label: "News", icon: "news" },
  { id: "cve", label: "CVE Data", icon: "shield" },
  { id: "ai", label: "Local AI", icon: "cpu" },
  { id: "remote", label: "Remote Access", icon: "globe" },
  { id: "privacy", label: "Privacy & Data", icon: "db" },
];

/** Scroll a section into view inside the page's own scroll area only (scrollIntoView would also shift the fixed window frame). */
function jumpTo(id: SettingsSection, smooth = true) {
  const el = document.getElementById(`settings-${id}`);
  const host = el?.closest<HTMLElement>(".page-host");
  if (!el || !host) return;
  const top = el.getBoundingClientRect().top - host.getBoundingClientRect().top + host.scrollTop - 12;
  host.scrollTo({ top, behavior: smooth ? "smooth" : "auto" });
}

function Section({ id, title, icon, sub, children }: { id: SettingsSection; title: string; icon: IconName; sub?: string; children: ReactNode }) {
  return (
    <section className="card card-pad stack settings-section" id={`settings-${id}`} aria-labelledby={`settings-${id}-h`}>
      {/* the title is a direct child of the section, so it stays pinned to the top while the section scrolls past */}
      <h2 className="settings-section-title" id={`settings-${id}-h`}><Icon name={icon} size={16} />{title}</h2>
      {sub && <p className="faint small settings-section-sub">{sub}</p>}
      {children}
    </section>
  );
}

/** Every setting in one place, grouped, with an index to jump between groups. */
export default function SettingsPage() {
  const app = useApp();
  const readOnly = useReadOnly();
  const toast = useToast();
  const settings = useLoad(() => api.getSettings(), [app.dataVersion]);
  const ollama = useLoad(() => api.ollamaStatus(), []);
  const [motion, setMotion] = useMotionPref();
  const [url, setUrl] = useState("");
  const [watch, setWatch] = useState("");
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    if (settings.data) {
      setUrl(settings.data.ollama_url);
      setWatch(settings.data.watchlist.join("\n"));
    }
  }, [settings.data]);

  // Arriving with a section (for example "add a key" from CVE Lookup) scrolls straight to it.
  useEffect(() => {
    const s = app.route.section;
    if (!s || !settings.data) return;
    requestAnimationFrame(() => jumpTo(s));
  }, [app.route.nonce, app.route.section, settings.data]);

  const save = async (changes: Record<string, string>, label: string) => {
    setErr(null);
    try {
      await api.updateSettings(changes);
      toast.ok(`${label} saved`);
      app.bumpData();
    } catch (e) {
      setErr(errMsg(e));
      toast.error(`${label} not saved`, errMsg(e));
    }
  };

  const s = settings.data;
  const o = ollama.data;
  const { reload: reloadOllama } = ollama;
  const { bumpData } = app;
  // a downloaded model shows in the list, and is chosen if none was
  const onModelReady = useCallback(() => {
    reloadOllama();
    bumpData();
  }, [reloadOllama, bumpData]);
  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>Settings</h1>
          <p className="sub">All optional, and kept on this computer.</p>
        </div>
      </div>
      <div className="settings-layout">
      {/* the section rail: one entry per section, like a control panel's index */}
      <nav className="settings-index" aria-label="Settings sections">
        {SECTIONS.map((x) => (
          <button key={x.id} className="rail-item" onClick={() => jumpTo(x.id)}>
            <Icon name={x.icon} size={15} /> <span className="label">{x.label}</span>
          </button>
        ))}
      </nav>
      <div className="settings-content">
      {readOnly && <div style={{ marginBottom: 12 }}><Notice kind="info">Read-only: settings can only be changed on the PC running Steelwire.</Notice></div>}
      {settings.loading && !s && <div className="card"><SkeletonRows n={4} /></div>}
      {settings.error && <Notice kind="error">{settings.error}</Notice>}
      {err && <div style={{ marginBottom: 12 }}><Notice kind="error" onClose={() => setErr(null)}>{err}</Notice></div>}
      {s && (
        <div className="stack settings-body">
          <Section id="appearance" title="Appearance" icon="sparkle">
            <label className="field" style={{ maxWidth: 380 }}>
              <span>Animations</span>
              <select value={motion} onChange={(e) => setMotion(e.target.value as MotionPref)}>
                <option value="system">Follow System Setting (Recommended)</option>
                <option value="reduce">Reduce Motion</option>
                <option value="full">Always Animate</option>
              </select>
            </label>
          </Section>

          {/* everything below changes Steelwire itself; a read-only remote session sees it but cannot use it (the server refuses too) */}
          <fieldset className="ro-fieldset" disabled={readOnly}>
          <Section id="news" title="News" icon="news">
            <NewsSettings settings={s} save={save} />
          </Section>

          <Section id="cve" title="CVE Data" icon="shield">
            <CveSettings />
          </Section>

          <Section id="ai" title="Local AI" icon="cpu" sub="Runs on this computer with Ollama; nothing goes to the cloud.">
            <div className="row wrap">
              {ollama.loading && !o ? <span className="chip"><span className="spinner" /> Checking</span> : <span className={`chip ${o?.reachable ? "ok" : ""}`}><span className={`dot ${o?.reachable ? "ok" : "off"}`} />{o?.reachable ? "Ollama is running" : "Ollama is not running"}</span>}
              <button className="btn sm" onClick={ollama.reload}><Icon name="refresh" size={13} /> Check Again</button>
            </div>
            <div className="row wrap">
              <label className="field" style={{ flex: 1, minWidth: 260 }}>
                <span>Ollama Address (This Computer Only)</span>
                <input type="text" value={url} onChange={(e) => setUrl(e.target.value)} />
              </label>
              <button className="btn" style={{ alignSelf: "flex-end" }} onClick={() => void save({ "ollama.base_url": url }, "Ollama address")} disabled={url === s.ollama_url}>Save</button>
            </div>
            {o && !o.reachable && <p className="muted small" style={{ margin: 0 }}>{o.error}</p>}
            {o?.reachable && (
              <label className="field" style={{ maxWidth: 380 }}>
                <span>Model</span>
                <select value={s.ollama_model ?? ""} onChange={(e) => void save({ "ollama.model": e.target.value }, "Model selection")}>
                  <option value="">Choose a Model…</option>
                  {o.models.map((m) => <option key={m.name} value={m.name}>{m.name}{m.parameter_size ? ` · ${m.parameter_size}` : ""}{m.quantization ? ` · ${m.quantization}` : ""}</option>)}
                </select>
                <span className="faint small">4–8B models, like qwen3:4b, are quickest.</span>
              </label>
            )}
            <ModelDownload status={o} onFinished={onModelReady} />
            <div className="row">
              <Toggle checked={s.ai_briefing} onChange={(v) => void save({ "ai.briefing": String(v) }, "Today's Briefing")} label="Today's Briefing" />
              <span>Today's Briefing <span className="faint small">· the day's top stories</span></span>
            </div>
            <label className="field">
              <span>Relevant to Me</span>
              <textarea rows={4} value={watch} onChange={(e) => setWatch(e.target.value)} placeholder={"Windows 11\nMicrosoft 365\nFortinet\nChrome"} spellCheck={false} aria-describedby="watch-help" />
            </label>
            <div className="row wrap">
              <button className="btn" disabled={watch.trim() === s.watchlist.join("\n")} onClick={() => void save({ "relevance.watchlist": watch }, "Relevant to Me")}>Save List</button>
              <span id="watch-help" className="faint small">One product or vendor per line. Works without Ollama too.</span>
            </div>
          </Section>

          <Section id="remote" title="Remote Access" icon="globe">
            {isWeb() ? <p className="muted small" style={{ margin: 0 }}>Change this from the Steelwire window on the PC running it.</p> : <WebCard />}
          </Section>

          <Section id="privacy" title="Privacy & Data" icon="db">
            <p className="muted small" style={{ margin: 0 }}>Everything stays in a local database. No accounts, telemetry or update checks, and links open only when you click them.</p>
            <dl className="kv small">
              <dt>Database File</dt>
              <dd className="mono selectable">{app.stats?.db_path ?? "…"}</dd>
              <dt>Looked-Up CVEs</dt>
              <dd>{app.stats ? app.stats.cves.toLocaleString() : "…"}</dd>
              <dt>Version</dt>
              <dd>{__APP_VERSION__} · Apache-2.0</dd>
            </dl>
            <div>
              <ConfirmButton
                label="Clear Lookup History"
                confirmLabel="Clear History"
                className="btn danger sm"
                disabled={!app.stats || app.stats.cves === 0}
                dialog={{ title: "Clear Your Lookup History?", body: "This deletes every CVE you looked up and everything Steelwire stored about them. News, settings and saved keys are not affected." }}
                onConfirm={() => void api.clearLookupHistory().then(() => { toast.ok("History cleared"); app.bumpData(); }, (e) => setErr(errMsg(e)))}
              />
            </div>
          </Section>
          </fieldset>
        </div>
      )}
      </div>
      </div>
    </div>
  );
}
