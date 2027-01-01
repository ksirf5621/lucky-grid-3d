# Lucky Grid 3D · Design System

The visual language of Lucky Grid 3D is a **quiet desktop shell**: a Material 3
Expressive surface system, a Material You dynamic accent, and soft-minimal
depth. It takes the *feel* of Dux Modular Shell (large continuous corners,
capsule controls, grouped tonal cards, tinted surfaces, restrained elevation)
as a visual reference only; every role, component, and token below is defined
for this project's own job — a 3D lucky-number board framed by a compact control
desk.

**Scope:** the desktop UI (immediate-mode quads drawn by `TextSystem` in
`src/`), the Android UI (Jetpack Compose in `android/`), and the 3D board's
palette, which reads the same colour roles.

The values in the tables marked **locked** are the typed constants in
`src/main.rs` (`G_*` / `hex()`), and a test reads this file and fails if any
locked literal is missing. Things not locked are free scale nudges; the full
scale tables live in `src/design.rs`.

## 1. Design principles

1. **The board is the hero.** The 3D stage keeps the largest area; the chrome
   is a compact desk that never competes with it.
2. **Tonal surfaces, no drop shadows.** Depth comes from the surface ladder
   (lowest → container → high → highest). Material 3 expresses elevation with
   surface colour, not shadows; nothing in the UI casts a drop shadow. A
   floating layer separates with its tonal surface plus a scrim, and the
   primary action lifts with a fill lift and a press inset.
3. **One accent.** A single dynamic accent marks the primary action and the
   current result. Everything else is neutral ink on a tonal surface.
4. **Capsules for actions, large radii for grouping.** Buttons, chips, badges
   and switches are fully rounded; cards and sheets use the large-radius rung.
5. **Expressive but calm feedback.** Hover, press, toggle and sheet motion are
   spring-smoothed and respect the reduced-motion preference.
6. **No decorative borders.** Containers separate with tonal fill, never an
   outline ring. Outlines exist only as the keyboard focus indicator.

## 2. Platform and modes

- Desktop: Linux / Windows, winit + wgpu, DPR-aware logical pixels, mouse and
  touch (touch dock: controls and type scale ×1.18).
- Android: Jetpack Compose, Material 3 Expressive, edge-to-edge, one-finger
  reachable; board gestures (drag, pinch, twist) on the 3D stage.
- Modes: **Operate** (desktop shell) and **Experience** (the 3D draw board).

## 3. Color

All colours are dark-scheme tonal roles. The accent is resolved from a seed
(Material You: hue kept, saturation clamped 0.42–0.72, lightness 0.66–0.74,
nudged into a 0.50–0.86 band) or the classic amber `#F4B45F`. Neutral surfaces
are tinted by the accent so the whole desk follows the seed. The desktop
literals are sRGB values (the UI shader converts to linear).

### Tonal surfaces (desktop, sRGB) — locked

| Role | Token | Literal |
|---|---|---|
| Canvas (lowest) | `surface.lowest` | `[0.059, 0.059, 0.060, 1.0]` |
| Desk (low) | `surface.low` | `[0.083, 0.081, 0.078, 1.0]` |
| Card | `surface.container` | `[0.102, 0.099, 0.098, 1.0]` |
| Raised card | `surface.high` | `[0.125, 0.121, 0.122, 1.0]` |
| Grouped row | `surface.highest` | `[0.161, 0.156, 0.165, 1.0]` |

### Ink and states (desktop, sRGB) — locked

| Role | Token | Literal |
|---|---|---|
| Primary ink | `ink.primary` | `[0.945, 0.940, 0.925, 1.0]` |
| Secondary ink | `ink.secondary` | `[0.762, 0.758, 0.736, 1.0]` |
| Muted ink | `ink.muted` | `[0.576, 0.573, 0.553, 1.0]` |
| On accent | `on_accent` | `[0.110, 0.082, 0.045, 1.0]` |
| Danger | `danger` | `[0.980, 0.561, 0.541, 1.0]` |
| Accent default | `accent.amber` | `#F4B45F` |
| Scrim alpha | `scrim` | `0.36` |

Rules:
- Ink on a tonal surface uses the role from the ink ladder; text on an accent
  fill uses `on_accent`; text on an accent container uses the accent brightened
  by 1.06.
