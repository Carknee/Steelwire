import { describe, expect, it } from "vitest";
import { moveIndex } from "../src/ui/status";
import { resolveReduced } from "../src/ui/motion";
import { buildItems } from "../src/ui/TitleBar";
import type { SearchResults } from "../src/types";

describe("list navigation", () => {
  it("wraps and supports Home/End", () => {
    expect(moveIndex(-1, "ArrowDown", 3)).toBe(0);
    expect(moveIndex(-1, "ArrowUp", 3)).toBe(2);
    expect(moveIndex(2, "ArrowDown", 3)).toBe(0);
    expect(moveIndex(0, "ArrowUp", 3)).toBe(2);
    expect(moveIndex(1, "Home", 3)).toBe(0);
    expect(moveIndex(1, "End", 3)).toBe(2);
    expect(moveIndex(0, "ArrowDown", 0)).toBe(-1);
  });
});

describe("motion preference", () => {
  it("user override beats the OS, system follows it", () => {
    expect(resolveReduced("system", true)).toBe(true);
    expect(resolveReduced("system", false)).toBe(false);
    expect(resolveReduced("reduce", false)).toBe(true);
    expect(resolveReduced("full", true)).toBe(false);
  });
});


describe("global search items", () => {
  const results: SearchResults = {
    query: "2024",
    entities: [{ id: 7, type: "cve", value: "CVE-2024-3094", original: "", created_at: "", observation_count: 0, last_investigated_at: "" }],
    articles: [{ article_id: 3, title: "XZ backdoor found", source_name: "X", url: "https://e.com", published_at: null, snippet: "" }],
  };
  it("lists real results with the right actions: a past lookup opens its stored result, news opens the feed", () => {
    const calls: string[] = [];
    const items = buildItems("2024", results, (p, x) => calls.push(`go:${p}:${x?.entity ?? ""}:${x?.query ?? ""}`));
    expect(items.map((i) => i.group)).toEqual(expect.arrayContaining(["Your Lookups", "News"]));
    expect(items.some((i) => i.group === "Go To")).toBe(false); // "2024" matches no page name
    items.find((i) => i.group === "Your Lookups")!.run();
    items.find((i) => i.group === "News")!.run();
    expect(calls).toEqual(["go:cve:7:", "go:news::XZ backdoor found"]);
  });
  it("offers 'Look It Up' first for a CVE id, even before any results, and for nothing else", () => {
    const calls: string[] = [];
    const items = buildItems("cve-2024-3094", null, (p, x) => calls.push(`${p}:${x?.query}`));
    expect(items[0]).toMatchObject({ group: "Look It Up", title: "Look Up CVE-2024-3094" });
    items[0].run();
    expect(calls).toEqual(["cve:CVE-2024-3094"]);
    expect(buildItems("203.0.113.9", null, () => {}).some((i) => i.group === "Look It Up")).toBe(false);
    expect(buildItems("example.com", null, () => {}).some((i) => i.group === "Look It Up")).toBe(false);
  });
  it("offers the three places for an empty or matching query, and nothing invented otherwise", () => {
    expect(buildItems("", null, () => {}).map((i) => i.title)).toEqual(["News", "CVE Lookup", "Settings"]);
    expect(buildItems("sett", null, () => {}).map((i) => i.title)).toEqual(["Settings"]);
    expect(buildItems("vulnerab", null, () => {}).map((i) => i.title)).toEqual(["CVE Lookup"]);
    expect(buildItems("keys", null, () => {}).map((i) => i.title)).toEqual(["Settings"]);
    expect(buildItems("zzzz", null, () => {})).toEqual([]);
  });
});

import { leadSentences, sentences } from "../src/lib/quickread";
describe("quick read helpers", () => {
  it("splits sentences without breaking on abbreviations", () => {
    expect(sentences("The U.S. agency said Acme Inc. was hit. Patch now. See e.g. the advisory.")).toEqual(["The U.S. agency said Acme Inc. was hit.", "Patch now.", "See e.g. the advisory."]);
  });
  it("takes the first sentences that fit and never returns an overlong blob", () => {
    expect(leadSentences("One. Two. Three.", 12)).toBe("One. Two.");
    const long = leadSentences("word ".repeat(200), 100);
    expect(long.length).toBeLessThanOrEqual(101);
    expect(long.endsWith("…")).toBe(true);
    expect(leadSentences("   ")).toBe("");
  });
});
