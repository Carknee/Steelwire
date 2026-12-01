import { useState } from "react";
import { api, errMsg } from "../api";

/** Write-only API key control. The key goes straight to the OS credential store; it is never shown again. */
export function KeyForm({ service, configured, onChanged, onError, placeholder }: { service: "nvd"; configured: boolean; onChanged: () => void; onError: (m: string) => void; placeholder: string }) {
  const [v, setV] = useState("");
  const [busy, setBusy] = useState(false);
  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    try {
      await fn();
      setV("");
      onChanged();
    } catch (e) {
      onError(errMsg(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <form className="row" style={{ gap: 6 }} onSubmit={(e) => { e.preventDefault(); if (v.trim()) void run(() => api.setApiKey(service, v)); }}>
      <input type="password" autoComplete="off" spellCheck={false} value={v} onChange={(e) => setV(e.target.value)} placeholder={configured ? "Key saved — paste a new one to replace" : placeholder} style={{ width: 230 }} aria-label={`${service} API key`} />
      <button className="btn sm" disabled={busy || !v.trim()}>{configured ? "Replace" : "Save Key"}</button>
      {configured && <button type="button" className="btn ghost sm" disabled={busy} onClick={() => void run(() => api.clearApiKey(service))}>Remove</button>}
    </form>
  );
}