- Secondary text on an accent-tinted container is tinted from the accent —
  never a neutral gray.
- Selected / active = accent container; idle = neutral tonal surface.
- Every desktop container is opaque. A translucent fill is allowed only for
  the sheet scrim.
- Android maps the same roles onto Material colour roles (`primary`,
  `onPrimary`, `primaryContainer`, `onPrimaryContainer`, `surfaceContainer*`,
  `onSurface`, `onSurfaceVariant`, `outline`, `error`).

## 4. Typography

One family across both platforms: **Source Han Sans CN / 思源黑体** (Google,
Regular + Bold, bundled in `assets/SourceHanSansCN-*.otf` on desktop and
`android/app/src/main/res/font/source_han_sans_cn_*.otf` on Android, OFL)
for Chinese and Latin alike, so both platforms share one family. A system CJK
collection (Noto Sans CJK SC / Microsoft YaHei) stays behind it only as a
fallback for glyphs the bundled subset lacks. The 3D tile numerals stay in the
bundled Liberation Sans Bold so the heavy block digits stay crisp. Android maps
the family onto the Material type scale with the same weights (Regular / Bold
/ SemiBold for labels).

| Style | Size (px) — locked | Weight | Tracking | Use |
|---|---|---|---|---|
| Display | `44.0` | Bold | −0.022 em | Screen title |
| Result | `88.0` ± 16 | Bold | −0.02 em | Big number in the result card |
| Title | `21.0` | Bold | 0 | Sheet title, dialog title |
| Subtitle | `15.0` | Regular | 0 | Screen subtitle, row title |
| Body | `13.5` | Regular | 0 | Captions, status line, empty state |
| Label | 12.5 | Bold/Regular | 0 to +0.06 em | Buttons, chip text, history chips |
| Caption | `11.5` | Regular/Bold | 0 to +0.06 em | Section labels, hints, row subtitles |
| Micro | 10.5 | Bold | +0.085 em | Badges, uppercase eyebrows |

Adjacent sizes must stay distinguishable after the device scale is applied.
Touch mode multiplies the ladder by 1.18.

Android maps the ladder onto Material type roles: Display → `headlineLarge`
(44 sp equivalent, Bold), Result → `displayLarge` (88 sp, scaled down with
digit count so three- and four-digit results fit the card), Title →
`headlineSmall`, Subtitle → `titleMedium`, Body → `bodyMedium`, Label →
`labelLarge`, Caption → `labelMedium`, Micro → `labelSmall`. No Android text
goes below `labelSmall` (11 sp).

## 5. Shape — locked

| Token | Radius (px) | Use |
|---|---|---|
| `radius.xs` | `8.0` | Stepper buttons, value fields, keycaps; on Android: tonal fields in the range card |
| `radius.sm` | 12 | Small nested elements |
| `radius.md` | `20.0` | 36 px colour-chip halo, small cards; Android: compact tonal chips |
| `radius.lg` | `28.0` | Result card, range card, grouped card, stage panel, preferences sheet |
| `radius.xl` | `34.0` | Desktop preferences sheet; Android: dialogs, sheet corner fallback |
| `radius.full` | pill | Buttons, chips, badges, switches, track |

## 6. Elevation — tonal only, no drop shadows

Depth is carried by the surface ladder and the scrim; the desktop renderer
draws no shadow quads, and Android sets no `shadowElevation`.

| Level | Token | Depth cue | Use |
|---|---|---|---|
| 0 | `elevation.flat` | surface on the desk | Everything resting on the desk |
| 1 | `elevation.card` | `surface.high` + 6 % accent tint | Result card while a result is active |
| 2 | `elevation.float` | `surface.high` over a `scrim` 0.36 | Preferences sheet, dialogs |

The primary button lifts with the fill lift and press inset only — no accent
glow and no contact shadow. Text is drawn without drop shadows.

Camera: orbit drag sensitivity is **`[0.0065, 0.005]`** yaw / pitch per
logical pixel (1:1 follow). Keyboard focus ring: **`2 px`**, drawn 3 px outside
the control bounds.

## 7. Spacing and layout

Scale (logical px, locked core): `xs` 4 · `sm` **`8.0`** · `md` **`12.0`** ·
`lg` **`16.0`** · `xl` **`24.0`** · `2xl` 32 · `3xl` 48.

