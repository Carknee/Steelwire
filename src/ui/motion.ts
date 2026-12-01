import { useEffect, useState } from "react";

/** "system" follows the OS reduced-motion setting; "reduce" / "full" are explicit user overrides. */
export type MotionPref = "system" | "reduce" | "full";
const KEY = "steelwire.motion";

export function readPref(): MotionPref {
  try {
    const v = localStorage.getItem(KEY);
    return v === "reduce" || v === "full" ? v : "system";
  } catch {
    return "system";
  }
}

export function savePref(p: MotionPref) {
  try {
    if (p === "system") localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, p);
  } catch {
    /* storage may be unavailable; the setting then lasts for this session only */
  }
  applyPref(p);
}

/** Pure: should motion be reduced given a preference and the OS setting? */
export function resolveReduced(pref: MotionPref, osReduced: boolean): boolean {
  return pref === "reduce" || (pref === "system" && osReduced);
}

export function osPrefersReduced(): boolean {
  return typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export function applyPref(p: MotionPref) {
  const el = document.documentElement;
  if (p === "system") el.removeAttribute("data-motion");
  else el.setAttribute("data-motion", p);
}

export function reducedNow(): boolean {
  return resolveReduced(readPref(), osPrefersReduced());
}

export function useMotionPref(): [MotionPref, (p: MotionPref) => void] {
  const [pref, setPref] = useState<MotionPref>(readPref);
  useEffect(() => applyPref(pref), [pref]);
  return [
    pref,
    (p) => {
      savePref(p);
      setPref(p);
    },
  ];
}

