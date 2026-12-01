// The live clock: local date and time in the system's format, updated on the minute without polling.
import { describe, expect, it } from "vitest";
import { formatClock, msToNextMinute } from "../src/ui/Clock";

describe("clock", () => {
  it("shows the full date and the time in the local format", () => {
    const f = formatClock(new Date(2026, 10, 8, 20, 21, 5), "en-US");
    expect(f.long).toBe("Sunday, November 8");
    expect(f.short).toBe("Sun, Nov 8");
    expect(f.time).toMatch(/^8:21\s?PM$/);
  });
  it("follows the locale's own conventions (24-hour where that is the norm)", () => {
    expect(formatClock(new Date(2026, 10, 8, 20, 21), "en-GB").time).toBe("20:21");
  });
  it("uses local time, so a daylight-saving change is reflected without any extra logic", () => {
    // the same local wall-clock hour is shown on both sides of a change in the UTC offset
    expect(formatClock(new Date(2026, 2, 1, 9, 0), "en-US").time).toMatch(/^9:00/);
    expect(formatClock(new Date(2026, 6, 1, 9, 0), "en-US").time).toMatch(/^9:00/);
  });
  it("waits until just after the next minute boundary, never longer than a minute", () => {
    expect(msToNextMinute(60_000 * 1000)).toBe(60_025);
    expect(msToNextMinute(60_000 * 1000 + 59_990)).toBe(35);
    for (const t of [0, 1, 29_999, 59_999]) expect(msToNextMinute(t)).toBeLessThanOrEqual(60_025);
  });
});