- Window margin: 44 (desktop ≥ 1100 px wide) / 28 (narrower).
- Title block top: margin − 6; subtitle sits 54 below the title.
- The control desk is bottom-anchored: primary row at the window margin, the
  history strip on the same line, the preferences launcher above it.
- Control heights (desktop, locked): primary **`48.0`**, secondary **`40.0`**,
  chip **`30.0`**, stepper **`32.0`** value field inside a 40 px capsule,
  switch **`[54.0, 32.0]`**, grouped row **`58.0`**, badge 22.
- Gutters: 8 between sibling controls, 12 between groups, 24 inside cards.
- Android (dp): window-inset padding, 16 page padding, 8 between sibling
  controls, 10 between groups, 12 inside cards. Controls: primary action 56,
  secondary action 48, compact chip 36, colour chip 36, switch 52 × 32, row 64,
  icon container 36, minimum touch target 48.

## 8. Materials

A material is an opaque tonal fill plus an ink role. Exactly five exist:

| Material | Fill | Content | Used for |
|---|---|---|---|
| `surface` | `surface.highest` | `ink.primary` | Grouped cards, chips, secondary buttons, switches off |
| `raised` | `surface.high` | `ink.primary` | Result card, range card, sheet, dialogs |
| `accent` | `accent` | `on_accent` | Primary action only — one per screen |
| `container` | accent · 0.42 + surface | accent bright | Selected chips, newest history, active toggle icons, focused field |
| `recessed` | `surface.lowest` | `ink.primary` | Number fields, stepper well |

Interaction states (desktop): hover lifts the fill by +0.035 and tints it 5.5 %
toward the accent; press insets the control by 1.2 px (squash) and adds +0.05;
disabled dims content to 0.42. Android uses Material 3 state layers and the
expressive shape morph; hover does not exist on touch, so the 5.5 % accent
tint appears only through state layers (pressed, focus, selected).

## 9. Components

- **Primary action** — capsule, `accent` material, leading icon, trailing
  keycap badge ("空格"), fill lift on hover/press. Desktop: 48 px;
  Android: 56 dp `Button` with expressive shape morph and `LoadingIndicator`
  while rolling.
- **Secondary action** — capsule, `surface` material, leading icon, 40 px /
  48 dp. Hover tints toward the accent; the danger variant switches its
  icon and hover ink to `danger`.
- **Capsule chip** — 30 px / 36 dp pill: `surface` when idle,
  `container` when selected.
- **Grouped card** — `surface` material, radius 28, rows 58 px with a 1 px
  `surface.lowest` separator inset by the row padding; each row is a title +
  subtitle + trailing switch and the whole row is the hit target. A 36 px
  leading icon container is `container` when the switch is on and `recessed`
  when off.
- **Switch** — Material 3 track 54 × 32: off `surface`, on `accent`; thumb
  24 px: off `ink.muted`, on `on_accent`; travel eased with a press squash.
- **Stepper** — `[-] value [+]` inside one `recessed` capsule; buttons are
  `surface` tonal capsules with Minus / Plus icons, the field is the value;
  focused field becomes `container` with an accent caret; click-to-type.
- **Accent chip** — 36 px disc from `monet_accent_from_seed`; selected draws an
  opaque `surface.highest` halo plus a dark check disc with the Check icon;
  the auto chip is a three-disc gradient. Name beneath in `ink.muted` /
  `ink.primary` when selected.
- **Badge** — capsule, `surface.high` tinted toward the accent by 28 % when the
  sheet is open, micro type.
- **Result card** — `raised`, radius 28: status dot + label + big result
  number + caption. Gains a 6 % accent tint while a result is active.
- **Preferences sheet** — radius 34, `raised` over the 0.36 scrim;
  title + capsule "完成" button; grouped switches card; accent seeds; config
  key hint. Slides in from the right with the standard ease.
- **Board tiles** — the 3D board is the stage, not chrome: resting tiles print
  warm off-white ink on their body colour. A highlighted tile (settled winner =
  accent body, rolling candidate = accent-tinted wash) swaps its numerals to the
  dark `on_accent` ink, mirroring Android's `onPrimary` / `onTertiary`. The
  highlight glow lights the tile body only: the emissive term skips digit
  pixels, and the additive bloom billboard is a ring with a hollow core so no
  light is added over the numerals. Digit atlas: each cell is the digit's
  advance box at full size (`size = cell / 0.556`, ink fills ~90 % of the cell
  height), centred in the cell, on both desktop and Android.
