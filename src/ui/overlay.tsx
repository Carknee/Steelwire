import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";

const FOCUSABLE = 'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/** Keep a mounted element around for `ms` after `open` becomes false so its exit animation can play. */
export function usePresence(open: boolean, ms = 220): { mounted: boolean; closing: boolean } {
  const [mounted, setMounted] = useState(open);
  const [closing, setClosing] = useState(false);
  useEffect(() => {
    if (open) {
      setMounted(true);
      setClosing(false);
      return;
    }
    if (!mounted) return;
    setClosing(true);
    const t = setTimeout(() => {
      setMounted(false);
      setClosing(false);
    }, ms);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, ms]);
  return { mounted, closing };
}

/** Focus management for dialogs and drawers: focus in, trap Tab, restore focus to the invoking control on close. */
export function useFocusTrap(ref: RefObject<HTMLElement | null>, active: boolean) {
  useEffect(() => {
    if (!active) return;
    const invoker = document.activeElement as HTMLElement | null;
    const root = ref.current;
    if (root) {
      const first = root.querySelector<HTMLElement>("[data-autofocus]") ?? root.querySelector<HTMLElement>(FOCUSABLE);
      (first ?? root).focus({ preventScroll: true });
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Tab" || !ref.current) return;
      const items = Array.from(ref.current.querySelectorAll<HTMLElement>(FOCUSABLE)).filter((el) => el.offsetParent !== null);
      if (items.length === 0) return e.preventDefault();
      const first = items[0];
      const last = items[items.length - 1];
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    };
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
      // Return focus to whatever opened the overlay; if that control is gone or was never focused, land on the main region.
      if (invoker && invoker !== document.body && document.contains(invoker)) invoker.focus({ preventScroll: true });
      else document.getElementById("main-content")?.focus({ preventScroll: true });
    };
  }, [active, ref]);
}

export function useEscape(onEscape: () => void, active = true) {
  useEffect(() => {
    if (!active) return;
    const h = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onEscape();
      }
    };
    document.addEventListener("keydown", h);
    return () => document.removeEventListener("keydown", h);
  }, [onEscape, active]);
}

export function Dialog({ open, onClose, title, children, danger, describedBy }: { open: boolean; onClose: () => void; title: string; children: ReactNode; danger?: boolean; describedBy?: string }) {
  const { mounted, closing } = usePresence(open, 200);
  const ref = useRef<HTMLDivElement>(null);
  useFocusTrap(ref, mounted && !closing);
  useEscape(onClose, mounted && !closing);
  if (!mounted) return null;
  // Portal to <body>: overlays must never depend on an ancestor's transform, overflow or stacking context.
  return createPortal(
    <div className={`modal ${closing ? "closing" : ""}`}>
      <div className="modal-scrim" onClick={onClose} />
      <div ref={ref} className={`modal-box ${danger ? "danger" : ""}`} role="dialog" aria-modal="true" aria-label={title} aria-describedby={describedBy} tabIndex={-1}>
        <h2>{title}</h2>
        {children}
      </div>
    </div>,
    document.body,
  );
}

/** Destructive-action confirmation. The safe choice is focused first and the destructive one is visually distinct. */
export function ConfirmDialog({ open, title, body, confirmLabel, onConfirm, onCancel, cancelLabel = "Cancel", danger = true }: { open: boolean; title: string; body: ReactNode; confirmLabel: string; onConfirm: () => void; onCancel: () => void; cancelLabel?: string; danger?: boolean }) {
  return (
    <Dialog open={open} onClose={onCancel} title={title} danger={danger} describedBy="confirm-body">
      <div id="confirm-body" className="muted" style={{ marginBottom: 18 }}>{body}</div>
      <div className="row" style={{ justifyContent: "flex-end" }}>
        <button className="btn" data-autofocus onClick={onCancel}>{cancelLabel}</button>
        <button className={`btn ${danger ? "danger solid" : "primary"}`} onClick={onConfirm}>{confirmLabel}</button>
      </div>
    </Dialog>
  );
}
