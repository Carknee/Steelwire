/**
 * The ambient clock: one 30 fps heartbeat for every piece of decorative motion in Steelwire (the WebGL environment, the
 * emblem's rings and glints, the light passing over the chrome).
 *
 * Why not CSS animations: a continuous CSS animation makes the browser redraw at the display's refresh rate (240 Hz on
 * fast monitors) for as long as it runs, and many of these effects repaint. Measured in the real app, ten such loops
 * cost more than a full CPU core; the same motion on this shared 30 fps clock costs a few percent. CSS animations remain
 * for short-lived states only (page transitions, the scanner, spinners).
 *
 * The clock stops completely while the window is hidden and when motion is reduced (subscribers then get one still
 * frame with dt = 0), and slows to 20 fps when the window is not focused. Ticks are locked to whole display refreshes
 * and stamped with the frame's own timestamp, so the spacing between them is identical on 60, 144, 165 or 240 Hz
 * screens (a fixed 33 ms timer would alternate between 4 and 5 refreshes at 144 Hz and judder).
 */
import { frameBudget } from "./environment";
import { osPrefersReduced, readPref, resolveReduced } from "./motion";

export type AmbientFn = (t: number, dt: number) => void;

const subs = new Set<AmbientFn>();
const start = typeof performance !== "undefined" ? performance.now() : 0;
let raf = 0;
let running = false;
let focused = typeof document !== "undefined" ? document.hasFocus() : true;
let wired = false;
// frame pacing: ticks land on whole display refreshes, so the spacing between ticks is always identical
let vsync = 1000 / 60; // measured display refresh interval (ms), smoothed
let lastFrame = 0;
let lastTick = 0;
let count = 0;

const reduced = () => resolveReduced(readPref(), osPrefersReduced());
const budget = () => frameBudget({ hidden: typeof document !== "undefined" && document.hidden, focused, reduced: reduced() });

/** Pure: how many display refreshes to wait between ticks for a target frame budget (30 fps on 60/144/165/240 Hz → 2/5/6/8). */
export function refreshesPerTick(budgetMs: number, vsyncMs: number): number {
  return Math.max(1, Math.round(budgetMs / Math.max(1, vsyncMs)));
}

function emit(ts: number, dt: number) {
  const t = (ts - start) / 1000;
  for (const fn of subs) {
    try {
      fn(t, dt);
    } catch {
      /* one broken effect must not stop the others */
    }
  }
}

function frame(ts: number) {
  raf = 0;
  const b = budget();
  if (b === null || subs.size === 0) {
    running = false;
    lastFrame = lastTick = 0;
    if (b === null && !document.hidden) emit(performance.now(), 0);
    return;
  }
  if (lastFrame) {
    const d = ts - lastFrame;
    if (d > 2 && d < 60) vsync += (d - vsync) * 0.1;
  }
  lastFrame = ts;
  // the rAF callback itself is nearly free; only every Nth refresh does any work
  if (++count >= refreshesPerTick(b, vsync)) {
    count = 0;
    const dt = lastTick ? Math.min(0.1, (ts - lastTick) / 1000) : 0;
    lastTick = ts;
    emit(ts, dt);
  }
  raf = requestAnimationFrame(frame);
}

/** Start, stop or redraw after something changed (visibility, focus, the motion setting). */
export function kickAmbient() {
  if (typeof window === "undefined") return;
  const b = budget();
  if (b === null) {
    if (raf) cancelAnimationFrame(raf);
    raf = 0;
    running = false;
    lastFrame = lastTick = 0;
    if (!document.hidden) emit(performance.now(), 0);
    return;
  }
  if (!running && subs.size > 0) {
    running = true;
    count = 0;
    raf = requestAnimationFrame(frame);
  }
}

function wire() {
  if (wired || typeof window === "undefined") return;
  wired = true;
  document.addEventListener("visibilitychange", kickAmbient);
  window.addEventListener("focus", () => { focused = true; kickAmbient(); });
  window.addEventListener("blur", () => { focused = false; });
  window.matchMedia?.("(prefers-reduced-motion: reduce)").addEventListener?.("change", kickAmbient);
  new MutationObserver(kickAmbient).observe(document.documentElement, { attributes: true, attributeFilter: ["data-motion"] });
}

/** Run `fn` on every ambient frame (and once immediately). Returns the unsubscribe function. */
export function subscribeAmbient(fn: AmbientFn): () => void {
  wire();
  subs.add(fn);
  fn((performance.now() - start) / 1000, 0);
  kickAmbient();
  return () => {
    subs.delete(fn);
  };
}

/** Pure helpers for effects: a value 0..1 repeating every `period` seconds, and a sweep that idles then crosses once. */
export const cycle = (t: number, period: number, offset = 0) => (((t + offset) % period) + period) % period / period;
export function sweep(t: number, period: number, from = 0.7, to = 0.9): number {
  const p = cycle(t, period);
  if (p < from) return 0;
  if (p > to) return 1;
  const k = (p - from) / (to - from);
  return k * k * (3 - 2 * k);
}