- **History strip** — Check icon + label + newest-first capsule chips; newest
  uses `container`, older use `surface`.
- **Empty state** — muted caption in place of the strip ("暂无记录").
- **Icons** — one set, Material Rounded glyphs in a shared 24-grid geometry,
  drawn at 13–20 px: Play, Tune, Refresh, Plus, Minus, Undo (restore), Quit,
  Check.
- **Wheel (轮盘) stage** — a 3D plinth with bevel, dark rim ring, hub cap and a
  fixed pointer. The stage follows the same camera model as the board; on the
  wheel the camera rests at a higher pitch (`0.86`) and may zoom out to `0.45`
  with pan bounds of the wheel radius. Sectors share the circle equally; their
  six palette colours (`WHEEL_PALETTE`: amber `[0.960, 0.655, 0.380]`, sky
  `[0.380, 0.627, 0.976]`, mint `[0.360, 0.780, 0.620]`, violet
  `[0.690, 0.557, 0.976]`, rose `[0.960, 0.451, 0.580]`, teal
  `[0.351, 0.792, 0.847]`) always carry the dark ink `SECTOR_INK`
  `[0.110, 0.082, 0.045]`; drawn sectors dim toward charcoal (mix `0.54`).
  Labels sit at `0.49 R` between the hub and the icon discs at `0.76 R`,
  oriented away from the hub, the far half turned around. Result card shows
  the label in its sector colour with the settled-winner pulse; the wheel
  header carries the two-segment 数字格 / 轮盘 switch (active segment on the
  accent container). The editor sheet mirrors the range editor: 28 radius,
  scrim, capsule 完成, one row per option (swatch, label field, weight stepper
  1–20, delete).

## 10. Iconography

Single glyph set, filled Material Rounded forms, 24 px grid. Desktop rasterises
`src/icons/icons_data.rs` into the UI glyph atlas once at startup; Android uses
the matching Material Rounded vectors. Icons appear only where they aid
recognition: Play (draw / new round), Tune (preferences, range label),
Refresh (reset view, switch), Plus / Minus (stepper), Undo (restore round),
Quit (exit, rasterised "logout" door shape), Check (selected chip, history).

## 11. Motion

- Standard easing: exponential ease-out — sheet in 11 / out 15, hover 20,
  press 28, toggle 13, preset 12.
- Expressive spring for the result pop (response 0.42, damping 0.55) and the
  press squash.
- Reduced motion: toggle rate drops to 9, the roll shortens to 0.9 s, and the
  result pulse and tile flash are softened; the layout never jumps.

## 12. Accessibility

- Contrast: primary / secondary ink ≥ 4.5:1 on their surfaces; the result
  number and accent labels ≥ 3:1 (large) or ≥ 4.5:1 (small); `on_accent` text
  on the accent fill ≥ 4.5:1. Board numerals: ≥ 4.5:1 on resting tiles (off-white
  ink) and ≥ 4.5:1 on highlighted tiles in every accent seed (dark `on_accent`
  ink over the accent body, measured ≥ 6.8:1 on amber, rose and blue).
- Hit targets: ≥ 40 px on desktop (touch adds 7 px of hit padding), ≥ 48 dp on
  Android.
- Keyboard: Space / Enter triggers the primary action, arrows step the range,
  Tab cycles focus with a 2 px accent focus ring, Escape closes the sheet.
- Screen readers (Android): `contentDescription` on every icon-only button;
  text never below `labelSmall` (11 sp).
- Wheel labels: dark ink on every sector colour ≥ 4.5:1; drawn sectors keep
  legible ink (alpha ≥ 0.62). Tap targets ≥ 40 px desktop / 48 dp Android;
  the pointer style chip has a descriptive `contentDescription`.

## 13. Do / Don't

**Do** use tonal surfaces and the one accent; use capsule actions and
large-radius cards; let the board stay the hero; keep space generous; label a
control with its action; put a leading icon where it aids recognition.

**Don't** draw decorative outline rings; use glass or blur as decoration; stack
two accent-filled actions; import iOS controls; introduce a second saturated
hue; place status chips over other text; animate layout boxes under reduced
motion; use a size for display text that is not in the ladder.
