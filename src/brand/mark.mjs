// STEELWIRE brand mark — the single source of truth for the logo, used by the app (src/ui/logo.tsx) and by the asset
// generator (scripts/gen-brand.mjs: standalone SVGs, the web page icon and every application-icon size).
//
// "Globe eye": a hooded predator's eye cut from polished steel. The upper lid is a heavy blade, nearly flat over the
// eye, sharp at the inner corner and flicking up at the outer; the lower lid runs past the outer corner and whips up
// into a trail of light (the wire carrying the signal). The iris is a glass globe whose centre line burns brightest,
// so it reads as a slit pupil; the upper lid hoods it and casts a shadow onto it. Watching the whole world, in steel.
//
// Three layers — the iris, the upper lid, the lower lid — so startup, shutdown and the scanner can open, close and move
// the eye with transforms alone. The iris's globe can turn (the header's mark turns slowly): only its meridians move.
//
// Pure functions returning SVG markup for viewBox "0 0 160 160". No dependencies, no DOM.

/**
 * The Onyx colour system (mirrored by the tokens in src/styles/tokens.css; a test keeps them equal).
 * Casing: graphite, shade, casing ink. Display: night. Light: aqua, aqua glow, aqua deep. Metal: chrome.
 * Accent: crimson (power and destructive controls).
 */
export const PALETTE = {
  graphite: "#2A303A", // the casing: the window's brushed body
  shade: "#1A1F27", // the casing's shadowed curve, recessed tracks
  caseInk: "#E4E9EF", // text and glyphs printed on the casing
  night: "#060A12", // the display: where content lives
  aqua: "#2EA8FF", // the light: interaction, selection, the eye's whip of light, the environment's ribbons
  glow: "#9EDCFF", // aqua at full brightness: highlights, focus
  deep: "#0B5FA8", // aqua in shadow: gel depth, pressed states
  chrome: "#B9C3D0", // metal: bezels, knobs
  crimson: "#E0414B", // the close button and destructive actions only
};

/**
 * The light as the app wears it: aqua muted to a steel blue (the tokens' --sat), for the icon files, which can't read
 * CSS. Keep in step with --sat in src/styles/tokens.css (a test checks they agree).
 */
export const ICON_LIGHT = { accent: "#7C9BB1", glow: "#C2D2DB" };

/** The iris (the globe) in the 160 grid. */
export const IRIS = { cx: 84, cy: 82, r: 27 };
/** The mark's own box in the 160 grid (both lids and the whip), for placements that crop to it, such as the header. */
export const MARK_BOX = { x: 4, y: 40, w: 156, h: 80 };
/** The tip of the lower lid's whip of light, where startup's flare catches. */
export const WHIP_TIP = { x: 159, y: 46 };
/** Degrees between meridians on the full iris: the globe looks the same after it turns this far. */
export const MERIDIAN_STEP = 30;

const D = Math.PI / 180;
const f = (n) => (Math.round(n * 10) / 10).toString();

// detail per level: 0 full (above 48 px), 1 small (24-48 px), 2 micro (20 px and below)
const LEVELS = [
  { t: 0, r: 27, line: 1.1, ring: 2, step: 30, parallels: true, core: true, shadow: true, edge: 0.9 },
  { t: 1.8, r: 28, line: 2.3, ring: 3, step: 60, parallels: false, core: false, shadow: true, edge: 1.4 },
  { t: 3, r: 29, line: 3.4, ring: 4, step: 0, parallels: false, core: false, shadow: false, edge: 0 },
];

/** The lids' outlines at a level (thicker lids for small sizes). */
function lidPaths(level = 0) {
  const t = LEVELS[level].t;
  return {
    // a heavy, low blade, nearly flat over the eye; sharp at the inner corner, flicking up at the outer
    upper: `M6 94C36 ${f(60 - t)} 98 ${f(44 - t)} 158 ${f(58 - t)}C151 61.5 146 ${f(64 + t * 0.4)} 140 ${f(66 + t * 0.6)}C108 ${f(60 + t)} 52 ${f(66 + t)} 6 94Z`,
    // the top edge of the blade, where the light catches the steel
    edge: `M7 93.4C36 ${f(60 - t)} 98 ${f(44 - t)} 157 ${f(58 - t)}`,
    // curves up under the eye and runs past the outer corner into a whip of light
    lower: `M6 94C42 ${f(122 + t)} 102 ${f(122 + t)} 138 ${f(92 + t * 0.6)}C146 84 153 72 159 ${f(46 - t * 0.5)}C154 68 147 ${f(80 - t * 0.4)} 136 ${f(88 - t * 0.6)}C102 ${f(113 - t)} 44 ${f(114 - t)} 6 94Z`,
    // the eye's opening between the lids: the iris shows only here
    opening: `M6 94C52 ${f(66 + t)} 108 ${f(60 + t)} 140 ${f(66 + t * 0.6)}L136 ${f(88 - t * 0.6)}C102 ${f(113 - t)} 44 ${f(114 - t)} 6 94Z`,
  };
}

