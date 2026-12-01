// Types for the brand module (src/brand/mark.mjs), which stays plain JS so the Node asset generator can import it.
type Colors = { id?: string; accent?: string; glow?: string; themed?: boolean };
export declare const PALETTE: {
  graphite: string;
  shade: string;
  caseInk: string;
  night: string;
  aqua: string;
  glow: string;
  deep: string;
  chrome: string;
  crimson: string;
};
export declare const ICON_LIGHT: { accent: string; glow: string };
export declare const IRIS: { cx: number; cy: number; r: number };
export declare const MARK_BOX: { x: number; y: number; w: number; h: number };
export declare const WHIP_TIP: { x: number; y: number };
export declare const MERIDIAN_STEP: number;
export declare function irisPaths(opts?: { spin?: number; level?: number }): { meridians: string };
export declare function markIris(opts?: Colors & { level?: number; spin?: number }): string;
export declare function markLidUpper(opts?: { id?: string; level?: number }): string;
export declare function markLidLower(opts?: { id?: string; accent?: string; glow?: string; level?: number }): string;
export declare function markFull(opts?: Colors & { spin?: number }): string;
export declare function markSmall(opts?: Colors): string;
export declare function markMicro(opts?: { id?: string; accent?: string; glow?: string }): string;
export declare function markMono(opts?: { bg?: string }): string;
export declare function appIcon(size: number): string;
export declare function touchIcon(size?: number): string;
export declare function markDocument(variant: "full" | "small" | "micro" | "mono", size?: number): string;
