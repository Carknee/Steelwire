// CVE Lookup helpers: reading what was typed, and the structured facts each source stores with its observation
// (`Observation.details`). Every value here was reported by a named source; nothing is guessed. A missing field means
// the source did not publish it, which is never evidence that a CVE is harmless.
import type { Observation } from "../types";

/** The three sources a lookup asks, by their stored keys. */
export const SOURCE_NAMES: Record<string, string> = {
  cisa_kev: "CISA KEV",
  nvd: "NIST NVD",
  epss: "FIRST EPSS",
};

export interface CveInput {
  /** What will be looked up. */
  value: string;
  valid: boolean;
  /** Words to search the local CVE lists by (a product or vendor name) instead of an id. */
  search: boolean;
  /** One short line: the expected format, or exactly what is still wrong. */
  hint: string;
}

const CVE_RE = /^CVE-\d{4}-\d{4,7}$/;
export const SENDS = "Only the CVE id is sent, to NIST NVD and FIRST EPSS. CISA's list is checked on this computer.";

/**
 * Read the lookup field: a CVE id is tidied as you type (case, the "CVE-" prefix and hyphens, stray characters);
 * plain words search the CVEs already on this computer. The backend stays the authority on what is valid.
 */
export function readCveInput(raw: string): CveInput {
  const text = raw.trim();
  if (!text) return { value: "", valid: false, search: false, hint: "Type a CVE id like CVE-2024-3094, or a product name to search." };
  const upper = text.toUpperCase();
  const letters = upper.replace(/[^A-Z]/g, "");
  // words that aren't the start of "CVE": search by name
  if (letters.length >= 3 && !letters.startsWith("CVE")) {
    return { value: text, valid: false, search: true, hint: "Pick a matching CVE below, or type a full CVE id." };
  }
  const digits = upper.replace(/\D/g, "").slice(0, 11);
  let value: string;
  if (digits) {
    value = "CVE-" + digits.slice(0, 4) + (digits.length > 4 ? "-" + digits.slice(4) : digits.length === 4 && /-\s*$/.test(upper) ? "-" : "");
  } else {
    value = "CVE".startsWith(letters) ? (letters === "CVE" && upper.includes("-") ? "CVE-" : letters) : "";
  }
  const year = Number(value.slice(4, 8));
  const valid = CVE_RE.test(value) && year >= 1999 && year <= new Date().getFullYear() + 1;
  const hint = valid
    ? SENDS
    : value.length < 9
      ? "Keep typing: CVE, a 4-digit year, then at least 4 digits."
      : /^CVE-\d{4}-\d{0,3}$/.test(value)
        ? "The number after the year needs at least 4 digits."
        : "That year isn't valid for a CVE.";
  return { value, valid, search: false, hint };
}

/** Suggestions show for anything that starts like a CVE id, and for words. */
export const wantsSuggestions = (raw: string) => raw.trim().length > 0;

// ---------- what each source stores ----------

export interface Cvss { version: string; score: number; severity: string; vector: string; kind: string | null; source: string | null }
export interface Affected { vendor: string; product: string; version: string | null; from_including: string | null; from_excluding: string | null; to_including: string | null; to_excluding: string | null }
export interface NvdDetails {
  id: string;
  status: string | null;
  published: string | null;
  last_modified: string | null;
  description: string;
  metrics: Cvss[];
  cwes: string[];
  affected: Affected[];
  affected_total: number;
  references: { url: string; tags: string[] }[];
  references_total: number;
}
export interface KevDetails { cve_id: string; vendor: string | null; product: string | null; name: string | null; date_added: string | null; short_description: string | null; required_action: string | null; due_date: string | null; ransomware_use: string | null }
export interface EpssDetails { cve: string; score: number; percentile: number; date: string | null }
/** One structured record and where it came from. */
export interface Fact<T> { data: T; obs: Observation }

export interface CveProfile {
  nvd?: Fact<NvdDetails>;
  kev?: Fact<KevDetails>;
  epss?: Fact<EpssDetails>;
}

const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === "object" && !Array.isArray(v);

