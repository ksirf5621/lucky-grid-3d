# Third-party notices

- **prism_ui** — <https://github.com/chen08209/prism_ui>, Copyright chen08209,
  GNU General Public License v3.0. The colour system (HCT + seeded
  `ColorScheme`, `ColorStyle`, surface levels), tokens (superellipse corners,
  typescale, metrics, motion) and Liquid Glass (styles, capture host and
  shader) are ported from prism_ui to the desktop (`src/hct.rs`,
  `src/prism.rs`, `src/glass.rs`, `src/shaders/prism_glass.wgsl`) and to
  Android (`PrismColor.kt`, `Glass.kt`, `Theme.kt`). The GPL-3.0 text and
  notice ship in `android/licenses/` (`prism_ui-GPL-3.0.txt`,
  `prism_ui-NOTICE.txt`).
- **material_color_utilities** — Copyright 2021 Google LLC, Apache License 2.0.
  The HCT solver that prism_ui vendors (`lib/hct/*`) is transcribed in
  `src/hct.rs` / `PrismColor.kt`.
- **JetBrains Mono** — Copyright JetBrains s.r.o., SIL Open Font License 1.1
  (`assets/JetBrainsMono-OFL.txt`, `android/licenses/JetBrainsMono-OFL.txt`).
- **Source Han Sans / Noto Sans CJK** — Copyright Adobe / Google, SIL Open
  Font License 1.1 (bundled UI font), 思源黑体.
