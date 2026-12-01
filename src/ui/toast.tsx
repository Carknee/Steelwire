import { createContext, useCallback, useContext, useMemo, useRef, useState, type ReactNode } from "react";
import { Icon, type IconName } from "./icons";

export type ToastKind = "ok" | "error" | "warn" | "info";
interface ToastItem { id: number; kind: ToastKind; title: string; text?: string; closing?: boolean }
interface ToastApi { ok: (title: string, text?: string) => void; error: (title: string, text?: string) => void; warn: (title: string, text?: string) => void; info: (title: string, text?: string) => void }

const ICON: Record<ToastKind, IconName> = { ok: "check-circle", error: "x-circle", warn: "alert", info: "info" };
/** Errors stay until dismissed so they cannot be missed; other messages leave after a readable interval. */
const AUTO_MS: Record<ToastKind, number | null> = { ok: 4500, info: 4500, warn: 8000, error: null };

const Ctx = createContext<ToastApi | null>(null);

export function useToast(): ToastApi {
  const c = useContext(Ctx);
  if (!c) throw new Error("ToastProvider missing");
  return c;
}

export function ToastProvider({ children }: { children: ReactNode }) {
  const [items, setItems] = useState<ToastItem[]>([]);
  const seq = useRef(0);
  const timers = useRef(new Map<number, ReturnType<typeof setTimeout>>());

  const dismiss = useCallback((id: number) => {
    const t = timers.current.get(id);
    if (t) clearTimeout(t);
    timers.current.delete(id);
    setItems((l) => l.map((x) => (x.id === id ? { ...x, closing: true } : x)));
    setTimeout(() => setItems((l) => l.filter((x) => x.id !== id)), 200);
  }, []);

  const arm = useCallback((id: number, kind: ToastKind) => {
    const ms = AUTO_MS[kind];
    if (ms) timers.current.set(id, setTimeout(() => dismiss(id), ms));
  }, [dismiss]);

  const push = useCallback((kind: ToastKind, title: string, text?: string) => {
    const id = ++seq.current;
    setItems((l) => [...l.slice(-4), { id, kind, title, text }]);
    arm(id, kind);
  }, [arm]);

  const api = useMemo<ToastApi>(() => ({ ok: (t, x) => push("ok", t, x), error: (t, x) => push("error", t, x), warn: (t, x) => push("warn", t, x), info: (t, x) => push("info", t, x) }), [push]);

  return (
    <Ctx.Provider value={api}>
      {children}
      <div className="toasts" aria-live="polite" aria-atomic="false">
        {items.map((t) => (
          <div
            key={t.id}
            className={`toast ${t.kind} ${t.closing ? "closing" : ""}`}
            role={t.kind === "error" ? "alert" : "status"}
            onMouseEnter={() => { const h = timers.current.get(t.id); if (h) { clearTimeout(h); timers.current.delete(t.id); } }}
            onMouseLeave={() => arm(t.id, t.kind)}
          >
            <Icon name={ICON[t.kind]} />
            <div className="t-body">
              <div className="t-title">{t.title}</div>
              {t.text && <div className="t-text">{t.text}</div>}
            </div>
            <button className="icon-btn" onClick={() => dismiss(t.id)} aria-label="Dismiss notification"><Icon name="close" /></button>
          </div>
        ))}
      </div>
    </Ctx.Provider>
  );
}
