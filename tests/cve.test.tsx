// CVE Lookup: reading the field, picking the newest record per source, and the result panels. Rendered with React's
// server renderer (no extra test libraries) and checked for what a person would read.
import { describe, expect, it } from "vitest";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { buildProfile, day, headlineCvss, pct, productLine, readCveInput, scoredBy, versionRange, type KevDetails, type NvdDetails } from "../src/lib/cve";
import { CveSummary, WhatItIs, WhatToDo } from "../src/components/cve";
import { historyChip, rowsFromLog, rowsFromRun } from "../src/pages/CveLookup";
import type { EntityDetail, Observation } from "../src/types";

const html = (n: ReactNode) => renderToStaticMarkup(<>{n}</>);
let id = 1;
const obs = (source_key: string, kind: string, details: unknown, over: Partial<Observation> = {}): Observation => ({
  id: id++, entity_id: 1, source_key, source_name: source_key.toUpperCase(), kind, summary: `${source_key} summary`, normalized_value: null, reported_classification: null,
  observed_at: null, imported_at: "2026-11-07T10:00:00Z", source_ref: null, raw: null, details, ...over,
});
const nvd = (over: Partial<NvdDetails> = {}): NvdDetails => ({
  id: "CVE-2021-44228", status: "Analyzed", published: "2021-12-10T10:15:09Z", last_modified: null, description: "Log4j JNDI.",
  metrics: [{ version: "3.1", score: 10, severity: "CRITICAL", vector: "CVSS:3.1/AV:N", kind: "Primary", source: "nvd@nist.gov" }, { version: "2.0", score: 9.3, severity: "HIGH", vector: "AV:N", kind: "Primary", source: "nvd@nist.gov" }],
  cwes: ["CWE-917"], affected: [{ vendor: "apache", product: "log4j", version: null, from_including: "2.0.1", from_excluding: null, to_including: null, to_excluding: "2.3.1" }], affected_total: 3,
  references: [{ url: "https://logging.apache.org/security.html", tags: ["Vendor Advisory"] }], references_total: 1, ...over,
});
const kev = (over: Partial<KevDetails> = {}): KevDetails => ({ cve_id: "CVE-2021-44228", vendor: "Apache", product: "Log4j2", name: null, date_added: "2021-12-10", short_description: null, required_action: "Apply updates.", due_date: "2021-12-24", ransomware_use: "Known", ...over });
const fact = <T,>(data: T, source: string) => ({ data, obs: obs(source, "x", null) });

describe("the lookup field", () => {
  it("tidies a CVE id as you type and says what is still missing", () => {
    expect(readCveInput("cve2024").value).toBe("CVE-2024");
    expect(readCveInput("2024-3094")).toMatchObject({ value: "CVE-2024-3094", valid: true });
    expect(readCveInput("cve-2024-").value).toBe("CVE-2024-");
    expect(readCveInput("  CVE – 2021 44228 ").value).toBe("CVE-2021-44228");
    expect(readCveInput("CVE-2024-30")).toMatchObject({ valid: false, hint: expect.stringMatching(/at least 4 digits/) });
    expect(readCveInput("CVE-1850-30940").valid).toBe(false);
  });
  it("says what leaves the computer once the id is complete", () => {
    expect(readCveInput("CVE-2024-3094").hint).toMatch(/Only the CVE id is sent/);
  });
  it("treats words as a search, never as an id", () => {
    expect(readCveInput("log4j")).toMatchObject({ valid: false, search: true });
    expect(readCveInput("Fortinet FortiOS").search).toBe(true);
    expect(readCveInput("CVE-2024-3094; drop table").value).toBe("CVE-2024-3094"); // junk after an id is dropped
    expect(readCveInput("cv")).toMatchObject({ search: false, valid: false });
    expect(readCveInput("").valid).toBe(false);
  });
});

describe("building a profile from stored records", () => {
  it("takes the newest record per source and ignores records whose details don't fit", () => {
    const p = buildProfile([
      obs("nvd", "vulnerability_record", nvd({ description: "old" }), { imported_at: "2026-01-01T00:00:00Z" }),
      obs("nvd", "vulnerability_record", nvd()),
      obs("nvd", "vulnerability_record", { metrics: "not a list" }, { imported_at: "2026-12-01T00:00:00Z" }),
      obs("epss", "exploit_prediction", "a string, not an object"),
    ]);
    expect(p.nvd?.data.description).toBe("Log4j JNDI.");
    expect(p.kev).toBeUndefined();
    expect(p.epss).toBeUndefined();
  });
  it("names the product from CISA first, then NVD's first affected product", () => {
    expect(productLine({ kev: fact(kev(), "cisa_kev"), nvd: fact(nvd(), "nvd") })).toBe("Apache Log4j2");
    const win = { vendor: "microsoft", product: "windows_11", version: null, from_including: null, from_excluding: null, to_including: null, to_excluding: null };
    expect(productLine({ nvd: fact(nvd({ affected: [win] }), "nvd") })).toBe("Microsoft Windows 11");
    expect(productLine({})).toBeNull();
  });
});

