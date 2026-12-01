/**
 * STEELWIRE environment: "Light ribbons", an original procedural WebGL2 scene drawn inside Steelwire's display, in the same
 * language as the mark (src/brand/mark.mjs): the whip of light that runs off the eye's lower lid.
 *
 *  - three translucent gel ribbons of aqua light flowing slowly through the lower part of the display; each has a
 *    bright rim, a translucent body and a specular glint, and narrows and widens as if it were twisting
 *  - a few soft bokeh orbs drifting slowly upward
 *  - a deep night gradient, with the upper display (where you read) left calm and dark
 *
 * While a lookup runs, pulses of light travel along the ribbons. Startup brightens the scene as the display
 * powers on; shutdown dims it before the screen switches off.
 *
 * Every workspace frames the ribbons differently (see PRESETS); switching workspace glides between them. Nothing here
 * loads an image: it is all code, editable, tiny and resolution independent.
 *
 * Quality and cost: one full-screen pass at full device resolution; ribbon edges are anti-aliased analytically from
 * their own screen-space derivative and sized in CSS pixels, so they stay crisp at any display scaling. Drawn on the
 * shared ambient clock: at most 30 frames a second (20 when the window is not focused), nothing while the window is
 * hidden, and a single still frame when motion is reduced.
 */

export type SceneName = "news" | "cve" | "settings";

interface Preset {
  base: number; // where the ribbons cross the middle of the display, as a fraction of its height from the bottom
  tilt: number; // how much they rise from left to right (fraction of the height across the full width)
  amp: number; // how much they wave (fraction of the height)
  width: number; // ribbon width, CSS px
  glow: number; // overall strength
}

export const PRESETS: Record<SceneName, Preset> = {
  // News: the ribbons sweep up across the lower display, under the headlines
  news: { base: 0.24, tilt: 0.24, amp: 0.05, width: 46, glow: 1.0 },
  // CVE Lookup: lower, flatter and quieter, so long results read calmly
  cve: { base: 0.15, tilt: 0.16, amp: 0.035, width: 38, glow: 0.75 },
  // Settings: higher and broader, slow and soft
  settings: { base: 0.3, tilt: 0.1, amp: 0.06, width: 56, glow: 0.65 },
};

const KEYS = Object.keys(PRESETS.news) as (keyof Preset)[];

/** Pure: frame budget in ms for the current conditions, or null when nothing should be drawn. */
export function frameBudget(opts: { hidden: boolean; focused: boolean; reduced: boolean }): number | null {
  if (opts.hidden || opts.reduced) return null;
  return opts.focused ? 1000 / 30 : 1000 / 20;
}

const QUAD_VS = `#version 300 es
in vec2 aPos;
void main() { gl_Position = vec4(aPos, 0.0, 1.0); }`;

