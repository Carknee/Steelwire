import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { call, env, hasTauri, isWeb, listen, openLink, readOnlySession } from "../src/transport";

class FakeEventSource {
  static last: FakeEventSource | null = null;
  handlers = new Map<string, ((m: { data: string }) => void)[]>();
  closed = false;
  constructor(public url: string) {
    FakeEventSource.last = this;
  }
  addEventListener(name: string, h: (m: { data: string }) => void) {
    this.handlers.set(name, [...(this.handlers.get(name) ?? []), h]);
  }
  removeEventListener(name: string, h: (m: { data: string }) => void) {
    this.handlers.set(name, (this.handlers.get(name) ?? []).filter((x) => x !== h));
  }
  close() {
    this.closed = true;
  }
  emit(name: string, data: unknown) {
    (this.handlers.get(name) ?? []).forEach((h) => h({ data: JSON.stringify(data) }));
  }
}

const reply = (status: number, body: unknown) => Promise.resolve({ status, json: () => Promise.resolve(body) } as Response);

describe("browser transport (the local web interface)", () => {
  beforeEach(() => {
    env.dev = false;
    vi.stubGlobal("window", { open: vi.fn() });
    vi.stubGlobal("EventSource", FakeEventSource);
  });
  afterEach(() => {
    env.dev = true;
    vi.unstubAllGlobals();
    FakeEventSource.last = null;
  });

  it("is web mode only without Tauri and outside the dev preview", () => {
    expect(hasTauri()).toBe(false);
    expect(isWeb()).toBe(true);
    env.dev = true;
    expect(isWeb()).toBe(false);
    vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
    env.dev = false;
    expect(isWeb()).toBe(false);
  });

  it("posts the command with JSON arguments and unwraps the answer", async () => {
    const f = vi.fn().mockReturnValue(reply(200, { ok: { total: 3 } }));
    vi.stubGlobal("fetch", f);
    expect(await call("list_articles", { filter: { limit: 5 } })).toEqual({ total: 3 });
    const [url, init] = f.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/api/invoke/list_articles");
    expect(init.method).toBe("POST");
    expect(JSON.parse(init.body as string)).toEqual({ filter: { limit: 5 } });
    expect(init.credentials).toBe("same-origin");
    await call("get_settings");
    expect(JSON.parse((f.mock.calls[1] as [string, RequestInit])[1].body as string)).toEqual({});
  });

  it("rejects with the backend's plain error text, like a rejected desktop call", async () => {
    vi.stubGlobal("fetch", vi.fn().mockReturnValue(reply(200, { err: "That does not look like an indicator" })));
    await expect(call("parse_indicator", { raw: "x" })).rejects.toBe("That does not look like an indicator");
  });

  it("explains a lost session, a dead server and a garbled answer in plain words", async () => {
    vi.stubGlobal("fetch", vi.fn().mockReturnValue(reply(401, "no")));
    await expect(call("get_settings")).rejects.toMatch(/no longer signed in/);
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new TypeError("Failed to fetch")));
    await expect(call("get_settings")).rejects.toMatch(/Lost contact with Steelwire/);
    vi.stubGlobal("fetch", vi.fn().mockReturnValue(Promise.resolve({ status: 502, json: () => Promise.reject(new Error("bad")) })));
    await expect(call("get_settings")).rejects.toMatch(/HTTP 502/);
  });

  it("delivers server-sent events by name and closes the connection when the last listener leaves", async () => {
    const got: unknown[] = [];
    const off1 = await listen<{ done: number }>("news-progress", (e) => got.push(e.payload));
    const off2 = await listen<number>("news-updated", (e) => got.push(e.payload));
    const es = FakeEventSource.last!;
    expect(es.url).toBe("/api/events");
    es.emit("news-progress", { done: 2 });
    es.emit("news-updated", 7);
    expect(got).toEqual([{ done: 2 }, 7]);
    off1();
    expect(es.closed).toBe(false);
    off2();
    expect(es.closed).toBe(true);
  });

  it("opens only http(s) links, in a new tab without opener access", () => {
    openLink("https://example.com/a");
    openLink("javascript:alert(1)");
    openLink("file:///c:/windows");
    const open = (globalThis as unknown as { window: { open: ReturnType<typeof vi.fn> } }).window.open;
    expect(open).toHaveBeenCalledTimes(1);
    expect(open).toHaveBeenCalledWith("https://example.com/a", "_blank", "noopener,noreferrer");
  });

  it("learns from the server whether this is a read-only remote session, asking once", async () => {
    const fetchMock = vi.fn(() => Promise.resolve({ ok: true, json: () => Promise.resolve({ headless: false, version: "0.1.0", read_only: true }) } as Response));
    vi.stubGlobal("fetch", fetchMock);
    expect(await readOnlySession()).toBe(true);
    expect(await readOnlySession()).toBe(true);
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(fetchMock).toHaveBeenCalledWith("/api/info", { credentials: "same-origin" });
  });
});