describe("who scored a CVSS entry", () => {
  it("names NVD, an email's domain, or CNA for an opaque id, never the raw id", () => {
    const m = (kind: string | null, source: string | null) => ({ version: "3.1", score: 9.8, severity: "CRITICAL", vector: "V", kind, source });
    expect(scoredBy(m("Primary", "nvd@nist.gov"))).toBe("NVD");
    expect(scoredBy(m("Secondary", "security-advisories@github.com"))).toBe("github.com");
    expect(scoredBy(m("Secondary", "134c704f-9b21-4f2e-91b3-4a467353bcc0"))).toBe("CNA");
    expect(scoredBy(m("Secondary", null))).toBe("Secondary");
    expect(scoredBy(m(null, null))).toBe("—");
  });
});

describe("the summary row", () => {
  it("shows severity, confirmed exploitation, the EPSS chance and known ransomware use", () => {
    const h = html(<CveSummary p={{ nvd: fact(nvd(), "nvd"), kev: fact(kev(), "cisa_kev"), epss: fact({ cve: "CVE-2021-44228", score: 0.94487, percentile: 0.99996, date: "2026-11-06" }, "epss") }} />);
    expect(h).toContain("10.0 Critical");
    expect(h).toContain("CVSS v3.1");
    expect(h).toContain("Yes");
    expect(h).toContain("since Dec 10, 2021");
    expect(h).toContain("94.5%");
    expect(h).toContain("Ransomware");
  });
  it("without a KEV listing it says not reported, never that the CVE is safe, and leaves ransomware out", () => {
    const h = html(<CveSummary p={{ nvd: fact(nvd(), "nvd") }} />);
    expect(h).toContain("Not Reported");
    expect(h).toContain("known-exploited list");
    expect(h).not.toContain("Ransomware");
    expect(h).not.toMatch(/\bsafe\b/i);
  });
});

describe("the result panels", () => {
  it("What It Is: the description, weakness, affected versions, with scores and references tucked away", () => {
    const h = html(<WhatItIs nvd={fact(nvd(), "nvd")} />);
    expect(h).toContain("Log4j JNDI.");
    expect(h).toContain("CWE-917");
    expect(h).toContain("from 2.0.1 before 2.3.1");
    expect(h).toContain("Showing 1 of 3");
    expect(h).toContain("All CVSS Scores (2)");
    expect(h).toContain("Advisories and References (1)");
  });
  it("What It Is says plainly when NVD has no record, and doesn't confuse a failure with no record", () => {
    expect(html(<WhatItIs />)).toContain("NVD has no record of this CVE yet");
    const failed = html(<WhatItIs failed />);
    expect(failed).toContain("NVD didn&#x27;t answer");
    expect(failed).not.toContain("no record");
    expect(html(<CveSummary p={{}} nvdFailed />)).toContain("NVD didn&#x27;t answer");
  });
  it("What To Do gives CISA's required action and due date", () => {
    const h = html(<WhatToDo kev={fact(kev(), "cisa_kev")} />);
    expect(h).toContain("Apply updates.");
    expect(h).toContain("Dec 24, 2021");
  });
  it("helpers: headline CVSS prefers the newest primary score; ranges and percentages read naturally", () => {
    expect(headlineCvss(nvd().metrics)?.score).toBe(10);
    expect(headlineCvss([])).toBeNull();
    expect(versionRange({ vendor: "a", product: "b", version: null, from_including: null, from_excluding: null, to_including: "1.4", to_excluding: null })).toBe("up to 1.4 (inclusive)");
    expect(versionRange({ vendor: "a", product: "b", version: "3.0", from_including: null, from_excluding: null, to_including: null, to_excluding: null })).toBe("version 3.0");
    expect(pct(0.99996)).toBe("99.99%");
    expect(pct(0.5)).toBe("50.0%");
    expect(day(null)).toBe("not published");
  });
});

describe("history and sources", () => {
  it("a history row shows exploited first, else the severity, else nothing", () => {
    const h = { id: 1, value: "CVE-1", last_investigated_at: "", exploited: true, score: 9.8, severity: "CRITICAL" };
    expect(historyChip(h)).toEqual({ tone: "danger", text: "Exploited" });
    expect(historyChip({ ...h, exploited: false, score: 5.3, severity: "MEDIUM" })).toEqual({ tone: "warn", text: "5.3 Medium" });
    expect(historyChip({ ...h, exploited: false, score: null, severity: null })).toBeNull();
  });
  it("maps a fresh lookup and the stored log to the three named sources, latest attempt first", () => {
    const run = rowsFromRun([{ source: "cisa_kev", status: "empty", message: "not listed", observations_added: 0 }, { source: "nvd", status: "error", message: "403", observations_added: 0 }], "t");
    expect(run.map((r) => [r.name, r.status])).toEqual([["CISA KEV", "empty"], ["NIST NVD", "error"]]);
    const d = {
      lookups: [
        { id: 2, source_key: "nvd", source_name: "NVD", status: "ok", message: "found", created_at: "b" },
        { id: 1, source_key: "nvd", source_name: "NVD", status: "error", message: "403", created_at: "a" },
      ],
    } as unknown as EntityDetail;
    expect(rowsFromLog(d).map((r) => [r.name, r.status])).toEqual([["NIST NVD", "ok"]]);
  });
});