const SCENE_FS = `#version 300 es
precision highp float;
uniform vec2 uRes;
uniform float uTime;
uniform float uBase;
uniform float uTilt;
uniform float uAmp;
uniform float uWidth;   // ribbon width, device px
uniform float uGlow;
uniform vec3 uAcc;      // aqua (the theme accent)
uniform float uBusy;    // 0..1 while a lookup runs
uniform float uPx;      // device pixels per CSS pixel
uniform float uReveal;  // 0..1: startup brightens the scene, shutdown dims it
out vec4 frag;
float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }

// one gel ribbon: centreline height and half-width at x, in pixels; returns its light
vec3 ribbon(vec2 fc, float x, float k, float phase, float speed, vec3 tint) {
  float t = uTime * speed;
  float h = uRes.y * (uBase + uTilt * (x - 0.5) + uAmp * (0.6 * sin(x * 4.1 + t + phase) + 0.4 * sin(x * 9.3 - t * 1.3 + phase * 2.0)) + k * uRes.y * 0.035);
  float twist = abs(sin(x * 2.6 + t * 0.7 + phase * 1.7));
  float hw = uWidth * (0.12 + 0.88 * twist) * 0.5;
  float d = (fc.y - h) / hw;                    // -1..1 across the ribbon
  float fw = fwidth(d);
  float inside = 1.0 - smoothstep(1.0 - fw, 1.0 + fw, abs(d));
  float rim = pow(abs(d), 7.0);                    // bright gel edges
  float body = 0.16;                               // translucent middle
  float spec = exp(-pow((d - 0.45) * 6.0, 2.0)) * twist; // a glint that comes and goes as it turns
  float pulse = exp(-pow((x - fract(uTime * 0.22 + phase * 0.3)) * 10.0, 2.0)) * uBusy;
  float a = inside * (rim * 0.75 + body + spec * 0.5 + pulse * 0.8);
  // a soft glow around the ribbon, so it reads as light rather than paint
  float halo = exp(-pow((fc.y - h) / (hw * 3.2 + 10.0 * uPx), 2.0)) * 0.08;
  return tint * (a + halo) + vec3(1.0) * inside * spec * 0.25;
}

void main() {
  vec2 fc = gl_FragCoord.xy;
  vec2 uv = fc / uRes;
  float px = uPx;
  float x = uv.x;

  // ---- night: deep at the bottom, a breath of aqua behind the ribbons, the top left calm ----
  vec3 col = mix(vec3(0.012, 0.02, 0.04), vec3(0.03, 0.05, 0.085), smoothstep(0.0, 1.0, uv.y));
  col += uAcc * exp(-pow((uv.y - (uBase + uTilt * (x - 0.5))) / 0.22, 2.0)) * 0.06;

  // ---- the ribbons ----
  vec3 white = vec3(0.86, 0.92, 1.0);
  col += ribbon(fc, x, 0.0, 0.0, 0.11, mix(uAcc, white, 0.25)) * uGlow;
  col += ribbon(fc, x, -1.0, 2.1, 0.08, uAcc * 0.9) * uGlow * 0.8;
  col += ribbon(fc, x, 1.2, 4.3, 0.14, mix(uAcc, white, 0.55)) * uGlow * 0.55;

  // ---- bokeh: a few soft orbs drifting slowly upward ----
  float cell = 150.0 * px;
  vec2 g = vec2(fc.x, fc.y - uTime * 6.0 * px) / cell;
  vec2 id = floor(g);
  float b = 0.0;
  for (int j = -1; j <= 1; j++) for (int i = -1; i <= 1; i++) {
    vec2 c = id + vec2(float(i), float(j));
    float r = hash(c);
    if (r < 0.72) continue;
    vec2 p = (c + vec2(hash(c + 3.1), hash(c + 7.7))) * cell;
    float rad = (5.0 + 13.0 * hash(c + 1.9)) * px;
    float dd = length(vec2(fc.x, fc.y - uTime * 6.0 * px) - p);
    b += (1.0 - smoothstep(rad * 0.75, rad, dd)) * (0.35 + 0.65 * smoothstep(rad * 0.4, rad, dd)) * (0.05 + 0.07 * r);
  }
  col += mix(uAcc, white, 0.6) * b;

  col *= uReveal;
  // a soft vignette keeps the edges of the display quiet
  vec2 q = uv - 0.5;
  col *= 1.0 - dot(q, q) * 0.6;
  frag = vec4(col, 1.0);
}`;

function compile(gl: WebGL2RenderingContext, vs: string, fs: string): WebGLProgram {
  const make = (type: number, src: string) => {
    const s = gl.createShader(type)!;
    gl.shaderSource(s, src);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s) ?? "shader error");
    return s;
  };
  const p = gl.createProgram()!;
  gl.attachShader(p, make(gl.VERTEX_SHADER, vs));
  gl.attachShader(p, make(gl.FRAGMENT_SHADER, fs));
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) ?? "link error");
  return p;
}

export class Environment {
  private gl: WebGL2RenderingContext;
  private scene: WebGLProgram;
  private quad: WebGLVertexArrayObject;
  private quadBuf: WebGLBuffer;
  private u = new Map<string, WebGLUniformLocation | null>();
  private cur: Preset = { ...PRESETS.news };
  private target: Preset = { ...PRESETS.news };
  private busy = 0;
  private busyTarget = 0;
  accent: [number, number, number] = [0.18, 0.66, 1.0];
  /** A second light the canvas reads from the theme (kept for the canvas's probe; the ribbons use the accent). */
  amber: [number, number, number] = [0.62, 0.86, 1.0];
  /** Canvas pixels per CSS pixel (the canvas renders at full device resolution). */
  pxScale = 1;
  /** Scene brightness 0..1 (startup reveal, shutdown dim) and where it is heading, in units per second. */
  private reveal = 0;
  private revealTarget = 1;
  private revealRate = 1;

