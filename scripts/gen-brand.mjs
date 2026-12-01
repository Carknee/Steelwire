// Generates every STEELWIRE brand asset from the single mark definition in src/brand/mark.mjs.
//
// Run:  npm run gen:brand
//
// Writes:
//   src/brand/steelwire-mark.svg, steelwire-mark-small.svg, steelwire-mark-mono.svg   standalone, editable mark variants
//   src/brand/steelwire-logo.svg                                           primary lockup (mark + wordmark)
//   public/favicon.svg, public/apple-touch-icon.png                        page and Home Screen icons for the web interface (when the mark
//                                                                          changes, bump the ?v= on its link in index.html)
//   src-tauri/icons/source.svg, source.png                                 1024 px master for `tauri icon`
//   then runs `tauri icon` (keeping only what the Windows build uses), and finally replaces the Windows sizes with hand-tuned ones:
//   icon.ico (16, 20, 24, 32, 40, 48, 64, 128, 256 — the small entries use the simplified marks), 32x32.png, 64x64.png,
//   128x128.png, 128x128@2x.png, icon.png
import { Resvg } from "@resvg/resvg-js";
import { execSync } from "node:child_process";
import { mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { appIcon, ICON_LIGHT, markDocument, markFull, markSmall, PALETTE, touchIcon } from "../src/brand/mark.mjs";

const png = (svg, size) => new Resvg(svg, { fitTo: { mode: "width", value: size } }).render().asPng();

mkdirSync("src/brand", { recursive: true });
writeFileSync("src/brand/steelwire-mark.svg", markDocument("full"));
writeFileSync("src/brand/steelwire-mark-small.svg", markDocument("small"));
writeFileSync("src/brand/steelwire-mark-mono.svg", markDocument("mono"));
// the page icon for the web interface (local browser and remote access)
mkdirSync("public", { recursive: true });
// the page icon wears the same muted light as the app
writeFileSync("public/favicon.svg", `<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 160 160">
${markSmall({ id: "fav", ...ICON_LIGHT })}
</svg>
`);
// the Home Screen icon when the web interface is added to an iPhone or iPad (iOS ignores SVG icons)
writeFileSync("public/apple-touch-icon.png", png(touchIcon(180), 180));
// The lockup: the eye beside the wordmark, printed in case ink on graphite. It names the bundled Michroma and Sora faces;
// it is a reference asset (the app renders its own lockup in HTML).
writeFileSync(
  "src/brand/steelwire-logo.svg",
  `<svg xmlns="http://www.w3.org/2000/svg" width="900" height="160" viewBox="0 0 900 160">
<rect width="900" height="160" rx="24" fill="${PALETTE.graphite}"/>
<svg x="12" y="0" width="160" height="160" viewBox="0 0 160 160">${markFull({ id: "lg", ...ICON_LIGHT })}</svg>
<text x="184" y="94" font-family="Michroma, sans-serif" font-size="58" letter-spacing="12" fill="${PALETTE.caseInk}">STEELWIRE</text>
</svg>
`,
);

// master icon and every platform size via the Tauri CLI
const master = appIcon(1024);
writeFileSync("src-tauri/icons/source.svg", master);
writeFileSync("src-tauri/icons/source.png", png(master, 1024));
execSync("npx tauri icon src-tauri/icons/source.png", { stdio: "inherit" });
// Steelwire ships for Windows only: drop the mobile sets the CLI also writes
rmSync("src-tauri/icons/android", { recursive: true, force: true });
rmSync("src-tauri/icons/ios", { recursive: true, force: true });
// ...and the Windows Store tiles (the NSIS installer and the exe use icon.ico and the PNGs below)
for (const f of readdirSync("src-tauri/icons")) if (/^(Square\d+x\d+Logo|StoreLogo)\.png$/.test(f)) rmSync(`src-tauri/icons/${f}`);

// hand-tuned Windows sizes (the CLI only scales the master down)
for (const [file, size] of [["32x32.png", 32], ["64x64.png", 64], ["128x128.png", 128], ["128x128@2x.png", 256], ["icon.png", 512]]) {
  writeFileSync(`src-tauri/icons/${file}`, png(appIcon(size), size));
}

/** A Windows .ico whose entries are PNG images (supported since Windows Vista). */
function ico(images) {
  const head = Buffer.alloc(6);
  head.writeUInt16LE(0, 0);
  head.writeUInt16LE(1, 2);
  head.writeUInt16LE(images.length, 4);
  const dir = Buffer.alloc(16 * images.length);
  let offset = 6 + dir.length;
  images.forEach(({ size, data }, i) => {
    const o = i * 16;
    dir.writeUInt8(size >= 256 ? 0 : size, o);
    dir.writeUInt8(size >= 256 ? 0 : size, o + 1);
    dir.writeUInt8(0, o + 2);
    dir.writeUInt8(0, o + 3);
    dir.writeUInt16LE(1, o + 4);
    dir.writeUInt16LE(32, o + 6);
    dir.writeUInt32LE(data.length, o + 8);
    dir.writeUInt32LE(offset, o + 12);
    offset += data.length;
  });
  return Buffer.concat([head, dir, ...images.map((x) => x.data)]);
}
const sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
writeFileSync("src-tauri/icons/icon.ico", ico(sizes.map((size) => ({ size, data: png(appIcon(size), size) }))));
console.log("brand assets written; icon.ico sizes:", sizes.join(", "));
