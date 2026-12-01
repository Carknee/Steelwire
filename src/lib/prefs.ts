/** Small per-computer UI preferences kept in localStorage. Storage can be unavailable, so every access is guarded. */

export function readJson<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw === null ? fallback : (JSON.parse(raw) as T);
  } catch {
    return fallback;
  }
}

export function writeJson(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    /* the setting then lasts for this session only */
  }
}

const BRIEFING_KEY = "steelwire.briefingOpen";
/** A phone-width window: the web interface on a phone (the desktop window is narrower than 1100 px only on a small screen). */
const isPhone = () => typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia("(max-width: 900px)").matches;
/**
 * Whether the News briefing card is expanded. Until you choose, it starts open on a computer and collapsed to its title
 * bar on a phone, where space is short. Remembered per browser.
 */
export const readBriefingOpen = () => readJson<boolean>(BRIEFING_KEY, !isPhone());
export const writeBriefingOpen = (v: boolean) => writeJson(BRIEFING_KEY, v);
