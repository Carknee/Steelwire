import { useEffect, useState } from "react";

/**
 * The current local date and time as the clock shows them, in the system's locale, time zone and daylight-saving rules
 * (Intl uses the operating system's settings; nothing is fetched). Pure, so it can be tested with any date.
 * en-US: { long: "Sunday, November 8", short: "Sun, Nov 8", time: "8:21 PM" }.
 */
export function formatClock(d: Date, locale?: string) {
  return {
    long: new Intl.DateTimeFormat(locale, { weekday: "long", month: "long", day: "numeric" }).format(d),
    short: new Intl.DateTimeFormat(locale, { weekday: "short", month: "short", day: "numeric" }).format(d),
    time: new Intl.DateTimeFormat(locale, { hour: "numeric", minute: "2-digit" }).format(d),
  };
}

/** Milliseconds until the next minute begins (plus a small margin so the update lands just after it). */
export function msToNextMinute(now: number): number {
  return 60_000 - (now % 60_000) + 25;
}

/**
 * The live clock in the title bar: SUNDAY, NOVEMBER 8 · 8:21 PM.
 *
 * Cheap by construction: it renders only itself, once a minute, on a timer aimed at the next minute boundary (no
 * polling, no per-second work). Timers can drift or pause while the computer sleeps, so it also re-syncs whenever the
 * window becomes visible or focused again; a system clock or time-zone change is picked up the same way.
 * The text is uppercase by style; screen readers get the full date and time once, not every minute.
 */
export function Clock() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    let timer = 0;
    const tick = () => {
      setNow(new Date());
      window.clearTimeout(timer);
      timer = window.setTimeout(tick, msToNextMinute(Date.now()));
    };
    timer = window.setTimeout(tick, msToNextMinute(Date.now()));
    const resync = () => { if (document.visibilityState === "visible") tick(); };
    document.addEventListener("visibilitychange", resync);
    window.addEventListener("focus", resync);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", resync);
      window.removeEventListener("focus", resync);
    };
  }, []);
  const f = formatClock(now);
  return (
    <time className="clock" dateTime={now.toISOString()} aria-label={`${f.long}, ${f.time}`}>
      <span className="clock-date clock-long" aria-hidden="true">{f.long}</span>
      <span className="clock-date clock-short" aria-hidden="true">{f.short}</span>
      <span className="clock-sep" aria-hidden="true">·</span>
      <span className="clock-time" aria-hidden="true">{f.time}</span>
    </time>
  );
}
