// One brand system (the globe eye), one colour system (Onyx), one motion system.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { ICON_LIGHT, IRIS, MARK_BOX, MERIDIAN_STEP, PALETTE, WHIP_TIP, appIcon, irisPaths, markDocument, markFull, markMicro, markMono, markSmall } from "../src/brand/mark.mjs";
import { Mark, Wordmark } from "../src/ui/logo";
import { ShutdownSequence, StartupSequence, STARTUP_FIRST_MS, STARTUP_MS, SHUTDOWN_MS, startupTimeline } from "../src/components/Lifecycle";
import { CLOSE_WATCHDOG_MS } from "../src/ui/windowChrome";
import { MOTION } from "../src/ui/motionTokens";
import { refreshesPerTick } from "../src/ui/ambient";

import { readdirSync, readFileSync } from "node:fs";

// stylesheets as text (Vitest blanks CSS imports, so read the files directly)
const css: Record<string, string> = Object.fromEntries(readdirSync("src/styles").filter((f) => f.endsWith(".css")).map((f) => [`src/styles/${f}`, readFileSync(`src/styles/${f}`, "utf8")]));
const tokens = css["src/styles/tokens.css"];

const hue = (hex: string) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min;
  if (d === 0) return 0;
  const h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return (h * 60 + 360) % 360;
};

const lum = (hex: string) => {
  const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
};

