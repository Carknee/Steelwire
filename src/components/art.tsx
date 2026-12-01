// Original illustrations and indicators, drawn as SVG so they stay crisp, themeable (they use the accent custom
// property) and editable. Motion is CSS (styles/assets.css), so the reduced-motion setting stops it.
import { IRIS, markSmall } from "../brand/mark.mjs";
import { Mark } from "../ui/logo";

/** The iris's disc in the square 160 box, as a share of the box, for the light that sweeps the glass. */
const DISC = { left: `${((IRIS.cx - IRIS.r) / 1.6).toFixed(2)}%`, top: `${((IRIS.cy - IRIS.r) / 1.6).toFixed(2)}%`, width: `${((2 * IRIS.r) / 1.6).toFixed(2)}%`, height: `${((2 * IRIS.r) / 1.6).toFixed(2)}%` };

/**
 * The lookup scanner, built from the eye: the iris looks from side to side while a band of light sweeps the glass
 * and signal ripples spread beneath it as the sources are asked. `target` is the CVE being looked up.
 *
 * Built for smoothness under load: the iris moves and the light sweeps with CSS transforms and opacity only (no SVG
 * repaint), so the compositor keeps it fluid while the main thread renders the incoming results.
 */
export function Scanner({ target, size = 200 }: { target?: string; size?: number }) {
  return (
    <div className="scanner" role="img" aria-label={target ? `Scanning ${target}` : "Scanning"}>
      <div className="scan-stage" style={{ width: size, height: size }}>
        <div className="scan-layer scan-halo" />
        <div className="scan-ripple" />
        <div className="scan-ripple scan-ripple-2" />
        <Mark size={size} className="scan-mark" label="" />
        <div className="scan-beam-clip" style={DISC}>
          <div className="scan-beam" />
        </div>
      </div>
      {target && <div className="scanner-target mono">{target}</div>}
    </div>
  );
}

/** Empty-state illustration: the eye, small and quiet, over its own soft reflection. */
export function EmptyEye({ className = "" }: { className?: string }) {
  return (
    <svg className={`empty-eye ${className}`} viewBox="0 0 240 168" aria-hidden="true">
      <ellipse cx="120" cy="140" rx="54" ry="7" style={{ fill: "var(--accent)" }} opacity="0.14" />
      <svg x="64" y="20" width="112" height="112" viewBox="0 0 160 160" dangerouslySetInnerHTML={{ __html: markSmall({ id: "empty", accent: "var(--accent)", glow: "var(--accent-hi)", themed: true }) }} />
    </svg>
  );
}

/** Six topic glyphs for the news topics, one visual family with the icon set (24px grid, 1.6px lines). */
export function TopicGlyph({ topic }: { topic: string }) {
  const t = topic.toLowerCase();
  const p = t.includes("vuln")
    ? <><path d="M12 3.5 5 6.2v5.4c0 4.3 2.8 7.5 7 8.9 4.2-1.4 7-4.6 7-8.9V6.2z" /><path d="M12 9v4.2M12 16v.1" /></>
    : t.includes("threat")
      ? <><circle cx="12" cy="12" r="8" /><circle cx="12" cy="12" r="4" /><path d="M12 2.5v4M12 17.5v4M2.5 12h4M17.5 12h4" /></>
      : t.includes("malware")
        ? <><circle cx="12" cy="12.5" r="4.5" /><path d="M12 8V4.5M8.6 9.4 6 7M15.4 9.4 18 7M7.5 13H4M16.5 13H20M8.8 16.2 6.5 19M15.2 16.2 17.5 19" /></>
        : t.includes("breach")
          ? <><rect x="5" y="10.5" width="14" height="9.5" rx="1.5" /><path d="M8.5 10.5V7.5a3.5 3.5 0 0 1 6.6-1.6" /><path d="M12 14v2.5" /></>
          : t.includes("research")
            ? <><circle cx="10.5" cy="10.5" r="5.5" /><path d="m14.6 14.6 5 5M8 10.5h5M10.5 8v5" /></>
            : <><path d="M5 19V9l7-4.5L19 9v10" /><path d="M9 19v-5h6v5M3.5 19h17" /></>;
  return (
    <svg className="topic-glyph" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {p}
    </svg>
  );
}
