import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { reducedNow } from "./motion";

/** Full screen or maximized: square the frame corners (the cut-corner frame would otherwise leave transparent slivers at the screen edge). */
export function markMaximized(max: boolean) {
  document.documentElement.toggleAttribute("data-max", max);
}

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
let switching = false;

/** The steps of the full-screen switch, in ms (styles/shell.css, html[data-fs]). */
const TO_BLACK_MS = 200;
const VANISH_MS = 150;
const REAPPEAR_MS = 150;
const RISE_MS = 400;
const APPEAR_MS = 320;
/** The next frame, or 50 ms if none comes (a cloaked window may not be drawing). */
const nextFrame = () =>
  new Promise<void>((r) => {
    const t = setTimeout(r, 50);
    requestAnimationFrame(() => {
      clearTimeout(t);
      r();
    });
  });
const frames = async (n: number) => {
  for (let i = 0; i < n; i++) await nextFrame();
};

/**
 * Resolves once the page has settled at a new size: when no further resize has come for a moment after the first
 * (Windows can resize a window more than once on its way into full screen), after `noneMs` if no resize comes at all,
 * or after a cap.
 */
function settledSize(noneMs: number): { done: Promise<void>; cancel: () => void } {
  let quiet: ReturnType<typeof setTimeout> | undefined;
  let cancel = () => {};
  const done = new Promise<void>((resolve) => {
    const finish = () => {
      cancel();
      resolve();
    };
    const cap = setTimeout(finish, 1000);
    const none = setTimeout(finish, noneMs);
    const onResize = () => {
      clearTimeout(none);
      clearTimeout(quiet);
      quiet = setTimeout(finish, 120);
    };
    window.addEventListener("resize", onResize);
    cancel = () => {
      clearTimeout(cap);
      clearTimeout(none);
      clearTimeout(quiet);
      window.removeEventListener("resize", onResize);
    };
  });
  return { done, cancel };
}

/** Run a window change that may resize the page, and wait until the page has settled and drawn at its new size. */
async function resizing(change: () => Promise<unknown>, noneMs: number) {
  const size = settledSize(noneMs);
  try {
    await change();
    await size.done;
    await frames(3);
  } finally {
    size.cancel();
  }
}

/**
 * Enter or leave full screen through black, so the resize itself (which Windows draws in steps) never shows:
 *   the display fades to black → the black window fades away → Windows changes its size while the window is cloaked →
 *   entering full screen, the screen fades to black and the display comes up; leaving it, the window fades straight back
 *   in as itself (a black rectangle fading in over the windows behind it would read as a grey box).
 * Opacity only (styles/shell.css, html[data-fs]); instant with reduced motion. Presses during a switch are ignored.
 *
 * The window's drop shadow (and the thin border Windows 11 draws with it) belongs to the window, not the page: while
 * the page is invisible it would hang on screen as an empty box. So it is off whenever the window is invisible or full
 * screen, and is switched only while the window is solid black or cloaked, because switching it also moves the page's
 * edge by a few pixels (Windows reserves a resize border beside a shadowed window).
 */
async function switchFullscreen(on: boolean) {
  if (!inTauri || switching) return;
  const w = getCurrentWindow();
  const shadow = (enable: boolean) => w.setShadow(enable).catch(() => {});
  // while Windows changes the window's size it can show things that aren't the page (a grey stand-in, a frame, a
  // half-drawn frame), so the window is cloaked for that moment: on the taskbar and focused, but not drawn at all
  // (commands::window_cloak, which also shows it again by itself if this never does)
  const cloak = (cloaked: boolean) => invoke("window_cloak", { cloaked }).catch(() => {});
  if (reducedNow()) {
    await shadow(!on);
    return w.setFullscreen(on);
  }
  switching = true;
  const root = document.documentElement;
  try {
    root.dataset.fs = "black";
    await wait(TO_BLACK_MS + 20);
    if (on) await resizing(() => shadow(false), 200);
    root.dataset.fs = "gone";
    await wait(VANISH_MS + 20);
    await cloak(true);
    try {
      await resizing(() => w.setFullscreen(on), 600);
      // back to a window: its shadow returns now, while nothing of it can be seen (it moves the page's edge a little)
      if (!on) {
        await resizing(() => shadow(true), 200);
        root.dataset.fs = "clear";
        await frames(2);
        // the fade starts just before the window is shown, so its frame never shows around an empty window
        root.dataset.fs = "appear";
      }
    } finally {
      await cloak(false);
    }
    if (on) {
      await frames(2);
      // full screen: the screen darkens to black, then the display comes up
      root.dataset.fs = "back";
      await wait(REAPPEAR_MS + 20);
      root.dataset.fs = "rise";
      await wait(RISE_MS);
    } else {
      // a window: it fades straight back in as itself (started above)
      await wait(APPEAR_MS);
    }
  } finally {
    delete root.dataset.fs;
    switching = false;
  }
}

