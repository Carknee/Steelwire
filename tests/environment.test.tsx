// The light-ribbon environment's rules that don't need a GPU: when it may draw, where each workspace lays its ribbons,
// and that the original assets render with the theme colour and stay purple-free.
import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { PRESETS, frameBudget } from "../src/ui/environment";
import { EmptyEye, Scanner, TopicGlyph } from "../src/components/art";
import { Mark } from "../src/ui/logo";
import { readdirSync, readFileSync } from "node:fs";

describe("environment cost control", () => {
  it("draws nothing while hidden or when motion is reduced, 30 fps focused and 20 fps in the background", () => {
    expect(frameBudget({ hidden: true, focused: true, reduced: false })).toBeNull();
    expect(frameBudget({ hidden: false, focused: true, reduced: true })).toBeNull();
    expect(frameBudget({ hidden: false, focused: true, reduced: false })).toBeCloseTo(1000 / 30);
    expect(frameBudget({ hidden: false, focused: false, reduced: false })).toBeCloseTo(1000 / 20);
  });
});

describe("environment scenes", () => {
  it("every workspace keeps its ribbons in the lower display, leaving the reading area above calm", () => {
    expect(Object.keys(PRESETS).sort()).toEqual(["cve", "news", "settings"]);
    for (const [name, p] of Object.entries(PRESETS)) {
      for (const x of [0, 0.5, 1]) {
        const h = p.base + p.tilt * (x - 0.5); // the ribbon centreline at rest, as the shader draws it
        expect(h, `${name} at ${x}`).toBeGreaterThan(0.02);
        expect(h, `${name} at ${x}`).toBeLessThan(0.5); // below the middle of the display at every point
      }
      expect(p.width, name).toBeGreaterThanOrEqual(30); // wide enough to read as gel, not as a line
      expect(p.width, name).toBeLessThanOrEqual(64);
    }
    expect(PRESETS.cve.glow).toBeLessThan(PRESETS.news.glow); // quieter where long results are read
  });
});

describe("original assets", () => {
  it("the emblem, scanner and illustrations take their light from the accent, never a hard-coded violet", () => {
    const html = renderToStaticMarkup(<><Mark animated /><Mark variant="small" /><Mark variant="mono" /><Scanner target="example.com" /><EmptyEye /><TopicGlyph topic="Malware" /></>);
    expect(html).toContain("var(--accent)");
    expect(html).toContain("Scanning example.com");
    expect(html).not.toMatch(/violet|#9861ff|#7c6be0/i);
  });
  it("no stylesheet or chrome generator uses the retired violet palette", () => {
    const files = {
      // CSS read from disk: Vitest blanks CSS imports, which made this check vacuous for stylesheets before 6.1
      ...Object.fromEntries(readdirSync("src/styles").filter((f) => f.endsWith(".css")).map((f) => [f, readFileSync(`src/styles/${f}`, "utf8")])),
      ...import.meta.glob("../src/assets/*.svg", { query: "?raw", import: "default", eager: true }),
      ...import.meta.glob("../scripts/*.mjs", { query: "?raw", import: "default", eager: true }),
    } as Record<string, string>;
    expect(Object.keys(files).length).toBeGreaterThanOrEqual(8);
    for (const [f, s] of Object.entries(files)) {
      expect(s.length, `${f} was read`).toBeGreaterThan(50);
      expect(s, f).not.toMatch(/hsl\(calc\((2[4-9]\d|3[0-2]\d) \+/); // violet/purple hue bases
      expect(s, f).not.toMatch(/violet|#9861ff|#7c6be0|#2a1d5e/i);
    }
  });
});