/**
 * The iris's meridians as path data: the globe's front half-meridians at `spin` degrees, each a half-ellipse from pole
 * to pole. Turning by `step` degrees repeats the pattern. The meridian facing the viewer is the slit, drawn separately.
 */
export function irisPaths({ spin = 0, level = 0 } = {}) {
  const { step } = LEVELS[level];
  const r = LEVELS[level].r;
  const { cx, cy } = IRIS;
  if (!step) return { meridians: "" };
  const s = ((spin % step) + step) % step;
  const parts = [];
  for (let lon = s - 90 + step; lon < 90; lon += step) {
    const rx = Math.abs(r * Math.sin(lon * D));
    if (rx < 1.2) continue; // the one facing the viewer is the slit
    parts.push(`M${cx} ${f(cy - r)}A${f(rx)} ${r} 0 0 ${lon > 0 ? 1 : 0} ${cx} ${f(cy + r)}`);
  }
  return { meridians: parts.join("") };
}

const STEEL_UP = [["0", "#F3F6F9"], ["0.35", "#C9D0D8"], ["0.7", "#7D8794"], ["1", "#4C5562"]];
const stopsOf = (list) => list.map(([o, c, op]) => `<stop offset="${o}" style="stop-color:${c}"${op === undefined ? "" : ` stop-opacity="${op}"`}/>`).join("");

/**
 * The glass's colours. The icon generator uses fixed values; the app passes `themed` so the glass takes its tint from
 * the theme's light.
 */
const glassStops = (themed) =>
  themed
    ? [["0", "color-mix(in srgb, var(--accent-deep) 34%, #1a222c)"], ["0.6", "color-mix(in srgb, var(--accent-deep) 14%, #10161e)"], ["1", "#07090d"]]
    : [["0", "#26323F"], ["0.6", "#121922"], ["1", "#07090D"]];

/** The iris: the glass globe, its grid, the slit, the steel ring and the lid's shadow, shown through the eye's opening. */
export function markIris({ id = "swi", accent = PALETTE.aqua, glow = PALETTE.glow, level = 0, spin = 0, themed = false } = {}) {
  const L = LEVELS[level];
  const { cx, cy } = IRIS;
  const r = L.r;
  const lids = lidPaths(level);
  const ice = "#EEF2F5";
  const parallels = L.parallels
    ? `<ellipse cx="${cx}" cy="${f(cy - r * 0.5)}" rx="${f(r * 0.86)}" ry="${f(r * 0.13)}"/><ellipse cx="${cx}" cy="${f(cy + r * 0.5)}" rx="${f(r * 0.86)}" ry="${f(r * 0.13)}"/>`
    : "";
  const grid = level === 2
    ? `<ellipse cx="${cx}" cy="${cy}" rx="${f(r * 0.18)}" ry="${f(r * 0.9)}" fill="${ice}"/>`
    : `<g class="mark-iris-grid" fill="none" style="stroke:${glow}" stroke-width="${L.line}"><path class="mark-meridians" d="${irisPaths({ spin, level }).meridians}" stroke-opacity="0.45"/><g stroke-opacity="0.4" stroke-width="0.8">${parallels}</g>
<line x1="${cx - r}" y1="${cy}" x2="${cx + r}" y2="${cy}" stroke-opacity="0.75"/></g>
<ellipse class="mark-slit" cx="${cx}" cy="${cy}" rx="${f(r * (level === 0 ? 0.12 : 0.16))}" ry="${r}" fill="url(#${id}-slit)"/>${L.core ? `<line x1="${cx}" y1="${f(cy - r * 0.7)}" x2="${cx}" y2="${f(cy + r * 0.7)}" stroke="#ffffff" stroke-opacity="0.9" stroke-width="1.1" stroke-linecap="round"/>` : ""}`;
  const t = L.t;
  return `<defs><radialGradient id="${id}-glass" cx="0.45" cy="0.4" r="0.8">${stopsOf(glassStops(themed))}</radialGradient>
<linearGradient id="${id}-ring" gradientUnits="userSpaceOnUse" x1="0" y1="${cy - r}" x2="0" y2="${cy + r}"><stop offset="0" stop-color="#E9EDF1"/><stop offset="0.55" stop-color="#8A95A3"/><stop offset="1" stop-color="#BCC4CE"/></linearGradient>
<linearGradient id="${id}-slit" x1="0" y1="0" x2="0" y2="1"><stop offset="0" style="stop-color:${glow}" stop-opacity="0"/><stop offset="0.5" stop-color="${ice}"/><stop offset="1" style="stop-color:${glow}" stop-opacity="0"/></linearGradient>
<radialGradient id="${id}-halo"><stop offset="0" style="stop-color:${accent}" stop-opacity="0.22"/><stop offset="1" style="stop-color:${accent}" stop-opacity="0"/></radialGradient>
<linearGradient id="${id}-shadow" gradientUnits="userSpaceOnUse" x1="0" y1="${f(60 + t)}" x2="0" y2="${f(80 + t)}"><stop offset="0" stop-color="#000000" stop-opacity="0.75"/><stop offset="1" stop-color="#000000" stop-opacity="0"/></linearGradient>
<clipPath id="${id}-open"><path d="${lids.opening}"/></clipPath><clipPath id="${id}-disc"><circle cx="${cx}" cy="${cy}" r="${r}"/></clipPath></defs>
<g class="mark-iris-body" clip-path="url(#${id}-open)"><g class="mark-iris-ball"><circle cx="${cx}" cy="${cy}" r="${r + 14}" fill="url(#${id}-halo)"/>
<circle cx="${cx}" cy="${cy}" r="${r}" fill="url(#${id}-glass)"/><g clip-path="url(#${id}-disc)">${grid}</g>
<circle cx="${cx}" cy="${cy}" r="${r}" fill="none" stroke="url(#${id}-ring)" stroke-width="${L.ring}"/></g>
${L.shadow ? `<rect x="0" y="${f(56 + t)}" width="160" height="26" fill="url(#${id}-shadow)"/>` : ""}</g>`;
}

