# Design: Onyx Console

Steelwire is drawn as a piece of Y2K hardware. A brushed **graphite casing** (the deck along the top, the status strip along the bottom) holds a dark rounded **display**, the way a silver early-2000s gadget frames its screen. The casing carries the brand, the controls and the clock. Content lives on the display, where long reading stays comfortable.

Everything comes from tokens in `src/styles/` (plain CSS), primitives in `src/ui/`, the mark in `src/brand/mark.mjs`, and the environment shader in `src/ui/environment.ts`. There are no bitmap textures: surfaces are CSS gradients, illustrations are SVG, and the environment is a WebGL2 shader.

## Palette

Nine colours. Everything else is a tint or alpha of one of them (`color-mix()` in `src/styles/tokens.css`). The same values live in `PALETTE` in `src/brand/mark.mjs`, and a test keeps the two equal. Stylesheets contain no other colour literals (white and black aside); a test enforces that too.

| Role | Colour | Use |
| --- | --- | --- |
| Casing | Graphite `#2A303A`, Shade `#1A1F27`, Case Ink `#E4E9EF` | The window's body, its shadowed curves, text printed on it |
| Display | Night `#060A12` | The screen; panels are glass on night |
| Light | Aqua `#2EA8FF`, Glow `#9EDCFF`, Deep `#0B5FA8` | The one accent, worn muted: selection, primary actions, focus, the eye's whip of light and its iris, the ribbons |
| Metal | Chrome `#B9C3D0` | Bezels, the window buttons |
| Accent | Crimson `#E0414B` | The close button and destructive actions only |

Status colours (`--ok`, `--warn`, `--danger`, `--unknown`) are a separate set: never muted, never used for decoration, always paired with words or a glyph.

Text contrast on night is about 16:1, 9:1 and 5.2:1 for the three text levels; case ink on graphite is about 11:1.

**One theme.** Grey and silver carry the look. The light keeps a quarter of its blue (`--sat: 0.25`, and `--sat-b` tints the display the same way), so accents read as a cool steel blue and highlights as near-white. Change those two tokens to make the whole app bluer or greyer; `ICON_LIGHT` in `mark.mjs` is the same colour for the icon files, and a test keeps them in step.

## Type

Bundled locally under the SIL OFL 1.1 (licences in `docs/LICENSE-font-*.txt`): **Michroma** for the wordmark, workspace titles, key numbers and the clock's time; **Sora** for everything else; **JetBrains Mono** for values such as CVE ids.

## The mark: Globe eye

A hooded predator's eye cut from polished steel. The upper lid is a heavy blade, nearly flat over the eye, sharp at the inner corner and flicking up at the outer; the lower lid runs past the outer corner and whips up into a trail of light (the wire carrying the signal). The iris is a glass globe whose centre line burns brightest, so it reads as a slit pupil; the upper lid hoods it and casts a shadow onto it. The steel is plain greys and the light is the app's muted steel blue.

`src/brand/mark.mjs` is the single source, shared by the app and the icon generator:

- `markFull` (above 48 px), `markSmall` (24–48 px), `markMicro` (20 px and below) and `markMono` (one colour).
- In the app, `Mark` (`src/ui/logo.tsx`) renders three layers: the iris, the upper lid and the lower lid, so startup, shutdown and the scanner can open, close and move the eye with transforms alone. The header's iris globe turns once every 48 seconds by swapping meridian path data from 30 cached angles.
- `appIcon` puts the mark on a graphite tile, lit with `ICON_LIGHT`; `touchIcon` is the full-bleed square iOS uses on the Home Screen. `npm run gen:brand` writes the brand SVGs, `public/favicon.svg`, `public/apple-touch-icon.png` and every app icon size, including the hand-tuned small entries in `icon.ico`. When the mark changes, bump the `?v=` on the icon links in `index.html` so browsers fetch the new icons.

## Layout

