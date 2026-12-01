import { useEffect, useRef, useState, type CSSProperties } from "react";
import { Mark } from "../ui/logo";
import { reducedNow } from "../ui/motion";
import { revealEnvironment } from "./EnvironmentCanvas";
import { MOTION } from "../ui/motionTokens";
import { IRIS, MARK_BOX, WHIP_TIP } from "../brand/mark.mjs";

/** The opening sequence on a repeat launch (condensed). The interface underneath is live from the first frame. */
export const STARTUP_MS = MOTION.startup;
/** The opening sequence on the first launch: the full introduction, played once. */
export const STARTUP_FIRST_MS = MOTION.startupFirst;
/** Length of the closing sequence. It stays inside the close watchdogs (1.5 s in the page, 2 s in Rust). */
export const SHUTDOWN_MS = MOTION.shutdown;

const INTRO_KEY = "steelwire.introSeen";
/** Has the full introduction been shown on this computer? (Storage can be unavailable: then every launch is condensed.) */
export function introSeen(): boolean {
  try {
    return localStorage.getItem(INTRO_KEY) === "1";
  } catch {
    return true;
  }
}
function markIntroSeen() {
  try {
    localStorage.setItem(INTRO_KEY, "1");
  } catch {
    /* nothing to remember with */
  }
}

type Phase = "play" | "skip" | "gone";

/**
 * The startup timeline, kept free of React and the DOM so it can be tested: lights up the environment as the display
 * opens, ends after `duration`, and lets the first key or click skip it. Returns a cleanup function.
 *
 * Once it has finished it is inert: no timers and no listeners remain. (A skip listener that outlived the sequence once
 * brought the invisible veil back on the first click after startup and left it over the whole window.)
 */
export function startupTimeline(o: {
  target: EventTarget;
  instant: boolean;
  reveal: (target: number, seconds: number) => void;
  setPhase: (p: Phase) => void;
  onDone: () => void;
  duration?: number;
}): () => void {
  const duration = o.duration ?? STARTUP_MS;
  const timers: ReturnType<typeof setTimeout>[] = [];
  let done = false;
  const stop = () => {
    timers.forEach((t) => clearTimeout(t));
    o.target.removeEventListener("keydown", skip);
    o.target.removeEventListener("pointerdown", skip);
  };
  const finish = () => {
    if (done) return;
    done = true;
    stop();
    o.setPhase("gone");
    o.onDone();
  };
  function skip() {
    if (done) return;
    o.target.removeEventListener("keydown", skip);
    o.target.removeEventListener("pointerdown", skip);
    o.reveal(1, 0.25);
    o.setPhase("skip");
    timers.push(setTimeout(finish, 180));
  }
  if (o.instant) {
    o.reveal(1, 0);
    finish();
    return stop;
  }
  // the environment brightens as the display opens (a fifth of the way in) and is fully up before the veil lifts
  timers.push(setTimeout(() => o.reveal(1, (duration * 0.55) / 1000), duration * 0.22));
  timers.push(setTimeout(finish, duration));
  o.target.addEventListener("keydown", skip);
  o.target.addEventListener("pointerdown", skip);
  return stop;
}

const pct = (v: number) => `${(v * 100).toFixed(2)}%`;
/** The iris's disc within the mark's box, for the light that glints across the glass (a round clip). */
const SHEEN: CSSProperties = {
  left: pct((IRIS.cx - IRIS.r - MARK_BOX.x) / MARK_BOX.w),
  top: pct((IRIS.cy - IRIS.r - MARK_BOX.y) / MARK_BOX.h),
  width: pct((2 * IRIS.r) / MARK_BOX.w),
  height: pct((2 * IRIS.r) / MARK_BOX.h),
};
/** The tip of the lower lid's whip of light, for its flare. */
const HEAD: CSSProperties = { left: pct((WHIP_TIP.x - MARK_BOX.x) / MARK_BOX.w), top: pct((WHIP_TIP.y - MARK_BOX.y) / MARK_BOX.h) };

/**
 * The opening sequence, played once per launch (never on workspace changes): the display powers on.
 *   the casing fades in from black → a bright line crosses the dark display and opens into the screen, CRT-style →
 *   the eye's steel lids draw out along a line and open, the globe iris rises into the opening, light glints across
 *   the glass and the tip of the lower lid's whip flares → STEELWIRE resolves letter by letter → the eye lifts away
 *   as the environment's ribbons brighten and the workspace rises into place.
 *
 * The first launch plays the full introduction; later launches a condensed version of the same sequence. It never
 * delays the app: everything underneath has been mounted and loading since the first frame, and a database error is
 * simply revealed when the veil lifts. A click or any key skips it; with reduced motion it doesn't play at all.
 * Only transform and opacity animate (compositor), so it stays smooth while the app initialises underneath.
 */
export function StartupSequence({ onDone }: { onDone: () => void }) {
  const [phase, setPhase] = useState<Phase>(() => (reducedNow() ? "gone" : "play"));
  const [first] = useState(() => !introSeen());
  const duration = first ? STARTUP_FIRST_MS : STARTUP_MS;
  const onDoneRef = useRef(onDone);
  onDoneRef.current = onDone;
  useEffect(() => {
    // the shell's own entrance (casing, deck, workspace) is timed from the same length
    document.documentElement.style.setProperty("--boot-ms", `${duration}ms`);
    return startupTimeline({
      target: window,
      instant: phase === "gone",
      reveal: revealEnvironment,
      setPhase,
      duration,
      onDone: () => {
        markIntroSeen();
        onDoneRef.current();
      },
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  if (phase === "gone") return null;
  const style = { "--boot-ms": `${duration}ms`, "--stagger": first ? "70ms" : "28ms" } as CSSProperties;
  return (
    <div className={`boot ${first ? "boot-first" : "boot-quick"} ${phase === "skip" ? "boot-skip" : ""}`} style={style} aria-hidden="true">
      <div className="boot-line" />
      <div className="boot-stage">
        <div className="boot-glow" />
        <div className="boot-emblem">
          <Mark size={190} wide />
          <div className="boot-scan-clip" style={SHEEN}><div className="boot-scan" /></div>
          <div className="boot-flare" style={HEAD} />
        </div>
        <div className="boot-words">
          <span className="wordmark">
            {"STEELWIRE".split("").map((c, i) => <span key={i} className="boot-letter chrome-text" style={{ "--i": i } as CSSProperties}>{c}</span>)}
          </span>
        </div>
      </div>
    </div>
  );
}

/**
 * The closing sequence, the counterpart of the opening: the workspace dims, the eye returns and closes, its lids
 * meeting in a line, then the display switches off like an old screen — it squashes to a bright line, the line shrinks to a
 * point of light, the point fades — and the casing fades away. Played only from the close handshake
 * (src/ui/windowChrome.ts), which caps it with a watchdog and always closes the window; Rust force-closes after 2 s.
 */
export function ShutdownSequence() {
  useEffect(() => {
    revealEnvironment(0, 0.5);
  }, []);
  return (
    <div className="shutdown" aria-hidden="true">
      <div className="shutdown-stage">
        <div className="shutdown-glow" />
        <div className="shutdown-emblem">
          <Mark size={170} wide />
        </div>
      </div>
      <div className="shutdown-flash" />
    </div>
  );
}
