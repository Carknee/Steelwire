import { useEffect, useMemo, useState } from "react";
import { api, errMsg } from "../api";
import type { KevStatus, NewsSource, OllamaStatus, Settings } from "../types";
import type { StatusInputs } from "./status";

/**
 * Loads the real state behind the status pills and the boot screen. Every value is `null` until its own
 * check finishes; nothing here is simulated. Ollama is re-checked periodically because it can start or stop at any time.
 */
export function useSystemStatus(dataVersion: number, refreshing: { done: number; total: number } | null): StatusInputs {
  const [db, setDb] = useState<StatusInputs["db"]>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [feeds, setFeeds] = useState<NewsSource[] | null>(null);
  const [kev, setKev] = useState<KevStatus | null>(null);
  const [ollama, setOllama] = useState<OllamaStatus | null>(null);

  useEffect(() => {
    let live = true;
    api.getSettings().then(
      (s) => live && (setSettings(s), setDb({ ok: true })),
      (e) => live && setDb({ ok: false, error: errMsg(e) }),
    );
    api.newsSources().then((f) => live && setFeeds(f), () => live && setFeeds([]));
    api.kevStatus().then((k) => live && setKev(k), () => live && setKev({ entries: 0, catalog_version: null, date_released: null, synced_at: null, source_url: "" }));
    return () => {
      live = false;
    };
  }, [dataVersion]);

  useEffect(() => {
    let live = true;
    const check = () => api.ollamaStatus().then((o) => live && setOllama(o), () => live && setOllama({ reachable: false, url: "", models: [], error: "Status check failed" }));
    void check();
    const t = setInterval(check, 60_000);
    return () => {
      live = false;
      clearInterval(t);
    };
  }, [settings?.ollama_url, settings?.ollama_model]);

  // one stable object until something in it changes, so pages that read it don't re-render for nothing
  return useMemo(() => ({ db, feeds, refreshing, kev, ollama, settings }), [db, feeds, refreshing, kev, ollama, settings]);
}