/** The upper lid: the heavy steel blade and its lit edge. */
export function markLidUpper({ id = "swu", level = 0 } = {}) {
  const lids = lidPaths(level);
  const L = LEVELS[level];
  return `<defs><linearGradient id="${id}-steel" gradientUnits="userSpaceOnUse" x1="0" y1="44" x2="0" y2="96">${stopsOf(STEEL_UP)}</linearGradient></defs>
<g class="mark-lid mark-lid-upper"><path d="${lids.upper}" fill="url(#${id}-steel)"/>${L.edge ? `<path class="mark-edge" d="${lids.edge}" fill="none" stroke="#ffffff" stroke-opacity="0.85" stroke-width="${L.edge}"/>` : ""}</g>`;
}

/** The lower lid: steel that brightens into the light along its whip. */
export function markLidLower({ id = "swl", accent = PALETTE.aqua, glow = PALETTE.glow, level = 0 } = {}) {
  const lids = lidPaths(level);
  return `<defs><linearGradient id="${id}-whip" gradientUnits="userSpaceOnUse" x1="6" y1="0" x2="159" y2="0"><stop offset="0" stop-color="#A9B2BE"/><stop offset="0.6" stop-color="#BFC7D1"/><stop offset="0.85" style="stop-color:${glow}"/><stop offset="1" style="stop-color:${accent}"/></linearGradient></defs>
<g class="mark-lid mark-lid-lower"><path class="mark-whip" d="${lids.lower}" fill="url(#${id}-whip)"/></g>`;
}

/** The full mark: the iris, then the lids over it. `accent`/`glow` let the app pass CSS colours so themes relight it. */
export function markFull({ id = "sw", accent = PALETTE.aqua, glow = PALETTE.glow, spin = 0, themed = false } = {}) {
  return markIris({ id: `${id}i`, accent, glow, spin, themed }) + markLidUpper({ id: `${id}u` }) + markLidLower({ id: `${id}l`, accent, glow });
}

/** The mark for 24-48 px: thicker lids, two meridians, the slit without its core. */
export function markSmall({ id = "swm", accent = PALETTE.aqua, glow = PALETTE.glow, themed = false } = {}) {
  return markIris({ id: `${id}i`, accent, glow, level: 1, themed }) + markLidUpper({ id: `${id}u`, level: 1 }) + markLidLower({ id: `${id}l`, accent, glow, level: 1 });
}