/** Thin wrappers over the window API. Each is a no-op outside Tauri (browser preview). */
export const windowApi = {
  minimize: () => (inTauri ? getCurrentWindow().minimize() : Promise.resolve()),
  toggleMaximize: () => (inTauri ? getCurrentWindow().toggleMaximize() : Promise.resolve()),
  close: () => (inTauri ? getCurrentWindow().close() : Promise.resolve()),
  isMaximized: () => (inTauri ? getCurrentWindow().isMaximized() : Promise.resolve(false)),
  isFullscreen: () => (inTauri ? getCurrentWindow().isFullscreen() : Promise.resolve(false)),
  setFullscreen: (on: boolean) => switchFullscreen(on),
  async toggleFullscreen() {
    if (!inTauri) return;
    await switchFullscreen(!(await getCurrentWindow().isFullscreen()));
  },
  async onResized(cb: () => void): Promise<() => void> {
    return inTauri ? getCurrentWindow().onResized(cb) : () => {};
  },
};

/** What can be clicked or typed into: pressing these never drags the window. */
const CONTROLS = "button, a, input, select, textarea, label, summary, [role='button'], [contenteditable='true'], .ws-nav, .gsearch";

/** Is this press on the casing (the deck along the top, the status strip, the frame round the display) rather than a control? */
export function isDragZone(target: EventTarget | null): boolean {
  if (!(target instanceof Element) || target.closest(CONTROLS)) return false;
  return !!target.closest(".titlebar, .statusbar") || target.classList.contains("chassis") || target.classList.contains("chassis-inner");
}

/**
 * Drag the window from any part of the casing that is not a control: the eye, the wordmark, the clock, the gaps in
 * the deck, the status strip, the frame. Double-click maximizes or restores (or leaves full screen). Tauri's
 * `data-tauri-drag-region` only reacts when the press lands on the marked element itself, never on anything inside it,
 * which left only a few thin strips that dragged. Returns a cleanup function; does nothing outside the desktop app.
 */
export function installWindowDrag(root: HTMLElement): () => void {
  if (!inTauri) return () => {};
  const down = (e: MouseEvent) => {
    if (e.button !== 0 || !isDragZone(e.target)) return;
    e.preventDefault();
    const w = getCurrentWindow();
    if (e.detail === 2) void w.isFullscreen().then((f) => (f ? switchFullscreen(false) : w.toggleMaximize()));
    else void w.startDragging();
  };
  root.addEventListener("mousedown", down);
  return () => root.removeEventListener("mousedown", down);
}

export interface CloseHooks {
  /** Play the brief exit transition. Must always resolve. */
  playExit: () => Promise<void>;
}

/**
 * Reliable close handshake:
 *  - with reduced motion: do nothing special (native close, no delay);
 *  - otherwise intercept ONCE, play the short exit (capped by a watchdog), then destroy();
 *  - duplicate close requests during the handshake are swallowed;
 *  - if anything fails the window is still closed, never left hanging.
 * Database writes are committed as they happen; the Rust side also checkpoints the WAL on exit.
 */
/** The page closes the window itself after this long, whatever the closing sequence is doing (Rust force-closes at 2 s). */
export const CLOSE_WATCHDOG_MS = 1500;

export async function installCloseHandshake(hooks: CloseHooks): Promise<() => void> {
  if (!inTauri) return () => {};
  const w = getCurrentWindow();
  let closing = false;
  return w.onCloseRequested(async (ev) => {
    if (closing) {
      ev.preventDefault();
      return;
    }
    if (reducedNow()) return; // native close proceeds immediately
    ev.preventDefault();
    closing = true;
    try {
      await Promise.race([hooks.playExit(), new Promise<void>((r) => setTimeout(r, CLOSE_WATCHDOG_MS))]);
    } catch {
      /* fall through: closing must never fail because an animation did */
    }
    try {
      await w.destroy();
    } catch {
      closing = false;
    }
  });
}
