import { memo, useCallback, useEffect, useMemo, useRef, useState, type ComponentType } from "react";
import { hasTauri, listen } from "./transport";
import { api } from "./api";
import { Ctx, type AppCtx, type GoExtra, type Page, type Route } from "./context";
import { EnvironmentCanvas } from "./components/EnvironmentCanvas";
import { SHUTDOWN_MS, ShutdownSequence, StartupSequence } from "./components/Lifecycle";
import { MOTION } from "./ui/motionTokens";
import News from "./pages/News";
import CveLookup from "./pages/CveLookup";
import SettingsPage from "./pages/Settings";
import { TabBar, TitleBar } from "./ui/TitleBar";
import { StatusBar } from "./ui/StatusBar";
import { useLoad } from "./lib/hooks";
import { ToastProvider, useToast } from "./ui/toast";
import { useSystemStatus } from "./ui/useSystemStatus";
import { installCloseHandshake, installWindowDrag, windowApi } from "./ui/windowChrome";

/** Workspace order, left to right: moving to a later one slides in from the right, an earlier one from the left. */
const ORDER: Record<Page, number> = { news: 0, cve: 1, settings: 2 };
/** How long the outgoing workspace stays visible while it exits (matches --dur-fast). */
const EXIT_MS = MOTION.fast;

const PAGES: Record<Page, ComponentType> = {
  news: News,
  cve: CveLookup,
  settings: SettingsPage,
};

/**
 * One workspace in its own host. Memoized: it renders again only when its own context changes, not whenever anything
 * in the window does (refresh progress, the startup sequence ending, a page transition elsewhere).
 */
const PageHost = memo(function PageHost({ page, ctx, leaving }: { page: Page; ctx: AppCtx; leaving: boolean }) {
  const P = PAGES[page];
  return (
    <div className="page-host" data-active={ctx.active} data-leaving={leaving} inert={!ctx.active}>
      <Ctx.Provider value={ctx}>
        <P />
      </Ctx.Provider>
    </div>
  );
});

