import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen as tauriListen } from "@tauri-apps/api/event";

/** Overridable in tests; the dev preview (vite) installs a mock Tauri backend instead of talking to a server. */
export const env = { dev: import.meta.env.DEV };

export const hasTauri = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** True in the browser version that Steelwire's local web server hands out (no desktop window around it). */
export const isWeb = () => !hasTauri() && !env.dev;

/**
 * Call a backend command. In the desktop app this is Tauri's own channel; in the browser it is a POST to the local
 * server, which runs the very same functions. Errors are plain strings either way.
 */
export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isWeb()) return tauriInvoke<T>(cmd, args);
  let res: Response;
  try {
    res = await fetch(`/api/invoke/${encodeURIComponent(cmd)}`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(args ?? {}),
      credentials: "same-origin",
    });
  } catch {
    throw "Lost contact with Steelwire. Is it still running on this computer?";
  }
  if (res.status === 401) throw "This browser is no longer signed in. Open the link from Steelwire again (Settings, Remote Access).";
  let body: { ok?: T; err?: string };
  try {
    body = await res.json();
  } catch {
    throw `Unexpected answer from Steelwire (HTTP ${res.status}).`;
  }
  if (typeof body.err === "string") throw body.err;
  return body.ok as T;
}

// One shared server-sent-events connection for every listener (the browser reconnects it automatically).
let source: EventSource | null = null;
const listeners = new Map<string, Set<(payload: unknown) => void>>();

function ensureSource() {
  if (source) return;
  source = new EventSource("/api/events");
}

/** Listen for backend events (real news-refresh progress and completion). */
export async function listen<T>(name: string, cb: (e: { payload: T }) => void): Promise<() => void> {
  if (!isWeb()) return tauriListen<T>(name, cb);
  ensureSource();
  const handler = (m: MessageEvent) => {
    try {
      cb({ payload: JSON.parse(m.data) as T });
    } catch {
      /* ignore a malformed event */
    }
  };
  source!.addEventListener(name, handler as EventListener);
  const set = listeners.get(name) ?? new Set();
  set.add(handler as never);
  listeners.set(name, set);
  return () => {
    source?.removeEventListener(name, handler as EventListener);
    set.delete(handler as never);
    if ([...listeners.values()].every((s) => s.size === 0)) {
      source?.close();
      source = null;
    }
  };
}

/** Open an article or reference in a new browser tab (desktop uses the system browser via the backend instead). */
export function openLink(url: string) {
  if (/^https?:\/\//i.test(url)) window.open(url, "_blank", "noopener,noreferrer");
}

export async function webInfo(): Promise<{ headless: boolean; version: string; read_only?: boolean }> {
  const res = await fetch("/api/info", { credentials: "same-origin" });
  if (!res.ok) throw new Error(String(res.status));
  return res.json();
}

let readOnly: Promise<boolean> | null = null;
/**
 * Is this a read-only remote session (Steelwire opened from another device through its private-network name)? The server
 * enforces it; the page only uses it to disable or hide what would be refused. Always false in the desktop window and
 * in a browser on this computer.
 */
export function readOnlySession(): Promise<boolean> {
  if (!isWeb()) return Promise.resolve(false);
  readOnly ??= webInfo().then((i) => !!i.read_only, () => false);
  return readOnly;
}

/** Stop Steelwire (only offered when the browser is the only interface). */
export async function webQuit(): Promise<void> {
  await fetch("/api/quit", { method: "POST", headers: { "content-type": "application/json" }, credentials: "same-origin" });
}
