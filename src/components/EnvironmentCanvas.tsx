import { useEffect, useRef, useState } from "react";
import { Environment, type SceneName } from "../ui/environment";
import { subscribeAmbient, kickAmbient } from "../ui/ambient";
import { reducedNow } from "../ui/motion";

const BUSY_EVENT = "steelwire:activity";
const REVEAL_EVENT = "steelwire:reveal";

/** Tell the environment that real work is running (a CVE lookup), so it can speed up its scanning pulse. */
export function signalActivity(busy: boolean) {
  window.dispatchEvent(new CustomEvent(BUSY_EVENT, { detail: busy }));
}

/** Brighten (1) or dim (0) the environment over `seconds`: used by the startup and shutdown sequences. */
export function revealEnvironment(target: number, seconds: number) {
  window.dispatchEvent(new CustomEvent(REVEAL_EVENT, { detail: { target, seconds } }));
}

/** A colour token as 0..1 RGB, read through a probe element styled with it (the theme can change the accent). */
function readColor(probe: HTMLElement | null, fallback: [number, number, number]): [number, number, number] {
  const m = probe ? getComputedStyle(probe).color.match(/[\d.]+/g) : null;
  if (!m || m.length < 3) return fallback;
  return [Number(m[0]) / 255, Number(m[1]) / 255, Number(m[2]) / 255];
}

/**
 * The animated backdrop behind the whole interface. Decorative only (aria-hidden). It draws on the shared
 * ambient clock (src/ui/ambient.ts). If WebGL2 is missing or fails, a static CSS rendition of the scene is shown.
 */
export function EnvironmentCanvas({ scene }: { scene: SceneName }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const probe = useRef<HTMLSpanElement>(null);
  const amberProbe = useRef<HTMLSpanElement>(null);
  const env = useRef<Environment | null>(null);
  const [failed, setFailed] = useState(false);
  const sceneRef = useRef(scene);
  const lastT = useRef(0);
  const redraw = useRef<() => void>(() => {});

  useEffect(() => {
    const el = canvas.current;
    if (!el) return;
    let e: Environment;
    try {
      e = new Environment(el);
    } catch {
      setFailed(true);
      return;
    }
    env.current = e;
    e.setScene(sceneRef.current, true);
    const colors = () => {
      e.accent = readColor(probe.current, [0.18, 0.66, 1.0]);
      e.amber = readColor(amberProbe.current, [0.62, 0.86, 1.0]);
    };
    colors();
    // the scene starts dark; the startup sequence reveals it (and if that never happens, it reveals itself)
    e.setReveal(0, 0);
    const failsafe = window.setTimeout(() => e.setReveal(1, 0.8), 3000);

    const size = () => {
      // full device resolution (capped at 2x): lines, stars and edges stay sharp at any Windows display scaling
      const scale = Math.min(window.devicePixelRatio || 1, 2);
      const w = Math.max(1, Math.round(el.clientWidth * scale));
      const h = Math.max(1, Math.round(el.clientHeight * scale));
      e.pxScale = scale;
      if (el.width !== w || el.height !== h) {
        el.width = w;
        el.height = h;
      }
    };
    // sized once here and again on every resize (the ResizeObserver below), not on every frame: reading the element's
    // size each tick would make the browser recompute the page layout 30 times a second
    size();
    const unsub = subscribeAmbient((t, dt) => {
      lastT.current = t;
      e.render(t, dt);
    });
    const still = () => {
      size();
      e.render(lastT.current, 0);
    };
    const ro = new ResizeObserver(still);
    ro.observe(el);
    // display scaling can change without a resize (moving the window to another monitor, changing Windows scaling)
    let dprQuery: MediaQueryList | null = null;
    const watchDpr = () => {
      dprQuery?.removeEventListener("change", onDpr);
      dprQuery = window.matchMedia(`(resolution: ${window.devicePixelRatio || 1}dppx)`);
      dprQuery.addEventListener("change", onDpr);
    };
    function onDpr() {
      still();
      watchDpr();
    }
    watchDpr();
    const onReveal = (ev: Event) => {
      const d = (ev as CustomEvent<{ target: number; seconds: number }>).detail;
      window.clearTimeout(failsafe);
      e.setReveal(d.target, reducedNow() ? 0 : d.seconds);
      kickAmbient();
      redraw.current();
    };
    window.addEventListener(REVEAL_EVENT, onReveal);
    const onBusy = (ev: Event) => {
      e.setBusy(Boolean((ev as CustomEvent).detail));
      kickAmbient();
    };
    window.addEventListener(BUSY_EVENT, onBusy);
    // colours changed on <html> (an inline style): re-read the accent and redraw
    const mo = new MutationObserver(() => {
      colors();
      still();
    });
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["style"] });
    const onLost = (ev: Event) => {
      ev.preventDefault();
      setFailed(true);
    };
    el.addEventListener("webglcontextlost", onLost);
    redraw.current = still;

    return () => {
      unsub();
      window.clearTimeout(failsafe);
      window.removeEventListener(REVEAL_EVENT, onReveal);
      dprQuery?.removeEventListener("change", onDpr);
      ro.disconnect();
      mo.disconnect();
      window.removeEventListener(BUSY_EVENT, onBusy);
      el.removeEventListener("webglcontextlost", onLost);
      e.dispose();
      env.current = null;
    };
  }, []);

  useEffect(() => {
    sceneRef.current = scene;
    const e = env.current;
    if (!e) return;
    const reduced = reducedNow();
    e.setScene(scene, reduced);
    if (reduced) redraw.current();
  }, [scene]);

  return (
    <div className="env" aria-hidden="true" data-scene={scene}>
      <span ref={probe} className="env-probe" />
      <span ref={amberProbe} className="env-probe amber" />
      {failed ? <div className="env-fallback" /> : <canvas ref={canvas} className="env-canvas" />}
    </div>
  );
}
