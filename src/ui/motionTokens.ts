/**
 * The motion system's durations for script-driven motion, mirroring the CSS tokens in src/styles/tokens.css
 * (a test keeps the shared values equal). Keep every animation on these steps so speeds feel intentional.
 */
export const MOTION = {
  instant: 90,
  fast: 140,
  base: 240, // the outgoing workspace's exit
  slow: 420, // the incoming workspace, the verdict
  scene: 900, // environment glides between workspaces
  startup: 1900, // the opening sequence on a repeat launch (condensed)
  startupFirst: 3400, // the opening sequence on the first launch (the full introduction)
  shutdown: 1000, // the closing sequence (inside the 1.5 s page watchdog and the 2 s Rust force-close)
  ambientFps: 30,
} as const;
