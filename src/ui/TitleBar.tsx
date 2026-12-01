import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { api, errMsg } from "../api";
import type { GoExtra, Page } from "../context";
import { readCveInput } from "../lib/cve";
import type { SearchResults } from "../types";
import { Mark, Wordmark } from "./logo";
import { Clock } from "./Clock";
import { Icon, type IconName } from "./icons";
import { moveIndex } from "./status";
import { markMaximized, windowApi } from "./windowChrome";
import { isWeb, webInfo, webQuit } from "../transport";

interface Item { key: string; group: string; icon: IconName; title: string; sub?: string; run: () => void }

const PAGES: { page: Page; label: string; icon: IconName; words: string }[] = [
  { page: "news", label: "News", icon: "news", words: "feed headlines articles cybersecurity unread saved" },
  { page: "cve", label: "CVE Lookup", icon: "shield", words: "cve lookup vulnerability exploited kev nvd epss" },
  { page: "settings", label: "Settings", icon: "settings", words: "preferences ollama motion sources feeds keys remote privacy" },
];

export function buildItems(q: string, r: SearchResults | null, go: (p: Page, extra?: GoExtra) => void): Item[] {
  const needle = q.trim().toLowerCase();
  const items: Item[] = [];
  const cve = readCveInput(q);
  if (cve.valid) items.push({ key: "check", group: "Look It Up", icon: "shield", title: `Look Up ${cve.value}`, sub: "CVE", run: () => go("cve", { query: cve.value }) });
  for (const p of PAGES) {
    if (!needle || p.label.toLowerCase().includes(needle) || p.words.includes(needle)) items.push({ key: `p-${p.page}`, group: "Go To", icon: p.icon, title: p.label, run: () => go(p.page) });
  }
  if (r) {
    r.entities.slice(0, 6).forEach((e) => items.push({ key: `e-${e.id}`, group: "Your Lookups", icon: "shield", title: e.value, sub: "CVE", run: () => go("cve", { entity: e.id }) }));
    r.articles.slice(0, 5).forEach((a) => items.push({ key: `a-${a.article_id}`, group: "News", icon: "news", title: a.title, sub: a.source_name, run: () => go("news", { query: a.title }) }));
  }
  return items;
}

const NARROW = "(max-width: 900px)";
const narrowQuery = () => (typeof window !== "undefined" && typeof window.matchMedia === "function" ? window.matchMedia(NARROW) : null);
/** Is this a phone-width screen? (The search field is shorter there, so its hint is too.) */
function useNarrow(): boolean {
  return useSyncExternalStore(
    (cb) => {
      const q = narrowQuery();
      q?.addEventListener("change", cb);
      return () => q?.removeEventListener("change", cb);
    },
    () => narrowQuery()?.matches ?? false,
  );
}

