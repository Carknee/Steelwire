import { useEffect, useId, useMemo, useRef, type CSSProperties, type Ref } from "react";
import { IRIS, MARK_BOX, MERIDIAN_STEP, irisPaths, markIris, markLidLower, markLidUpper, markMono, markSmall } from "../brand/mark.mjs";
import { subscribeAmbient } from "./ambient";

export type MarkVariant = "full" | "small" | "mono";

const ACCENT = "var(--accent)";
const GLOW = "var(--accent-hi)";
/** One turn of the header's iris globe takes this long (seconds). */
const TURN_S = 48;
/** The turning meridians, cached by angle (whole-degree steps over one meridian spacing, after which they repeat). */
const turns = new Map<number, string>();
function turned(step: number) {
  let d = turns.get(step);
  if (d === undefined) {
    d = irisPaths({ spin: step }).meridians;
    turns.set(step, d);
  }
  return d;
}

/**
 * The STEELWIRE mark ("Globe eye": a hooded eye of polished steel whose iris is a glass globe, the lower lid whipping
 * into a trail of light), rendered from the single brand source (src/brand/mark.mjs) that also produces the application
 * icon. `full` for large placements, `small` below about 48 px, `mono` for one-colour use (currentColor). `wide` crops
 * to the mark's own box (the eye, about 2:1) for the header; otherwise the mark sits in a square.
 *
 * The full mark is three layers — the iris, the upper lid, the lower lid — so startup, shutdown and the scanner can
 * open, close and move the eye with transforms alone. `--gx`/`--gy` give the iris's centre as a transform origin. When
 * `animated`, the iris's globe turns slowly on the shared ambient clock: only the meridians' path data changes, a few
 * times a second, from a cache of 30 precomputed angles. The clock stops while the window is hidden and when motion is
 * reduced.
 */
export function Mark({ size = 32, variant = "full", animated = false, className = "", label = "Steelwire", wide = false }: { size?: number; variant?: MarkVariant; animated?: boolean; className?: string; label?: string; wide?: boolean }) {
  const id = "m" + useId().replace(/[^a-zA-Z0-9]/g, "");
  const b = wide ? MARK_BOX : { x: 0, y: 0, w: 160, h: 160 };
  const box = `${b.x} ${b.y} ${b.w} ${b.h}`;
  const w = size, h = Math.round((size * b.h) / b.w);
  const layers = useMemo(
    () =>
      variant === "full"
        ? { iris: markIris({ id: `${id}i`, accent: ACCENT, glow: GLOW, themed: true }), upper: markLidUpper({ id: `${id}u` }), lower: markLidLower({ id: `${id}l`, accent: ACCENT, glow: GLOW }) }
        : null,
    [variant, id],
  );
  const flat = useMemo(() => (variant === "small" ? markSmall({ id, accent: ACCENT, glow: GLOW, themed: true }) : variant === "mono" ? markMono() : ""), [variant, id]);
  const iris = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const el = iris.current;
    if (!animated || !el) return;
    const meridians = el.querySelector<SVGPathElement>(".mark-meridians");
    if (!meridians) return;
    let last = -1;
    return subscribeAmbient((t) => {
      const step = Math.floor((t * 360) / TURN_S) % MERIDIAN_STEP; // 7.5 changes a second; a degree moves a line under half a pixel
      if (step === last) return;
      last = step;
      meridians.setAttribute("d", turned(step));
    });
  }, [animated]);
  if (!layers) {
    return <svg className={`mark mark-${variant} ${className}`} width={w} height={h} viewBox={box} role="img" aria-label={label} dangerouslySetInnerHTML={{ __html: flat }} />;
  }
  const origin = { "--gx": `${(((IRIS.cx - b.x) / b.w) * 100).toFixed(2)}%`, "--gy": `${(((IRIS.cy - b.y) / b.h) * 100).toFixed(2)}%`, width: w, height: h } as CSSProperties;
  const layer = (cls: string, html: string, ref?: Ref<HTMLSpanElement>) => (
    <span className={`mark-layer ${cls}`} ref={ref}>
      <svg viewBox={box} width={w} height={h} aria-hidden="true" dangerouslySetInnerHTML={{ __html: html }} />
    </span>
  );
  return (
    <span className={`mark mark-full ${className}`} style={origin} role="img" aria-label={label}>
      {layer("mark-iris", layers.iris, iris)}
      {layer("mark-lid-up", layers.upper)}
      {layer("mark-lid-low", layers.lower)}
    </span>
  );
}

export function Wordmark({ className = "" }: { className?: string }) {
  return (
    <span className={`wordmark-stack ${className}`}>
      <span className="wordmark chrome-text">STEELWIRE</span>
    </span>
  );
}