- **Deck**: the eye and STEELWIRE, a workspace switcher (one sliding gel pill), global search, an LCD clock and the window buttons. Press anywhere on the casing that isn't a control to drag the window; double-click to maximise or restore (`installWindowDrag` in `src/ui/windowChrome.ts`).
- **News extras**: Today's Briefing is one collapsible card above the headlines (its collapsed state remembered per browser). Its title bar says "Gathering Brief" while one is being made and "No New Stories" when the last check found nothing new. There is also a Relevant to Me view, plus a small badge on matching headlines; while its check works through new articles, the view shows a card in the briefing's style that says "Fetching New Articles".
- **Display**: each workspace has its own rail instead of a global sidebar. News has views and topics, CVE Lookup has history, and Settings has a section index. Settings section titles stay pinned while their section scrolls.
- **CVE result**: the CVE, its product and a Relevant badge, then one summary row (Severity, Exploited, EPSS, and Ransomware only when CISA says so), What It Is, What To Do (only for a CVE on CISA's list), In the News, and one collapsed Sources & Raw Data section at the bottom. On a phone the summary row is a two-by-two grid.
- **Panels** are smoked glass; buttons and chips are gel capsules; inputs are recessed wells.
- **Phone** (the web interface under 900 px): one column; the eye and name over a tab bar along the bottom; short page subtitles; swipeable chip rows for News and the Settings index; label-beside-value detail rows; a status strip that wraps; 16 px inputs so iOS doesn't zoom. Content stays inside the safe area (`viewport-fit=cover` plus `env(safe-area-inset-*)`), clear of the notch, the rounded corners and the home bar when it runs edge to edge as a Home Screen web app. None of this reaches the desktop window, whose minimum width is 1100 px (less only on a screen too small for that; `screen.rs` fits the window to the screen it opens on).

## Environment and motion

- **Light ribbons** (`src/ui/environment.ts`): three translucent aqua ribbons flow through the lower display. Each workspace frames them differently, and pulses travel along them while a lookup runs. Without WebGL2 a static CSS version is drawn.
- **One ambient clock** (`src/ui/ambient.ts`) drives all continuous motion at 30 fps (20 when unfocused), stops when the window is hidden, and gives a single still frame with reduced motion. Don't add looping CSS animations for decoration.
- **CSS animations** are reserved for short-lived states (transitions, the scanner, progress, dialogs) and animate only `transform` and `opacity`, so they stay smooth while the page is busy.
- **Tokens**: 90, 140, 240, 420 and 900 ms durations plus four easings, mirrored for scripts in `src/ui/motionTokens.ts`. Reduced motion (the Windows setting or Settings › Appearance) sets them all to 1 ms and skips startup and shutdown.

## Startup and shutdown

**Startup** (`src/components/Lifecycle.tsx`) looks like a CRT powering on: a line of light opens into the screen, the eye's steel lids draw out along a line and open, the iris rises into the opening, light glints across the glass and the tip of the whip flares, then STEELWIRE lights up letter by letter. The first launch plays 3.4 s, later launches 1.9 s. The app loads underneath from the first frame, a click or key skips it, and nothing waits for it.

**Shutdown** (1 s) looks like a TV switching off: the eye closes, its lids meeting in a line, the screen flashes, collapses to a line, then a point. The page closes the window when it ends and in any case after 1.5 s; Rust force-closes after 2 s if the page is frozen. A minimised window, or reduced motion, closes at once. The animation never touches the database.

Steelwire opens in a normal window; F11 or the deck's middle button toggles full screen. Entering and leaving full screen has a short transition (`switchFullscreen` in `src/ui/windowChrome.ts`): the display dips, the window resizes behind it, then the display settles in from the other direction, while the graphite frame stays put so the desktop never shows through. Instant with reduced motion.

## The clock

`src/ui/Clock.tsx`: the date and time in the system's locale and time zone (`Intl`, nothing fetched), redrawn once a minute on a timer aimed at the minute boundary and re-synced when the window regains focus. It shortens as the window narrows and is hidden on phones.
