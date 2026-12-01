import { describe, expect, it } from "vitest";
import { statusLabel, timeAgo } from "../src/lib/format";

describe("timeAgo", () => {
  const now = Date.parse("2026-10-23T12:00:00Z");
  it("formats recent times", () => {
    expect(timeAgo("2026-10-23T11:59:50Z", now)).toBe("just now");
    expect(timeAgo("2026-10-23T11:30:00Z", now)).toBe("30m ago");
    expect(timeAgo("2026-10-23T07:00:00Z", now)).toBe("5h ago");
    expect(timeAgo("2026-10-20T12:00:00Z", now)).toBe("3d ago");
  });
  it("handles missing, invalid and future values", () => {
    expect(timeAgo(null, now)).toBe("never");
    expect(timeAgo("garbage", now)).toBe("unknown");
    expect(timeAgo("2026-10-24T12:00:00Z", now)).toBe("just now");
  });
});

describe("helpers", () => {
  it("labels statuses", () => expect(statusLabel("in_progress")).toBe("In Progress"));
});