/** The mark for 20 px and below: the lids, the ring and a solid slit, nothing finer than a pixel. */
export function markMicro({ id = "swu", accent = PALETTE.aqua, glow = PALETTE.glow } = {}) {
  return markIris({ id: `${id}i`, accent, glow, level: 2 }) + markLidUpper({ id: `${id}u`, level: 2 }) + markLidLower({ id: `${id}l`, accent, glow, level: 2 });
}

/** One-colour mark (uses currentColor): both lids solid, the iris's ring, its equator and the slit. */
export function markMono({ bg = "var(--mono-bg, #ffffff)" } = {}) {
  const lids = lidPaths(1);
  const { cx, cy } = IRIS;
  const r = LEVELS[1].r;
  return `<defs><clipPath id="swo-open"><path d="${lids.opening}"/></clipPath></defs>
<g clip-path="url(#swo-open)"><circle cx="${cx}" cy="${cy}" r="${r - 1.5}" fill="${bg}" stroke="currentColor" stroke-width="3"/>
<line x1="${cx - r}" y1="${cy}" x2="${cx + r}" y2="${cy}" stroke="currentColor" stroke-width="2.3"/><ellipse cx="${cx}" cy="${cy}" rx="${f(r * 0.16)}" ry="${r}" fill="currentColor"/></g>
<path d="${lids.upper}" fill="currentColor"/><path d="${lids.lower}" fill="currentColor"/>`;
}

const CASE = (id) => `<linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#4A5262"/><stop offset="0.5" stop-color="${PALETTE.graphite}"/><stop offset="1" stop-color="${PALETTE.shade}"/></linearGradient>`;

/**
 * The application icon at a given pixel size, as a complete SVG document: a brushed graphite tile (the casing) with the
 * eye on it. 48 px and below use the small mark, 20 px and below the micro mark, each drawn larger (the eye is wide
 * and short, so small icons zoom in on it), so the icon stays legible in the taskbar and title bar.
 */
export function appIcon(size) {
  const small = size <= 48;
  const micro = size <= 20;
  const r = small ? 34 : 36;
  const tile = `<rect x="6" y="6" width="148" height="148" rx="${r}" fill="url(#ic-case)"/>`;
  const gloss = small ? "" : `<path d="M14 58C14 26 30 12 62 12H98C130 12 146 26 146 58C120 44 40 44 14 58Z" fill="#ffffff" opacity="0.07"/>`;
  const rim = `<rect x="6" y="6" width="148" height="148" rx="${r}" fill="none" stroke="url(#ic-edge)" stroke-width="${small ? 6 : 4}"/>`;
  // the eye's own centre is (82.5, 80.5); small icons draw it as large as the tile allows
  const place = (body, s) => `<g transform="translate(80 80) scale(${s}) translate(-82.5 -80.5)">${body}</g>`;
  const mark = micro
    ? place(markMicro({ id: "ic", ...ICON_LIGHT }), 0.97)
    : small
      ? place(markSmall({ id: "ic", ...ICON_LIGHT }), 0.95)
      : place(markFull({ id: "ic", ...ICON_LIGHT }), 0.86);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 160 160">
<defs>
${CASE("ic-case")}
<linearGradient id="ic-edge" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#7A8494"/><stop offset="1" stop-color="#0C0F14"/></linearGradient>
</defs>
${tile}${gloss}${mark}${rim}
</svg>`;
}

/**
 * The Home Screen icon for the web interface (`apple-touch-icon`): the eye on a full-bleed graphite square. iOS rounds
 * the corners itself and fills any transparency with black, so unlike `appIcon` there is no tile shape or rim here.
 */
export function touchIcon(size = 180) {
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 160 160">
<defs>${CASE("ti-case")}</defs>
<rect width="160" height="160" fill="url(#ti-case)"/>
<path d="M0 56C0 22 22 8 56 8H104C138 8 160 22 160 56C126 42 34 42 0 56Z" fill="#ffffff" opacity="0.1"/>
<g transform="translate(80 80) scale(0.86) translate(-82.5 -80.5)">${markFull({ id: "ti", ...ICON_LIGHT })}</g>
</svg>`;
}

/** A standalone SVG document for one of the mark variants. */
export function markDocument(variant, size = 160) {
  const body = variant === "small" ? markSmall() : variant === "mono" ? markMono({ bg: "#ffffff" }) : variant === "micro" ? markMicro() : markFull();
  const color = variant === "mono" ? ` color="${PALETTE.night}"` : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 160 160"${color}>\n${body}\n</svg>\n`;
}