function Shell() {
  const toast = useToast();
  const [current, setCurrent] = useState<Page>("news");
  const [routes, setRoutes] = useState<Partial<Record<Page, Route>>>({});
  const [visited, setVisited] = useState<Set<Page>>(() => new Set<Page>(["news"]));
  const [dataVersion, setDataVersion] = useState(0);
  const [refreshing, setRefreshing] = useState<{ done: number; total: number } | null>(null);
  const inputs = useSystemStatus(dataVersion, refreshing);
  const statsLoad = useLoad(() => api.dashboardStats(), [dataVersion]);
  const stats = statsLoad.data;

  const bumpData = useCallback(() => setDataVersion((v) => v + 1), []);
  const nonce = useRef(0);
  // workspace transition: the page that is leaving, the direction of travel, and a counter that restarts the light pass
  const [leaving, setLeaving] = useState<Page | null>(null);
  const [dir, setDir] = useState<"fwd" | "back">("fwd");
  const [switches, setSwitches] = useState(0);
  const leaveTimer = useRef(0);
  const currentRef = useRef<Page>("news");
  const navigate = useCallback((r: Route) => {
    const next = { ...r, nonce: ++nonce.current };
    setRoutes((prev) => ({ ...prev, [r.page]: next }));
    const from = currentRef.current;
    if (r.page !== from) {
      // rapid navigation: the previous exit ends at once; only the page being left now animates out
      window.clearTimeout(leaveTimer.current);
      setLeaving(from);
      setDir(ORDER[r.page] > ORDER[from] ? "fwd" : "back");
      setSwitches((n) => n + 1);
      leaveTimer.current = window.setTimeout(() => setLeaving(null), EXIT_MS);
      currentRef.current = r.page;
    }
    setCurrent(r.page);
    setVisited((v) => (v.has(r.page) ? v : new Set(v).add(r.page)));
  }, []);
  useEffect(() => () => window.clearTimeout(leaveTimer.current), []);
  /** Menu navigation: a page keeps what it was showing (its filters, the last result); only an explicit request carries a value. */
  const goTo = useCallback((p: Page, extra?: GoExtra) => navigate(extra ? { page: p, ...extra } : { page: p, kind: routes[p]?.kind }), [navigate, routes]);

  // backend events: real refresh progress and completion
  useEffect(() => {
    const subs = [
      listen<number>("news-updated", (e) => {
        bumpData();
        if (typeof e.payload === "number" && e.payload > 0) toast.info(`${e.payload} new article${e.payload === 1 ? "" : "s"}`, "Added to the news feed.");
      }),
      // the background briefing or Relevant to Me check finished: reload what shows them
      listen("assist-updated", () => bumpData()),
      listen<{ done: number; total: number; running: boolean }>("news-progress", (e) => setRefreshing(e.payload.running ? { done: e.payload.done, total: e.payload.total } : null)),
    ];
    return () => subs.forEach((p) => void p.then((f) => f()).catch(() => {}));
  }, [bumpData, toast]);

  // ---- window lifecycle: reliable close handshake; the closing sequence is capped by watchdogs (windowChrome.ts, lib.rs) ----
  const [closing, setClosing] = useState(false);
  const [booting, setBooting] = useState(true);
  useEffect(() => {
    if (!hasTauri()) return; // in a browser F11 is the browser's own full screen
    const h = (e: KeyboardEvent) => {
      if (e.key === "F11") {
        e.preventDefault();
        void windowApi.toggleFullscreen();
      }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);
  const chassis = useRef<HTMLDivElement>(null);
  useEffect(() => (chassis.current ? installWindowDrag(chassis.current) : undefined), []);
  useEffect(() => {
    let un = () => {};
    void installCloseHandshake({
      playExit: async () => {
        setClosing(true);
        await new Promise<void>((r) => setTimeout(r, SHUTDOWN_MS));
      },
    }).then((f) => (un = f));
    return () => un();
  }, []);

  // the unread count on the News tab comes with the shared aggregates, no extra request
  const unread = stats?.unread_articles ?? 0;
  // A hidden page sees the data version it last showed: its lists don't reload behind the scenes after every change,
  // and catch up once, together, when it is shown again.
  const seen = useRef<Partial<Record<Page, number>>>({});
  const versionFor = (p: Page) => {
    if (current === p || seen.current[p] === undefined) seen.current[p] = dataVersion;
    return seen.current[p]!;
  };
  const vNews = versionFor("news");
  const vCve = versionFor("cve");
  const vSettings = versionFor("settings");
  const ctxNews = useMemo<AppCtx>(() => ({ navigate, bumpData, refreshing, dataVersion: vNews, stats, status: inputs, route: routes.news ?? { page: "news" }, active: current === "news" }), [navigate, bumpData, refreshing, vNews, stats, inputs, routes.news, current]);
  const ctxCve = useMemo<AppCtx>(() => ({ navigate, bumpData, refreshing, dataVersion: vCve, stats, status: inputs, route: routes.cve ?? { page: "cve" }, active: current === "cve" }), [navigate, bumpData, refreshing, vCve, stats, inputs, routes.cve, current]);
  const ctxSettings = useMemo<AppCtx>(() => ({ navigate, bumpData, refreshing, dataVersion: vSettings, stats, status: inputs, route: routes.settings ?? { page: "settings" }, active: current === "settings" }), [navigate, bumpData, refreshing, vSettings, stats, inputs, routes.settings, current]);
  const ctxs: Record<Page, AppCtx> = { news: ctxNews, cve: ctxCve, settings: ctxSettings };

  return (
    <>
      <a className="skip-link" href="#main-content">Skip to content</a>
      <div className={"chassis" + (closing ? " closing" : "")} ref={chassis}>
        <div className="chassis-inner shell" data-scene={current} data-boot={booting || undefined} data-closing={closing || undefined}>
          <TitleBar go={goTo} dataVersion={dataVersion} current={current} unread={unread} />
          {/* the display: the dark screen set into the casing. The environment, the pages and the startup and shutdown
              sequences live inside it, so the casing stays put while the screen powers on and off. */}
          <div className="body display">
            <EnvironmentCanvas scene={current} />
            <main className="main" id="main-content" tabIndex={-1} data-dir={dir}>
              {switches > 0 && <div key={switches} className="ws-sweep" aria-hidden="true" />}
              {inputs.db?.ok === false && (
                <div className="boot-error" role="alert">
                  <h1>Steelwire Could Not Open Its Database</h1>
                  <p className="muted">{inputs.db.error}</p>
                  <p className="faint small">Nothing was changed. If another copy of Steelwire is running, close it, then try again.</p>
                  <button className="btn primary" onClick={() => window.location.reload()}>Try Again</button>
                </div>
              )}
              {inputs.db?.ok !== false && (Object.keys(PAGES) as Page[]).map((p) => visited.has(p) && <PageHost key={p} page={p} ctx={ctxs[p]} leaving={leaving === p && current !== p} />)}
            </main>
            <StartupSequence onDone={() => setBooting(false)} />
            {closing && <ShutdownSequence />}
          </div>
          <StatusBar inputs={inputs} lastRefresh={stats?.last_news_refresh ?? null} go={goTo} />
          <TabBar current={current} unread={unread} go={goTo} />
          {/* the black dip: startup, full screen and shutdown pass through black (styles/shell.css) */}
          <div className="dip" aria-hidden="true" />
        </div>
      </div>
    </>
  );
}

export default function App() {
  return (
    <ToastProvider>
      <Shell />
    </ToastProvider>
  );
}