function GlobalSearch({ go, dataVersion }: { go: (p: Page, extra?: GoExtra) => void; dataVersion: number }) {
  const [q, setQ] = useState("");
  const [open, setOpen] = useState(false);
  const [res, setRes] = useState<SearchResults | null>(null);
  const [loading, setLoading] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [sel, setSel] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const narrow = useNarrow();

  // Ctrl+K focuses the field from anywhere.
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        input.current?.focus();
        input.current?.select();
        setOpen(true);
      }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);

  useEffect(() => {
    const h = (e: MouseEvent) => box.current && !box.current.contains(e.target as Node) && setOpen(false);
    document.addEventListener("mousedown", h);
    return () => document.removeEventListener("mousedown", h);
  }, []);

  // real, debounced search against the local database
  useEffect(() => {
    const term = q.trim();
    setErr(null);
    if (!term) {
      setRes(null);
      setLoading(false);
      return;
    }
    setLoading(true);
    let live = true;
    const t = setTimeout(() => {
      api.search(term).then(
        (r) => live && (setRes(r), setLoading(false)),
        (e) => live && (setErr(errMsg(e)), setLoading(false)),
      );
    }, 180);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [q, dataVersion]);

  const items = buildItems(q, res, go);
  useEffect(() => setSel(0), [q, res]);

  const close = useCallback(() => {
    setOpen(false);
    input.current?.blur();
  }, []);
  const choose = (it: Item) => {
    it.run();
    setQ("");
    close();
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Home" || e.key === "End") {
      e.preventDefault();
      setOpen(true);
      setSel((s) => moveIndex(s, e.key as "ArrowDown", items.length));
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (items[sel]) choose(items[sel]);
      else if (q.trim()) {
        go("news", { query: q.trim() });
        close();
      }
    } else if (e.key === "Escape") {
      e.preventDefault();
      if (q) setQ("");
      else close();
    }
  };

  let lastGroup = "";
  return (
    <div className="gsearch" ref={box} onBlur={(e) => { if (!box.current?.contains(e.relatedTarget as Node | null)) setOpen(false); }}>
      <div className="gsearch-field">
        <Icon name="search" />
        <input
          ref={input}
          type="text"
          role="combobox"
          aria-expanded={open}
          aria-controls="gsearch-list"
          aria-activedescendant={open && items[sel] ? `gs-${items[sel].key}` : undefined}
          aria-label="Search everything (Ctrl+K)"
          placeholder={narrow ? "Search…" : "Search news or a CVE…"}
          value={q}
          onChange={(e) => { setQ(e.target.value); setOpen(true); }}
          onFocus={() => setOpen(true)}
          onKeyDown={onKey}
          autoComplete="off"
          spellCheck={false}
        />
        {loading ? <span className="spinner" aria-label="Searching" /> : <span className="kbd" aria-hidden="true">Ctrl K</span>}
        <button type="button" className="gs-go" aria-label="Search" onClick={() => { if (q.trim()) { go("news", { query: q.trim() }); close(); } else input.current?.focus(); }}><Icon name="arrowright" /></button>
      </div>
      {open && (
        <div className="menu" id="gsearch-list" role="listbox" aria-label="Search results">
          {items.map((it) => {
            const head = it.group !== lastGroup ? ((lastGroup = it.group), <div className="menu-label" key={`h-${it.group}`}>{it.group}</div>) : null;
            const idx = items.indexOf(it);
            return (
              <div key={it.key}>
                {head}
                <button id={`gs-${it.key}`} role="option" aria-selected={idx === sel} className="menu-item" onMouseEnter={() => setSel(idx)} onClick={() => choose(it)} tabIndex={-1}>
                  <Icon name={it.icon} />
                  <span style={{ flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }} className={it.group === "Your Lookups" ? "value" : ""}>{it.title}</span>
                  {it.sub && <span className="faint small">{it.sub}</span>}
                </button>
              </div>
            );
          })}
          {q.trim() && !loading && !err && res && items.every((i) => i.group === "Go To" || i.group === "Look It Up") && <div className="menu-label" role="status">No local matches for “{q.trim()}”</div>}
          {err && <div className="menu-label" role="alert" style={{ color: "var(--danger-text)" }}>Search failed: {err}</div>}
          {q.trim() && (
            <button className="menu-item" tabIndex={-1} onClick={() => { go("news", { query: q.trim() }); close(); }}>
              <Icon name="enter" /> Search the news for “{q.trim()}”
            </button>
          )}
        </div>
      )}
    </div>
  );
}

/** In the browser there is no window to control. When Steelwire runs without its own window (--web), offer a way to stop it. */
function WebControls() {
  const [headless, setHeadless] = useState(false);
  const [stopped, setStopped] = useState(false);
  useEffect(() => {
    void webInfo().then((i) => setHeadless(i.headless), () => {});
  }, []);
  if (!headless) return null;
  return (
    <div className="win-controls web-exit">
      <button className="btn sm" disabled={stopped} onClick={() => { setStopped(true); void webQuit(); }} title="Stops Steelwire. The web interface goes away until you start it again.">
        <Icon name="close" size={14} /> {stopped ? "Stopped" : "Exit Steelwire"}
      </button>
    </div>
  );
}

export function WindowControls() {
  if (isWeb()) return <WebControls />;
  return <DesktopControls />;
}

