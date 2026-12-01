import { type ReactNode } from "react";
import { Icon } from "./icons";
import { useToast } from "./toast";

/** Accessible on/off switch (role="switch"). */
export function Toggle({ checked, onChange, label, disabled }: { checked: boolean; onChange: (v: boolean) => void; label: string; disabled?: boolean }) {
  return <button type="button" role="switch" aria-checked={checked} aria-label={label} disabled={disabled} className="toggle" onClick={() => onChange(!checked)} />;
}

/** `value` is 0..1 and must be REAL progress; omit it for an honest indeterminate bar. */
export function Progress({ value, done, label }: { value?: number; done?: boolean; label: string }) {
  const indet = value === undefined;
  const pct = indet ? undefined : Math.round(Math.min(1, Math.max(0, value)) * 100);
  return (
    <div className={`progress ${done ? "done" : ""} ${indet ? "indeterminate" : ""}`} role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct} style={indet ? undefined : ({ "--p": String((pct ?? 0) / 100) } as React.CSSProperties)}>
      <i />
    </div>
  );
}

export function SkeletonRows({ n = 5 }: { n?: number }) {
  return (
    <div aria-hidden="true" role="presentation">
      {Array.from({ length: n }).map((_, i) => (
        <div className="skel-row" key={i}>
          <div className="skel" style={{ height: 15, width: `${62 + ((i * 11) % 30)}%` }} />
          <div className="skel" style={{ height: 11, width: "28%" }} />
          <div className="skel" style={{ height: 11, width: `${80 - ((i * 7) % 22)}%` }} />
        </div>
      ))}
    </div>
  );
}

export function Expand({ open, children, id }: { open: boolean; children: ReactNode; id?: string }) {
  return (
    <div className="expand" data-open={open} id={id} aria-hidden={!open} inert={!open}>
      <div>{children}</div>
    </div>
  );
}

/** Technical string that is selectable and copies on button press. */
export function CopyValue({ value, className = "" }: { value: string; className?: string }) {
  const toast = useToast();
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(value);
      toast.ok("Copied", value.length > 60 ? `${value.slice(0, 60)}…` : value);
    } catch {
      toast.warn("Could not copy", "Select the text and press Ctrl+C instead.");
    }
  };
  return (
    <span className="row" style={{ gap: 6, display: "inline-flex" }}>
      <span className={`value ${className}`}>{value}</span>
      <button className="icon-btn" onClick={() => void copy()} aria-label={`Copy ${value}`} style={{ width: 24, height: 24 }}>
        <Icon name="copy" />
      </button>
    </span>
  );
}