  constructor(private canvas: HTMLCanvasElement) {
    // no MSAA: the scene is a single full-screen pass whose edges are anti-aliased analytically in the shader
    const gl = canvas.getContext("webgl2", { antialias: false, alpha: false, premultipliedAlpha: false, powerPreference: "low-power", preserveDrawingBuffer: false });
    if (!gl) throw new Error("WebGL2 is not available");
    this.gl = gl;
    this.scene = compile(gl, QUAD_VS, SCENE_FS);
    this.quad = gl.createVertexArray()!;
    gl.bindVertexArray(this.quad);
    this.quadBuf = gl.createBuffer()!;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.quadBuf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
    const qa = gl.getAttribLocation(this.scene, "aPos");
    gl.enableVertexAttribArray(qa);
    gl.vertexAttribPointer(qa, 2, gl.FLOAT, false, 0, 0);
    gl.bindVertexArray(null);
  }

  private loc(name: string) {
    if (!this.u.has(name)) this.u.set(name, this.gl.getUniformLocation(this.scene, name));
    return this.u.get(name)!;
  }

  setScene(name: SceneName, immediate = false) {
    this.target = { ...PRESETS[name] };
    if (immediate) this.cur = { ...this.target };
  }

  /** Brighten (1) or dim (0) the whole scene over `seconds` (0 = at once). */
  setReveal(target: number, seconds: number) {
    this.revealTarget = Math.max(0, Math.min(1, target));
    this.revealRate = seconds > 0 ? 1 / seconds : Infinity;
    if (seconds <= 0) this.reveal = this.revealTarget;
  }

  setBusy(b: boolean) {
    this.busyTarget = b ? 1 : 0;
  }

  /** Advance by dt seconds (0 for a still frame) and draw at time t. */
  render(t: number, dt: number) {
    const gl = this.gl;
    const w = this.canvas.width, h = this.canvas.height;
    if (w === 0 || h === 0) return;
    // glide towards the target framing: the ribbons flow into their new place
    const k = dt > 0 ? 1 - Math.exp(-dt * 1.8) : 1;
    for (const key of KEYS) this.cur[key] += (this.target[key] - this.cur[key]) * k;
    this.busy += (this.busyTarget - this.busy) * (dt > 0 ? 1 - Math.exp(-dt * 3) : 1);
    if (dt > 0) {
      const step = Math.min(Math.abs(this.revealTarget - this.reveal), this.revealRate * dt);
      this.reveal += Math.sign(this.revealTarget - this.reveal) * step;
    } else {
      this.reveal = this.revealTarget;
    }
    const rv = this.reveal * this.reveal * (3 - 2 * this.reveal); // eased
    const c = this.cur;

    gl.viewport(0, 0, w, h);
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.BLEND);
    gl.useProgram(this.scene);
    gl.uniform2f(this.loc("uRes"), w, h);
    gl.uniform1f(this.loc("uTime"), t);
    gl.uniform1f(this.loc("uBase"), c.base);
    gl.uniform1f(this.loc("uTilt"), c.tilt);
    gl.uniform1f(this.loc("uAmp"), c.amp);
    gl.uniform1f(this.loc("uWidth"), c.width * this.pxScale);
    gl.uniform1f(this.loc("uGlow"), c.glow * (1 + this.busy * 0.25));
    gl.uniform3f(this.loc("uAcc"), ...this.accent);
    gl.uniform1f(this.loc("uBusy"), this.busy);
    gl.uniform1f(this.loc("uPx"), this.pxScale);
    gl.uniform1f(this.loc("uReveal"), rv);
    gl.bindVertexArray(this.quad);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    gl.bindVertexArray(null);
  }

  /** Free the GPU objects. The context itself stays with its canvas (losing it would break a remount of the same canvas). */
  dispose() {
    const gl = this.gl;
    gl.deleteProgram(this.scene);
    gl.deleteVertexArray(this.quad);
    gl.deleteBuffer(this.quadBuf);
  }
}