function DesktopControls() {
  const [full, setFull] = useState(false);
  useEffect(() => {
    let un: (() => void) | undefined;
    const sync = () => void Promise.all([windowApi.isFullscreen(), windowApi.isMaximized()]).then(([f, m]) => { setFull(f); markMaximized(f || m); }).catch(() => {});
    sync();
    void windowApi.onResized(sync).then((f) => (un = f));
    return () => un?.();
  }, []);
  return (
    <div className="win-controls">
      <button className="win-btn" onClick={() => void windowApi.minimize()} aria-label="Minimize"><Icon name="min" /></button>
      <button className="win-btn" onClick={() => void windowApi.toggleFullscreen()} aria-label={full ? "Exit full screen (F11)" : "Enter full screen (F11)"} title={full ? "Exit full screen (F11)" : "Enter full screen (F11)"}><Icon name={full ? "restore" : "max"} /></button>
      <button className="win-btn close" onClick={() => void windowApi.close()} aria-label="Close"><Icon name="close" /></button>
    </div>
  );
}

const WORKSPACES: { page: Page; label: string; icon: IconName }[] = [
  { page: "news", label: "News", icon: "news" },
  { page: "cve", label: "CVE Lookup", icon: "shield" },
  { page: "settings", label: "Settings", icon: "settings" },
];

/**
 * The workspace switcher: three gel segments in a recessed track on the casing. The lit segment is one gel pill that
 * slides between them with a transform (compositor-only). News carries the unread count.
 */
function WorkspaceNav({ current, unread, go }: { current: Page; unread: number; go: (p: Page, extra?: GoExtra) => void }) {
  const index = Math.max(0, WORKSPACES.findIndex((w) => w.page === current));
  return (
    <nav className="ws-nav" aria-label="Workspaces" id="main-nav">
      <span className="ws-pill" style={{ transform: `translateX(${index * 100}%)` }} aria-hidden="true" />
      {WORKSPACES.map((w) => (
        <button key={w.page} className="nav-item" data-page={w.page} aria-current={current === w.page ? "page" : undefined} onClick={() => go(w.page)} title={w.label}>
          <Icon name={w.icon} />
          <span className="label">{w.label}</span>
          {w.page === "news" && unread > 0 && <span className="count" aria-label={`${unread} unread`}>{unread > 999 ? "999+" : unread}</span>}
        </button>
      ))}
    </nav>
  );
}

/**
 * The phone's workspace switcher: a tab bar along the bottom of the casing, in thumb reach, with an icon and a label
 * for each workspace and the unread count on News. Hidden on wider screens, where the deck's switcher is used.
 */
export function TabBar({ current, unread, go }: { current: Page; unread: number; go: (p: Page, extra?: GoExtra) => void }) {
  return (
    <nav className="tabbar" aria-label="Workspaces">
      {WORKSPACES.map((w) => (
        <button key={w.page} className="tab" data-page={w.page} aria-current={current === w.page ? "page" : undefined} onClick={() => go(w.page)}>
          <span className="tab-icon">
            <Icon name={w.icon} size={21} />
            {w.page === "news" && unread > 0 && <span className="tab-badge" aria-hidden="true">{unread > 99 ? "99+" : unread}</span>}
          </span>
          <span className="tab-label">{w.label}</span>
          {w.page === "news" && unread > 0 && <span className="sr-only">, {unread} unread</span>}
        </button>
      ))}
    </nav>
  );
}

/**
 * The deck: the top of Steelwire's casing. Brand, the workspace switcher, search, the live LCD clock and the window
 * controls. Status lives in the strip below the display, only when there is something to say.
 */
export function TitleBar({ go, dataVersion, current, unread }: { go: (p: Page, extra?: GoExtra) => void; dataVersion: number; current: Page; unread: number }) {
  return (
    <header className="titlebar deck">
      <div className="brand">
        <Mark size={68} wide animated />
        <div className="wm">
          <Wordmark />
        </div>
      </div>
      <WorkspaceNav current={current} unread={unread} go={go} />
      <div className="tb-center">
        <GlobalSearch go={go} dataVersion={dataVersion} />
      </div>
      <Clock />
      <div className="tb-right">
        <WindowControls />
      </div>
    </header>
  );
}
