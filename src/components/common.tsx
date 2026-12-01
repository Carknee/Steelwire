import { useState, type ReactNode } from "react";
import { Icon, type IconName } from "../ui/icons";
import { EmptyEye } from "./art";
import { ConfirmDialog } from "../ui/overlay";

const NOTICE_ICON: Record<"error" | "info" | "ok" | "warn", IconName> = { error: "x-circle", info: "info", ok: "check-circle", warn: "alert" };

/** Icon + text, so meaning never depends on colour alone. */
export function Notice({ kind = "info", children, onClose }: { kind?: "error" | "info" | "ok" | "warn"; children: ReactNode; onClose?: () => void }) {
  return (
    <div className={`notice ${kind}`} role={kind === "error" ? "alert" : "status"}>
      <Icon name={NOTICE_ICON[kind]} />
      <div className="grow">{children}</div>
      {onClose && (
        <button className="icon-btn" onClick={onClose} aria-label="Dismiss" style={{ width: 22, height: 22 }}>
          <Icon name="close" size={14} />
        </button>
      )}
    </div>
  );
}

export function Loading({ label = "Loading…" }: { label?: string }) {
  return (
    <div className="loading" role="status">
      <span className="spinner" /> {label}
    </div>
  );
}

export function Empty({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="empty">
      <EmptyEye className="empty-mark" />
      <strong>{title}</strong>
      {children}
    </div>
  );
}

/**
 * Destructive control. With `dialog` it opens a proper confirmation dialog (safe choice focused first);
 * without it, a compact inline two-step for small reversible-ish actions.
 */
export function ConfirmButton({ label, confirmLabel = "Confirm", onConfirm, className = "btn danger sm", disabled, dialog }: { label: string; confirmLabel?: string; onConfirm: () => void; className?: string; disabled?: boolean; dialog?: { title: string; body: ReactNode } }) {
  const [armed, setArmed] = useState(false);
  if (dialog) {
    return (
      <>
        <button className={className} disabled={disabled} onClick={() => setArmed(true)}>{label}</button>
        <ConfirmDialog open={armed} title={dialog.title} body={dialog.body} confirmLabel={confirmLabel} onCancel={() => setArmed(false)} onConfirm={() => { setArmed(false); onConfirm(); }} />
      </>
    );
  }
  if (!armed) {
    return (
      <button className={className} disabled={disabled} onClick={() => setArmed(true)}>
        {label}
      </button>
    );
  }
  return (
    <span className="row" style={{ gap: 6 }}>
      <button className={className} onClick={() => { setArmed(false); onConfirm(); }} autoFocus>
        {confirmLabel}
      </button>
      <button className="btn ghost sm" onClick={() => setArmed(false)}>
        Cancel
      </button>
    </span>
  );
}