/** The newest observation's details for one source and kind, when they look right. */
function latest<T>(obs: Observation[], source: string, kind: string, check: (d: Record<string, unknown>) => boolean): Fact<T> | undefined {
  const o = obs
    .filter((x) => x.source_key === source && x.kind === kind && isObj(x.details) && check(x.details as Record<string, unknown>))
    .sort((a, b) => b.imported_at.localeCompare(a.imported_at))[0];
  return o ? { data: o.details as T, obs: o } : undefined;
}

/** Pick the newest record per source. Older records stay available under Sources & Raw Data. */
export function buildProfile(observations: Observation[]): CveProfile {
  return {
    nvd: latest<NvdDetails>(observations, "nvd", "vulnerability_record", (d) => Array.isArray(d.metrics)),
    kev: latest<KevDetails>(observations, "cisa_kev", "threat_report", (d) => typeof d.cve_id === "string"),
    epss: latest<EpssDetails>(observations, "epss", "exploit_prediction", (d) => typeof d.score === "number"),
  };
}

/** "fortinet" / "windows_11" as stored by NVD → "Fortinet" / "Windows 11". */
const cpeWord = (s: string) => s.replace(/_/g, " ").replace(/\b\w/g, (c) => c.toUpperCase());

/** What the CVE affects, in one line: CISA's vendor and product, else NVD's first affected product. */
export function productLine(p: CveProfile): string | null {
  const k = p.kev?.data;
  if (k && (k.vendor || k.product)) return [k.vendor, k.product].filter(Boolean).join(" ");
  const a = p.nvd?.data.affected[0];
  return a ? `${cpeWord(a.vendor)} ${cpeWord(a.product)}` : null;
}

/** "2026-11-07T…" → "7 Nov 2026"; nothing in, a plain word out. */
export function day(iso: string | null | undefined): string {
  if (!iso) return "not published";
  const t = Date.parse(iso.length === 10 ? `${iso}T00:00:00Z` : iso);
  if (Number.isNaN(t)) return iso;
  return new Date(t).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric", timeZone: "UTC" });
}

/** The strongest CVSS score, preferring NVD's own ("Primary") within the newest version. */
/**
 * Who scored a CVSS entry, in words. NVD names its own scores "Primary"; other scorers are identified by an email
 * address (shown as its domain, e.g. github.com) or, for many CVE Numbering Authorities, an opaque id (shown as CNA).
 */
export function scoredBy(m: Cvss): string {
  if (m.kind === "Primary" || m.source === "nvd@nist.gov") return "NVD";
  const s = m.source?.trim();
  if (!s) return m.kind ?? "—";
  if (/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(s)) return "CNA";
  return s.includes("@") ? s.slice(s.lastIndexOf("@") + 1) : s;
}

export function headlineCvss(metrics: Cvss[]): Cvss | null {
  if (!metrics.length) return null;
  const newest = metrics[0].version;
  const same = metrics.filter((m) => m.version === newest);
  return same.find((m) => m.kind === "Primary") ?? same[0];
}

/** Chip tone for a CVSS severity word. */
export const SEV_TONE: Record<string, string> = { CRITICAL: "danger", HIGH: "danger", MEDIUM: "warn", LOW: "", NONE: "" };

/** "Critical" from "CRITICAL". */
export const sevWord = (s: string) => s.charAt(0).toUpperCase() + s.slice(1).toLowerCase();

/** "2.0.1 to before 2.3.1", "up to 1.4 (inclusive)", "version 3.0", or "all versions listed". */
export function versionRange(a: Affected): string {
  if (a.version) return `version ${a.version}`;
  const from = a.from_including ? `from ${a.from_including}` : a.from_excluding ? `after ${a.from_excluding}` : "";
  const to = a.to_excluding ? `before ${a.to_excluding}` : a.to_including ? `up to ${a.to_including} (inclusive)` : "";
  if (from && to) return `${from} ${to}`;
  return from || to || "all versions (no range given)";
}

/** 0.944 → "94.4%". Near-certain or near-zero values keep two decimals and never read as a flat 100% or 0%. */
export function pct(x: number): string {
  const v = x * 100;
  if (v >= 99.95 && v < 100) return `${Math.min(99.99, Math.floor(v * 100) / 100).toFixed(2)}%`;
  if (v > 0 && v < 0.05) return `${Math.max(0.01, Math.ceil(v * 100) / 100).toFixed(2)}%`;
  return `${v.toFixed(1)}%`;
}