describe("colour system", () => {
  it("the brand module and the CSS tokens define the same colours", () => {
    const names = { graphite: "--graphite", shade: "--shade", caseInk: "--case-ink", night: "--night", aqua: "--aqua", glow: "--glow", deep: "--deep", chrome: "--chrome", crimson: "--crimson" } as const;
    expect(Object.keys(PALETTE).sort()).toEqual(Object.keys(names).sort());
    for (const [k, token] of Object.entries(names)) {
      const m = tokens.match(new RegExp(`${token}:\\s*(#[0-9a-fA-F]{6})`));
      expect(m?.[1].toLowerCase(), token).toBe(PALETTE[k as keyof typeof PALETTE].toLowerCase());
    }
  });
  it("ink stays legible on the graphite casing, and the light reads on the night display", () => {
    const ratio = (a: string, b: string) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
    expect(ratio(PALETTE.caseInk, PALETTE.graphite)).toBeGreaterThan(10); // printing on the casing reads like text
    expect(ratio(PALETTE.caseInk, PALETTE.shade)).toBeGreaterThan(12);
    expect(ratio(PALETTE.aqua, PALETTE.night)).toBeGreaterThan(6);
    expect(ratio(ICON_LIGHT.accent, PALETTE.night)).toBeGreaterThan(6); // muted, the light still reads
  });
  it("the icon files wear the same muted light as the app (--sat)", () => {
    const sat = Number(tokens.match(/--sat:\s*([\d.]+);/)?.[1]);
    expect(sat).toBeGreaterThan(0);
    expect(sat).toBeLessThan(1);
    // hsl(205, 100% × sat, 59%), the token's --accent, as hex
    const hsl = (h: number, s: number, l: number) => {
      const a = s * Math.min(l, 1 - l);
      const f = (n: number) => { const k = (n + h / 30) % 12; return Math.round(255 * (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1)))); };
      return `#${[f(0), f(8), f(4)].map((v) => v.toString(16).padStart(2, "0")).join("")}`.toUpperCase();
    };
    expect(ICON_LIGHT.accent).toBe(hsl(205, sat, 0.59));
    expect(ICON_LIGHT.glow).toBe(hsl(201, sat, 0.81));
  });
  it("no stylesheet still reads a retired identity's colours", () => {
    for (const s of Object.values(css)) expect(s).not.toMatch(/var\(--(foil|ultramarine|engraving|platinum|paper|steel|pearl|silver|cobalt|icy|amber|midnight|gunmetal)\)/);
  });
  it("contains no purple", () => {
    for (const [k, v] of Object.entries(PALETTE)) {
      if (k === "graphite" || k === "shade" || k === "caseInk" || k === "night" || k === "chrome") continue; // neutrals
      const h = hue(v);
      expect(h > 265 && h < 330, `${k} is purple`).toBe(false);
    }
  });
  it("verdict colours stay a separate semantic set, never the brand's light or crimson", () => {
    const semantic = ["--ok", "--warn", "--danger", "--unknown"].map((t) => tokens.match(new RegExp(`${t}:\\s*(#[0-9a-fA-F]{6})`))?.[1].toLowerCase());
    expect(semantic.every(Boolean)).toBe(true);
    expect(semantic).not.toContain(PALETTE.aqua.toLowerCase());
    expect(semantic).not.toContain(PALETTE.crimson.toLowerCase());
  });
  it("stylesheets carry no stray decorative hex colours outside the token file (white, black and data URIs aside)", () => {
    for (const [f, s] of Object.entries(css)) {
      if (f.endsWith("tokens.css")) continue;
      const stray = (s.replace(/url\("data:[^"]*"\)/g, "").match(/#[0-9a-fA-F]{6}\b/g) ?? []).filter((h) => !/^#(?:ffffff|000000)$/i.test(h));
      expect(stray, f).toEqual([]);
    }
  });
  it("components carry no hard-coded colours either: inline styles use the tokens", () => {
    const dirs = ["src/components", "src/pages", "src/ui"];
    for (const d of dirs) {
      for (const f of readdirSync(d).filter((n) => n.endsWith(".tsx"))) {
        const src = readFileSync(`${d}/${f}`, "utf8");
        const stray = (src.match(/#[0-9a-fA-F]{6}\b|#[0-9a-fA-F]{3}\b/g) ?? []).filter((h) => !/^#(?:fff|ffffff|000|000000)$/i.test(h));
        expect(stray, `${d}/${f}`).toEqual([]);
      }
    }
  });
});

describe("brand system", () => {
  it("every variant comes from the one mark: the steel lids, the whip of light and the globe iris", () => {
    for (const svg of [markFull(), markSmall(), markMicro()]) {
      expect(svg).toContain("mark-lid-upper");
      expect(svg).toContain("mark-lid-lower");
      expect(svg).toContain("mark-whip");
      expect(svg).toContain(`cx="${IRIS.cx}"`); // the iris
    }
    expect(markFull()).toContain("mark-slit"); // the slit pupil
    expect(markFull()).toContain("mark-edge"); // the light along the upper blade
    expect(markMicro()).not.toContain("mark-edge"); // left out where it would only blur
    expect(markMono()).toContain(`cx="${IRIS.cx}"`);
  });
  it("the iris's globe turns: its meridians move, and turning by one meridian spacing repeats them", () => {
    const m = irisPaths().meridians;
    expect(m.length).toBeGreaterThan(40);
    expect(irisPaths({ spin: 10 }).meridians).not.toBe(m); // it turns
    expect(irisPaths({ spin: MERIDIAN_STEP }).meridians).toBe(m); // and repeats after one spacing
    expect(irisPaths({ level: 2 }).meridians).toBe(""); // the micro mark has no grid to turn
  });
  it("the whole mark, whip included, sits inside its crop box", () => {
    expect(WHIP_TIP.x).toBeGreaterThan(IRIS.cx + IRIS.r); // the whip reaches past the iris
    expect(WHIP_TIP.x).toBeLessThanOrEqual(MARK_BOX.x + MARK_BOX.w);
    expect(WHIP_TIP.y).toBeGreaterThanOrEqual(MARK_BOX.y);
    const lids = [...markFull().matchAll(/<path[^>]* d="([^"]+)"[^>]*fill="url\(#[^)]*-(?:steel|whip)\)"/g)].map((m) => m[1]).join(" ");
    // the points the outline passes through (a curve's control points may lie outside it): the move, and each curve's end
    const pts = [...lids.matchAll(/([MC])([^MCZ]+)/g)].map(([, cmd, args]) => {
      const n = args.trim().split(/[\s,]+/).map(Number);
      return cmd === "M" ? [n[0], n[1]] : [n[4], n[5]];
    });
    expect(pts.length).toBeGreaterThanOrEqual(8); // both lids: 4 curves each, plus their starts
    for (const [x, y] of pts) {
      expect(x).toBeGreaterThanOrEqual(MARK_BOX.x);
      expect(x).toBeLessThanOrEqual(MARK_BOX.x + MARK_BOX.w);
      expect(y).toBeGreaterThanOrEqual(MARK_BOX.y);
      expect(y).toBeLessThanOrEqual(MARK_BOX.y + MARK_BOX.h);
    }
  });
  it("standalone files and themes", () => {
    expect(markDocument("mono")).toContain("currentColor");
    expect(markFull({ accent: "var(--accent)" })).toContain("stop-color:var(--accent)");
  });
  it("the retired identities are gone: no globe and swirl, no chrome A, no orbit ring, no eclipse, no seal, no visor", () => {
    const all = [markFull(), markSmall(), markMicro(), markMono(), appIcon(256), appIcon(16)].join("\n");
    expect(all).not.toMatch(/mark-swirl|mark-globe|mark-blades|mark-ring|M80 16 24 140|mark-corona|mark-flare|mark-reticle|mark-crescent|mark-rosette|mark-seal|mark-visor/);
  });
  it("the app icon is a graphite tile lit steel blue, hand-tuned for small sizes rather than shrunk", () => {
    expect(appIcon(256)).toContain("ic-case"); // the casing
    expect(appIcon(256)).toContain(PALETTE.graphite);
    expect(appIcon(256)).toContain(ICON_LIGHT.accent); // the same muted light as the app
    expect(appIcon(256)).toContain('opacity="0.07"'); // the tile's gloss
    expect(appIcon(256)).toContain("mark-slit");
    expect(appIcon(32)).not.toContain('opacity="0.07"'); // small icons drop the gloss
    expect(appIcon(16)).not.toContain("mark-edge"); // and the micro mark the blade's highlight
    expect(appIcon(256)).not.toContain("var("); // icon files carry plain colours
  });
  it("the in-app mark renders from the same source; the iris and the lids are separate layers", () => {
    const html = renderToStaticMarkup(<><Wordmark /><Mark /><Mark variant="small" size={20} /><Mark variant="mono" /><Mark wide /></>);
    expect(html).toContain("STEELWIRE");
    for (const layer of ["mark-iris", "mark-lid-up", "mark-lid-low"]) expect(html).toContain(layer);
    expect(html).toContain("var(--accent)");
    expect(html).toContain(`viewBox="${MARK_BOX.x} ${MARK_BOX.y} ${MARK_BOX.w} ${MARK_BOX.h}"`); // the wide crop of the header
    expect(html).toContain("--gx"); // the iris's centre, the eye's opening point
  });
});

describe("motion system", () => {
  it("script durations mirror the CSS tokens", () => {
    for (const [name, ms] of [["instant", MOTION.instant], ["fast", MOTION.fast], ["base", MOTION.base], ["slow", MOTION.slow], ["scene", MOTION.scene]] as const) {
      expect(tokens).toContain(`--dur-${name}: ${ms}ms`);
    }
  });
  it("the ambient clock lands on whole refreshes: 30 fps on 60/144/165/240 Hz screens", () => {
    expect(refreshesPerTick(1000 / 30, 1000 / 60)).toBe(2);
    expect(refreshesPerTick(1000 / 30, 1000 / 144)).toBe(5);
    expect(refreshesPerTick(1000 / 30, 1000 / 165)).toBe(6);
    expect(refreshesPerTick(1000 / 30, 1000 / 240)).toBe(8);
    expect(refreshesPerTick(1000 / 30, 50)).toBe(1);
  });
  it("the opening is long enough to see but never an obstacle; shutdown fits inside the close watchdogs", () => {
    expect(STARTUP_FIRST_MS).toBeGreaterThan(STARTUP_MS); // the full introduction on the first launch
    expect(STARTUP_FIRST_MS).toBeLessThanOrEqual(3600);
    expect(STARTUP_MS).toBeGreaterThanOrEqual(1500); // repeat launches: condensed, not a flash
    expect(STARTUP_MS).toBeLessThanOrEqual(2000);
    expect(SHUTDOWN_MS).toBeGreaterThanOrEqual(800); // a deliberate conclusion, not a blink
    expect(SHUTDOWN_MS).toBeLessThan(CLOSE_WATCHDOG_MS); // the page always closes the window itself
    expect(CLOSE_WATCHDOG_MS).toBeLessThan(2000); // and Rust force-closes after 2 s regardless (src-tauri/src/lib.rs)
    expect(readFileSync("src-tauri/src/lib.rs", "utf8")).toContain("from_millis(2000)");
  });
  describe("startup timeline", () => {
    const run = (instant = false) => {
      const target = new EventTarget();
      const phases: string[] = [];
      let done = 0;
      const stop = startupTimeline({ target, instant, reveal: () => {}, setPhase: (p) => phases.push(p), onDone: () => done++ });
      return { target, phases, done: () => done, stop };
    };
    beforeEach(() => vi.useFakeTimers());
    afterEach(() => vi.useRealTimers());

    it("ends on its own after STARTUP_MS", () => {
      const t = run();
      vi.advanceTimersByTime(STARTUP_MS);
      expect(t.phases).toEqual(["gone"]);
      expect(t.done()).toBe(1);
    });
    it("a click after startup has finished does not bring the veil back (it used to cover the window and swallow every click)", () => {
      const t = run();
      vi.advanceTimersByTime(STARTUP_MS);
      t.target.dispatchEvent(new Event("pointerdown"));
      t.target.dispatchEvent(new Event("keydown"));
      vi.advanceTimersByTime(1000);
      expect(t.phases).toEqual(["gone"]);
      expect(t.done()).toBe(1);
    });
    it("a click during startup skips it once, and it still finishes", () => {
      const t = run();
      vi.advanceTimersByTime(300);
      t.target.dispatchEvent(new Event("pointerdown"));
      t.target.dispatchEvent(new Event("pointerdown"));
      vi.advanceTimersByTime(STARTUP_MS);
      expect(t.phases).toEqual(["skip", "gone"]);
      expect(t.done()).toBe(1);
    });
    it("with reduced motion it finishes at once and listens for nothing", () => {
      const t = run(true);
      t.target.dispatchEvent(new Event("pointerdown"));
      vi.advanceTimersByTime(STARTUP_MS);
      expect(t.phases).toEqual(["gone"]);
      expect(t.done()).toBe(1);
    });
  });
  it("the opening and closing sequences show the mark", () => {
    const boot = renderToStaticMarkup(<StartupSequence onDone={() => {}} />);
    expect(boot).toContain("boot-line"); // the display powers on
    expect(boot).toContain("boot-emblem");
    expect(boot).toContain("mark-lid-up"); // the lids open on their own layers
    expect(boot).toContain("boot-flare");
    expect((boot.match(/boot-letter/g) ?? []).length).toBe(9); // S T E E L W I R E, letter by letter
    const exit = renderToStaticMarkup(<ShutdownSequence />);
    expect(exit).toContain("mark-iris");
    expect(exit).toContain("shutdown-flash"); // the screen switches off
  });
  it("continuous decorative motion lives on the shared clock: only work-in-progress and one-shot animations loop in CSS", () => {
    const loops = Object.values(css).join("\n").match(/animation:[^;]*infinite/g) ?? [];
    for (const l of loops) expect(l, l).toMatch(/scan-|orbit-|spinner|pulse|shimmer|stripes|indet/) // orbit-: the spinner, light circling a ring;
  });
});
