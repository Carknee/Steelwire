/** Pure helpers for the in-app "quick read" of a news article. */

const ABBREV = /\b(?:Inc|Corp|Ltd|Co|vs|etc|e\.g|i\.e|U\.S|U\.K|Mr|Mrs|Ms|Dr|St|No|approx)\.$/i;

/** Split text into sentences without breaking on common abbreviations ("U.S.", "Inc.", "e.g."). */
export function sentences(text: string): string[] {
  const flat = text.replace(/\s+/g, " ").trim();
  if (!flat) return [];
  const raw = flat.split(/(?<=[.!?])\s+(?=[A-Z0-9“"'(\[])/);
  const out: string[] = [];
  for (const piece of raw) {
    const last = out[out.length - 1];
    if (last && (ABBREV.test(last) || /\b[A-Z]\.$/.test(last))) out[out.length - 1] = `${last} ${piece}`;
    else out.push(piece);
  }
  return out;
}

/** The first sentences that fit in `maxChars` (at least one, trimmed at a word boundary if it alone is too long). */
export function leadSentences(text: string, maxChars = 320): string {
  const list = sentences(text);
  if (list.length === 0) return "";
  let out = "";
  for (const s of list) {
    if (out && out.length + 1 + s.length > maxChars) break;
    out = out ? `${out} ${s}` : s;
  }
  if (out.length > maxChars) {
    const cut = out.slice(0, maxChars);
    out = `${cut.slice(0, Math.max(cut.lastIndexOf(" "), maxChars - 40)).trimEnd()}…`;
  }
  return out;
}
