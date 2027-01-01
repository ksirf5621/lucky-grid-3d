//! Font loading, glyph rasterisation and a tiny immediate-mode UI layer.
//!
//! * Three faces, one ladder: Source Han Sans CN Regular (body) and Bold
//!   (labels, titles, display), both bundled (OFL), so Chinese and Latin text
//!   share one family; a system CJK collection is used only as a fallback for
//!   glyphs the bundled subset lacks. The digits on the 3D tiles stay in the
//!   bundled Liberation Sans Bold so the heavy tile numerals stay crisp.
//! * `build_digit_atlas` rasterises the ten digits 0-9 into a small static R8
//!   texture; the 3D tile shader composes any 1-5 digit number on the fly, so
//!   the draw range never needs a re-bake.
//! * `TextSystem` rasterises arbitrary UI strings (Chinese + Latin) into a
//!   dynamic glyph atlas and emits textured / rounded-rect / outline quads
//!   quads that the UI pipeline draws in screen space. The design-system icon
//!   set is pasted into the same atlas as small coverage bitmaps.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use fontdue::{Font, FontSettings};

/// Static digit atlas for the 3D tiles: ten digits in a 5 x 2 grid of cells.
/// Each cell is the digit's advance box at full size (the ink fills ~90 % of
/// the cell height), so cells laid side by side form a correctly spaced
/// number of any length. Keep in sync with `scene.wgsl`.
pub const DIGIT_ATLAS_W: u32 = 1280; // 5 columns x 256 px
pub const DIGIT_ATLAS_H: u32 = 704; // 2 rows x 352 px
pub const DIGIT_CELL_W: u32 = 256;
pub const DIGIT_CELL_H: u32 = 352;
pub const DIGIT_COLS: u32 = 5; // 2 rows hold the 10 digits

const UI_ATLAS_SIZE: u32 = 2048;

const LIBERATION_BOLD: &[u8] = include_bytes!("../assets/LiberationSans-Bold.ttf");
/// Google's Source Han Sans (思源黑体, Simplified Chinese subset, OFL). The
/// whole UI — Chinese and Latin alike — is set in it, so the desktop and the
/// Android build share one family. The 3D tile numerals keep Liberation Sans
/// Bold below.
const SOURCE_HAN_REGULAR: &[u8] = include_bytes!("../assets/SourceHanSansCN-Regular.otf");
const SOURCE_HAN_BOLD: &[u8] = include_bytes!("../assets/SourceHanSansCN-Bold.otf");
/// JetBrains Mono (OFL), the monospace face FlClash uses for ticker-style
/// numerals. It carries Latin digits only; CJK labels in a mono run fall back
/// to Source Han Sans, so "选项 ×3" still renders.
const JETBRAINS_MONO_REGULAR: &[u8] = include_bytes!("../assets/JetBrainsMono-Regular.ttf");
const JETBRAINS_MONO_BOLD: &[u8] = include_bytes!("../assets/JetBrainsMono-Bold.ttf");

/// Noto Sans CJK collections ship JP, KR, SC, TC, HK ... in this order; index 2
/// is Simplified Chinese.
const CJK_SC_COLLECTION_INDEX: u32 = 2;
const CJK_DIRS: &[&str] = &[
    "/usr/share/fonts/noto-cjk",
    "/usr/share/fonts/opentype/noto",
    "/usr/share/fonts/truetype/noto",
    "/usr/share/fonts/google-noto-cjk",
    "/usr/share/fonts/noto-cjk-vf",
];

/// Candidate CJK font files as `(path, collection index)`.
fn cjk_candidates(regular: bool) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    if cfg!(target_os = "windows") {
        let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
        let files: &[&str] = if regular {
            &["msyh.ttc", "simhei.ttf", "Deng.ttf", "simsun.ttc"]
        } else {
            &["msyhbd.ttc", "msyh.ttc", "simhei.ttf"]
        };
        for f in files {
            out.push((format!("{dir}\\Fonts\\{f}"), 0));
        }
    }
    let file = if regular {
        "NotoSansCJK-Regular.ttc"
    } else {
        "NotoSansCJK-Bold.ttc"
    };
    for dir in CJK_DIRS {
        out.push((format!("{dir}/{file}"), CJK_SC_COLLECTION_INDEX));
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FontStyle {
    Regular,
    Bold,
    /// Monospace numerals (JetBrains Mono): counts, weights, history chips.
    Mono,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    Left,
    Center,
    #[allow(dead_code)]
    Right,
}

/// One screen-space quad. `params.x` selects the fragment mode:
/// 0 = glyph/texture quad, 1 = rounded rect, 2 = rounded outline.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct UiQuad {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
    pub color: [f32; 4],
    pub params: [f32; 4],
}

impl UiQuad {
    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<UiQuad>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4
        ],
    };
}

#[derive(Clone, Copy)]
struct GlyphSlot {
    uv: [f32; 4],
    w: f32,
    h: f32,
    xmin: f32,
    /// Distance from the baseline up to the top edge of the bitmap.
    ytop: f32,
    advance: f32,
    has_bitmap: bool,
}

/// Font face slots. `entries[0]` is always the tile digit face.
const FACE_DIGITS: usize = 0;
const FACE_REGULAR: usize = 1;
const FACE_BOLD: usize = 2;
const FACE_MONO: usize = 3;
const FACE_MONO_BOLD: usize = 4;

struct Fonts {
    entries: Vec<Font>,
    cjk_regular: Option<usize>,
    cjk_bold: Option<usize>,
}

impl Fonts {
    fn load() -> Self {
        let digits = Font::from_bytes(LIBERATION_BOLD, FontSettings::default())
            .expect("bundled Liberation Sans Bold must be a valid font");
        let regular = Font::from_bytes(SOURCE_HAN_REGULAR, FontSettings::default())
            .expect("bundled Source Han Sans CN Regular must be a valid font");
        let bold = Font::from_bytes(SOURCE_HAN_BOLD, FontSettings::default())
            .expect("bundled Source Han Sans CN Bold must be a valid font");
        let mono = Font::from_bytes(JETBRAINS_MONO_REGULAR, FontSettings::default())
            .expect("bundled JetBrains Mono Regular must be a valid font");
        let mono_bold = Font::from_bytes(JETBRAINS_MONO_BOLD, FontSettings::default())
            .expect("bundled JetBrains Mono Bold must be a valid font");
        // The bundled Source Han Sans covers Simplified Chinese (and common
        // Latin / punctuation), so CJK is always available; a system CJK
        // collection is still loaded as a last-resort fallback for rare
        // glyphs the subset lacks.
        let mut entries = vec![digits, regular, bold, mono, mono_bold];

        let mut cjk_regular = Some(FACE_REGULAR);
        let mut cjk_bold = Some(FACE_BOLD);
        if let Some(f) = load_cjk(true) {
            cjk_regular = Some(entries.len());
            entries.push(f);
        }
        if let Some(f) = load_cjk(false) {
            cjk_bold = Some(entries.len());
            entries.push(f);
        }
        if cjk_regular.is_none() {
            cjk_regular = cjk_bold;
        }
        if cjk_bold.is_none() {
            cjk_bold = cjk_regular;
        }
        Self {
            entries,
            cjk_regular,
            cjk_bold,
        }
    }

    fn has_cjk(&self) -> bool {
        self.cjk_regular.is_some() || self.cjk_bold.is_some()
    }

    fn resolve(&self, style: FontStyle, ch: char) -> Option<usize> {
        let latin = match style {
            FontStyle::Bold => FACE_BOLD,
            FontStyle::Regular => FACE_REGULAR,
            FontStyle::Mono => FACE_MONO,
        };
        // Every style is set in Source Han Sans CN (Regular = body, Bold =
        // labels / titles / display); Mono is JetBrains Mono for Latin and
        // digits, falling through to Source Han Sans for CJK. A character
        // missing from the bundled subset first tries the system CJK
        // collection, then the other weight, before giving up.
        let order: [Option<usize>; 5] = match style {
            FontStyle::Bold => [Some(FACE_BOLD), self.cjk_bold, self.cjk_regular, Some(FACE_REGULAR), None],
            FontStyle::Regular => [Some(FACE_REGULAR), self.cjk_regular, self.cjk_bold, Some(FACE_BOLD), None],
            FontStyle::Mono => [Some(FACE_MONO_BOLD), Some(FACE_BOLD), self.cjk_bold, self.cjk_regular, Some(FACE_REGULAR)],
        };
        for idx in order.into_iter().flatten() {
            let font = &self.entries[idx];
            if ch.is_whitespace() || font.lookup_glyph_index(ch) != 0 {
                return Some(idx);
            }
        }
        let _ = latin;
        None
    }

    /// The font that supplies vertical metrics (ascent/descent) for a string.
    fn primary(&self, style: FontStyle, text: &str) -> usize {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .find_map(|c| self.resolve(style, c))
            .unwrap_or(match style {
                FontStyle::Bold => FACE_BOLD,
                FontStyle::Regular => FACE_REGULAR,
                FontStyle::Mono => FACE_MONO_BOLD,
            })
    }
}

fn load_cjk(regular: bool) -> Option<Font> {
    for (path, index) in cjk_candidates(regular) {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let settings = FontSettings {
            collection_index: index,
            ..Default::default()
        };
        match Font::from_bytes(bytes, settings) {
            Ok(font) => {
                log::info!("loaded CJK font {path} (collection {index})");
                return Some(font);
            }
            Err(err) => log::warn!("failed to parse {path}: {err}"),
        }
    }
    None
}

struct GlyphAtlas {
    size: u32,
    /// GPU handles; `None` in the headless (test) atlas, which measures text
    /// but never uploads pixels.
    texture: Option<wgpu::Texture>,
    view: Option<wgpu::TextureView>,
    sampler: Option<wgpu::Sampler>,
    pixels: Vec<u8>,
    pen_x: u32,
    pen_y: u32,
    row_h: u32,
    cache: HashMap<(u8, char, u32), Option<GlyphSlot>>,
    dirty: bool,
}

impl GlyphAtlas {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let mut atlas = Self::headless();
        let size = atlas.size;
        // The GPU path uses the real atlas size; the headless atlas is
        // smaller (measurement only) and never uploads.
        atlas.size = UI_ATLAS_SIZE;
        atlas.pixels = vec![0u8; (atlas.size * atlas.size) as usize];
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ui glyph atlas"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ui glyph sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let mut atlas = Self {
            size,
            texture: Some(texture),
            view: Some(view),
            sampler: Some(sampler),
            pixels: atlas.pixels,
            pen_x: 0,
            pen_y: 0,
            row_h: 0,
            cache: HashMap::new(),
            dirty: false,
        };
        atlas.upload(queue);
        atlas
    }

    /// Measurement-only atlas: rasterises glyphs to know their metrics and
    /// advance, but owns no GPU resources. Used by the headless UI tests.
    fn headless() -> Self {
        let size = UI_ATLAS_SIZE;
        Self {
            size,
            texture: None,
            view: None,
            sampler: None,
            pixels: vec![0u8; (size * size) as usize],
            pen_x: 0,
            pen_y: 0,
            row_h: 0,
            cache: HashMap::new(),
            dirty: false,
        }
    }

    fn upload(&mut self, queue: &wgpu::Queue) {
        if !self.dirty {
            return;
        }
        let Some(texture) = self.texture.as_ref() else {
            return;
        };
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.pixels,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(self.size),
                rows_per_image: Some(self.size),
            },
            wgpu::Extent3d {
                width: self.size,
                height: self.size,
                depth_or_array_layers: 1,
            },
        );
        self.dirty = false;
    }

    fn line_metrics(font: &Font, px: f32) -> (f32, f32) {
        match font.horizontal_line_metrics(px) {
            Some(m) => (m.ascent, m.descent),
            None => (px * 0.8, px * 0.2),
        }
    }

    fn get(
        &mut self,
        fonts: &Fonts,
        style: FontStyle,
        ch: char,
        px: u32,
    ) -> Option<GlyphSlot> {
        let font_idx = fonts.resolve(style, ch)?;
        let key = (font_idx as u8, ch, px);
        if let Some(cached) = self.cache.get(&key) {
            return *cached;
        }

        let font = &fonts.entries[font_idx];
        let px_f = px as f32;

        if ch.is_whitespace() {
            let advance = font
                .metrics(ch, px_f)
                .advance_width
                .max(px_f * 0.28);
            let slot = GlyphSlot {
                uv: [0.0; 4],
                w: 0.0,
                h: 0.0,
                xmin: 0.0,
                ytop: 0.0,
                advance,
                has_bitmap: false,
            };
            self.cache.insert(key, Some(slot));
            return Some(slot);
        }

        let (metrics, bitmap) = font.rasterize(ch, px_f);
        if metrics.width == 0 || metrics.height == 0 {
            let slot = GlyphSlot {
                uv: [0.0; 4],
                w: 0.0,
                h: 0.0,
                xmin: 0.0,
                ytop: 0.0,
                advance: metrics.advance_width,
                has_bitmap: false,
            };
            self.cache.insert(key, Some(slot));
            return Some(slot);
        }

        const PAD: u32 = 1;
        let w = metrics.width as u32;
        let h = metrics.height as u32;
        let alloc_w = w + PAD * 2;
        let alloc_h = h + PAD * 2;

        if self.pen_x + alloc_w > self.size {
            self.pen_x = 0;
            self.pen_y += self.row_h;
            self.row_h = 0;
        }
        if self.pen_y + alloc_h > self.size {
            log::warn!("UI glyph atlas is full; dropping glyph {ch:?}");
            self.cache.insert(key, None);
            return None;
        }

        let x0 = self.pen_x + PAD;
        let y0 = self.pen_y + PAD;
        self.pen_x += alloc_w;
        self.row_h = self.row_h.max(alloc_h);

        let size = self.size as usize;
        for row in 0..h as usize {
            let dst = (y0 as usize + row) * size + x0 as usize;
            let src = row * metrics.width;
            self.pixels[dst..dst + metrics.width]
                .copy_from_slice(&bitmap[src..src + metrics.width]);
        }
        self.dirty = true;

        let size_f = self.size as f32;
        let slot = GlyphSlot {
            uv: [
                x0 as f32 / size_f,
                y0 as f32 / size_f,
                (x0 + w) as f32 / size_f,
                (y0 + h) as f32 / size_f,
            ],
            w: w as f32,
            h: h as f32,
            xmin: metrics.xmin as f32,
            ytop: (metrics.ymin + metrics.height as i32) as f32,
            advance: metrics.advance_width,
            has_bitmap: true,
        };
        self.cache.insert(key, Some(slot));
        Some(slot)
    }
}

impl GlyphAtlas {
    /// Paste a 24 x 24 icon coverage bitmap into the atlas and return its UV rect.
    fn add_icon(&mut self, bm: &[f32; 24 * 24]) -> Option<[f32; 4]> {
        self.add_image(24, 24, bm)
    }

    /// Paste a `w` x `h` coverage bitmap (row-major, 0..1) into the atlas.
    fn add_image(&mut self, w: u32, h: u32, bm: &[f32]) -> Option<[f32; 4]> {
        const PAD: u32 = 1;
        if bm.len() < (w * h) as usize || w == 0 || h == 0 {
            return None;
        }
        let alloc_w = w + PAD * 2;
        let alloc_h = h + PAD * 2;
        if self.pen_x + alloc_w > self.size {
            self.pen_x = 0;
            self.pen_y += self.row_h;
            self.row_h = 0;
        }
        if self.pen_y + alloc_h > self.size {
            return None;
        }
        let x0 = self.pen_x + PAD;
        let y0 = self.pen_y + PAD;
        self.pen_x += alloc_w;
        self.row_h = self.row_h.max(alloc_h);
        let size = self.size as usize;
        for row in 0..h as usize {
            let dst = (y0 as usize + row) * size + x0 as usize;
            for col in 0..w as usize {
                self.pixels[dst + col] = (bm[row * w as usize + col] * 255.0 + 0.5) as u8;
            }
        }
        self.dirty = true;
        let sf = self.size as f32;
        Some([
            x0 as f32 / sf,
            y0 as f32 / sf,
            (x0 + w) as f32 / sf,
            (y0 + h) as f32 / sf,
        ])
    }
}

/// A tiny immediate-mode text + shape builder backed by a dynamic glyph atlas.
pub struct TextSystem {
    fonts: Fonts,
    atlas: GlyphAtlas,
    /// UV rectangles of the design-system icons rasterised into the atlas.
    icons: [Option<[f32; 4]>; crate::icons::ALL_ICONS.len()],
    /// UV rects of the pointer (vinette) radial fade images, pasted lazily.
    pointer_images: [Option<[f32; 4]>; WHEEL_POINTER_STYLES],
    pub quads: Vec<UiQuad>,
}

/// Number of pointer styles the wheel offers: vinette (radial fade) and cone.
pub const WHEEL_POINTER_STYLES: usize = 2;
const POINTER_IMAGE_PX: u32 = 64;

/// Coverage image for pointer style `k` on the `POINTER_IMAGE_PX` square:
/// `u = 0` is the wide base, `u = 1` the tip, `v` across. The radial fade
/// falls off from the base (opaque) to the tip (clear), the cone fades across
/// its width as well.
fn pointer_image(style: usize) -> Vec<u8> {
    let n = POINTER_IMAGE_PX as usize;
    let mut px = vec![0u8; n * n];
    for y in 0..n {
        for x in 0..n {
            let u = (x as f32 + 0.5) / n as f32; // 0 base .. 1 tip
            let v = (y as f32 + 0.5) / n as f32; // across
            let along = (1.0 - u).powf(1.25) * 0.82 + 0.18 * (1.0 - u);
            let across = if style == 0 {
                1.0 - (2.0 * v - 1.0).abs().powf(1.6) * 0.45
            } else {
                // the cone narrows toward the tip
                let half = 1.0 - u;
                let d = ((2.0 * v - 1.0).abs() - half).abs();
                (1.0 - d * 6.0).clamp(0.0, 1.0)
            };
            px[y * n + x] = (along * across * 255.0).clamp(0.0, 255.0) as u8;
        }
    }
    px
}

impl TextSystem {
    /// UV rect of pointer image `style`, pasted into the atlas on first use.
    pub fn pointer_image_uv(&mut self, style: usize) -> Option<[f32; 4]> {
        let k = style % WHEEL_POINTER_STYLES;
        if let Some(uv) = self.pointer_images[k] {
            return Some(uv);
        }
        let img = pointer_image(k);
        let uv = self.atlas.add_image(POINTER_IMAGE_PX, POINTER_IMAGE_PX, &img.iter().map(|b| *b as f32 / 255.0).collect::<Vec<_>>());
        self.pointer_images[k] = uv;
        uv
    }
}

impl TextSystem {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let fonts = Fonts::load();
        let mut atlas = GlyphAtlas::new(device, queue);
        let mut icons = [None; crate::icons::ALL_ICONS.len()];
        for (k, &icon) in crate::icons::ALL_ICONS.iter().enumerate() {
            icons[k] = atlas.add_icon(&crate::icons::icon_bitmap(icon, 2.0));
        }
        atlas.upload(queue);
        Self {
            fonts,
            atlas,
            icons,
            pointer_images: [None; WHEEL_POINTER_STYLES],
            quads: Vec::with_capacity(512),
        }
    }

    /// CPU-only text system for headless layout tests: same font loading,
    /// glyph metrics, measurement and quad emission as the renderer, but no
    /// wgpu device. Positions come out in pixels (scale 1.0).
    #[cfg(test)]
    pub fn headless() -> Self {
        let fonts = Fonts::load();
        let atlas = GlyphAtlas::headless();
        let mut icons = [None; crate::icons::ALL_ICONS.len()];
        for (k, &_icon) in crate::icons::ALL_ICONS.iter().enumerate() {
            // CPU-only "atlas" rects: every icon gets its own slot so the
            // tests can tell icons apart in the quad stream.
            let slot = if k % 8 == 0 { 0.0 } else { k as f32 * 0.1 };
            icons[k] = Some([slot, 0.0, slot + 0.001, 0.001]);
        }
        Self {
            fonts,
            atlas,
            icons,
            pointer_images: [None; WHEEL_POINTER_STYLES],
            quads: Vec::with_capacity(512),
        }
    }

    pub fn has_cjk(&self) -> bool {
        self.fonts.has_cjk()
    }

    pub fn atlas_view(&self) -> &wgpu::TextureView {
        self.atlas
            .view
            .as_ref()
            .expect("GPU text system has an atlas view")
    }

    pub fn sampler(&self) -> &wgpu::Sampler {
        self.atlas
            .sampler
            .as_ref()
            .expect("GPU text system has an atlas sampler")
    }

    pub fn begin_frame(&mut self) {
        self.quads.clear();
    }

    pub fn upload(&mut self, queue: &wgpu::Queue) {
        self.atlas.upload(queue);
    }

    /// Rasterise the digits 0-9 into the static R8 digit atlas (see
    /// `DIGIT_ATLAS_W` / `DIGIT_ATLAS_H`). Digit `d` lives in cell
    /// `(d % DIGIT_COLS, d / DIGIT_COLS)`, centred in its advance box.
    pub fn build_digit_atlas(&self) -> Vec<u8> {
        let font = &self.fonts.entries[FACE_DIGITS];
        let mut pixels = vec![0u8; (DIGIT_ATLAS_W * DIGIT_ATLAS_H) as usize];
        let cell = DIGIT_CELL_W as f32;
        // Liberation Sans digits advance 0.556 em: size the font so one digit
        // advance equals the cell width (cap height ~0.69 em -> ~90 % of the
        // 352 px cell), matching the Android digit atlas.
        let px = cell / 0.556;
        for d in 0..10u32 {
            let ch = char::from_digit(d, 10).unwrap();
            let (metrics, bitmap) = font.rasterize(ch, px);
            let col = d % DIGIT_COLS;
            let row = d / DIGIT_COLS;
            let cell_x = (col * DIGIT_CELL_W) as i32;
            let cell_y = (row * DIGIT_CELL_H) as i32;
            // centre the glyph's ink box inside the cell. The bitmap rows are
            // stored flipped: the tile shader maps v = 0 to the near edge of
            // the top face, so the glyph's top row belongs at the bottom of
            // the cell for the digit to read upright on screen.
            let box_w = metrics.width as i32;
            let box_h = metrics.height as i32;
            let target_left = cell_x + ((DIGIT_CELL_W as i32) - box_w) / 2;
            let target_top = cell_y + ((DIGIT_CELL_H as i32) - box_h) / 2;
            for gy in 0..metrics.height {
                for gx in 0..metrics.width {
                    let v = bitmap[gy * metrics.width + gx];
                    if v == 0 {
                        continue;
                    }
                    let px_x = target_left + gx as i32;
                    let px_y = target_top + (box_h - 1 - gy as i32);
                    if px_x < 0
                        || px_y < 0
                        || px_x >= DIGIT_ATLAS_W as i32
                        || px_y >= DIGIT_ATLAS_H as i32
                    {
                        continue;
                    }
                    let idx = (px_y as u32 * DIGIT_ATLAS_W + px_x as u32) as usize;
                    pixels[idx] = pixels[idx].max(v);
                }
            }
        }
        pixels
    }

    /// (ascent, descent) in pixels of the primary font for `text`.
    fn line_metrics(&self, text: &str, px: f32, style: FontStyle) -> (f32, f32) {
        let idx = self.fonts.primary(style, text);
        GlyphAtlas::line_metrics(&self.fonts.entries[idx], px)
    }

    /// y coordinate to pass as `top` so the line box is vertically centred on
    /// `center_y`.
    pub fn centered_top(&self, text: &str, px: f32, style: FontStyle, center_y: f32) -> f32 {
        let (ascent, descent) = self.line_metrics(text, px, style);
        center_y - (ascent + descent) * 0.5
    }

    #[allow(dead_code)]
    pub fn measure(&mut self, text: &str, px: f32, style: FontStyle) -> f32 {
        self.measure_tracked(text, px, style, 0.0)
    }

    /// Advance width with per-glyph tracking (`tracking_em` in ems). Large
    /// display text takes slightly negative tracking; small caps labels take
    /// slightly positive tracking.
    pub fn measure_tracked(
        &mut self,
        text: &str,
        px: f32,
        style: FontStyle,
        tracking_em: f32,
    ) -> f32 {
        let px_i = px.round().max(1.0) as u32;
        let track = tracking_em * px_i as f32;
        let mut total = 0.0;
        let mut count = 0usize;
        for ch in text.chars() {
            if let Some(slot) = self.atlas.get(&self.fonts, style, ch, px_i) {
                total += slot.advance;
                count += 1;
            }
        }
        if count > 0 {
            total += track * (count - 1) as f32;
        }
        total
    }

    /// Draw a single line of text with its line-box top at `top`.
    /// Returns the advance width in pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        text: &str,
        x: f32,
        top: f32,
        px: f32,
        style: FontStyle,
        color: [f32; 4],
        align: Align,
    ) -> f32 {
        self.text_tracked(text, x, top, px, style, color, align, 0.0)
    }

    /// Like [`Self::text`], with size-specific tracking in ems.
    #[allow(clippy::too_many_arguments)]
    pub fn text_tracked(
        &mut self,
        text: &str,
        x: f32,
        top: f32,
        px: f32,
        style: FontStyle,
        color: [f32; 4],
        align: Align,
        tracking_em: f32,
    ) -> f32 {
        let px_i = px.round().max(1.0) as u32;
        let track = tracking_em * px_i as f32;
        let (ascent, _descent) = self.line_metrics(text, px_i as f32, style);
        let baseline = (top + ascent).round();

        let mut glyphs: Vec<(GlyphSlot, f32)> = Vec::with_capacity(text.len());
        let mut pen = 0.0f32;
        for ch in text.chars() {
            if let Some(slot) = self.atlas.get(&self.fonts, style, ch, px_i) {
                glyphs.push((slot, pen));
                pen += slot.advance + track;
            } else if px >= 24.0 {
                log::warn!("TEXT_MISS {text:?}: no slot for {ch:?} in {style:?}");
            }
        }
        let total = if glyphs.is_empty() { 0.0 } else { pen - track };
        let start = match align {
            Align::Left => x,
            Align::Center => x - total * 0.5,
            Align::Right => x - total,
        };
        let start = start.round();
        for (slot, rel) in glyphs {
            if slot.has_bitmap {
                self.quads.push(UiQuad {
                    rect: [
                        start + rel.round() + slot.xmin,
                        baseline - slot.ytop,
                        slot.w,
                        slot.h,
                    ],
                    uv: [slot.uv[0], slot.uv[1], slot.uv[2] - slot.uv[0], slot.uv[3] - slot.uv[1]],
                    color,
                    params: [0.0, 0.0, 0.0, 1.0],
                });
            }
        }
        total
    }

    /// Draw a design-system icon centred on `(cx, cy)` at `size` pixels.
    pub fn icon(&mut self, icon: crate::icons::Icon, cx: f32, cy: f32, size: f32, color: [f32; 4]) {
        let mut uv = [0.0f32; 4];
        for (k, &i) in crate::icons::ALL_ICONS.iter().enumerate() {
            if i as u8 == icon as u8 {
                // Icons are stored as (u0, v0, u1, v1) corners; emit the
                // "corner + span" format the shader reads.
                match self.icons[k] {
                    Some(r) => uv = [r[0], r[1], r[2] - r[0], r[3] - r[1]],
                    None => return,
                }
            }
        }
        self.quads.push(UiQuad {
            rect: [cx - size * 0.5, cy - size * 0.5, size, size],
            uv,
            color,
            params: [0.0, 0.0, 0.0, 1.0],
        });
    }

    /// Filled rounded rectangle.
    pub fn rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: [f32; 4]) {
        self.quads.push(UiQuad {
            rect: [x, y, w, h],
            uv: [0.0; 4],
            color,
            params: [1.0, radius, 0.0, 0.0],
        });
    }

    /// A filled rectangle rotated by `angle` radians (screen space, positive
    /// = clockwise in a y-down frame) around its centre `(cx, cy)`. The quad
    /// carries the axis-aligned bounding box of the rotated rectangle (tests
    /// see a rect); the fragment shader rotates the local offset back before
    /// evaluating the rounded-box SDF. `rot_scale` < 1 squashes the box along
    /// its local x axis (the foreshortened pointer cone).
    #[allow(clippy::too_many_arguments)]
    pub fn rounded_rect_rot(&mut self, cx: f32, cy: f32, w: f32, h: f32, radius: f32, angle: f32, rot_scale: f32, color: [f32; 4]) {
        let (s, c) = angle.sin_cos();
        let lw = w * rot_scale;
        let bw = (lw * c.abs() + h * s.abs()).max(1.0);
        let bh = (lw * s.abs() + h * c.abs()).max(1.0);
        self.quads.push(UiQuad {
            rect: [cx - bw * 0.5, cy - bh * 0.5, bw, bh],
            uv: [0.0, 3.5, 0.002, 3.5],
            color,
            params: [1.5, radius, angle, rot_scale],
        });
    }

    /// Text rotated by `angle` radians around its centre `(cx, cy)`. The
    /// glyphs are ordinary glyph quads plus a per-glyph rotation carried in
    /// params.z/.w; the UI shader rotates each glyph around its centre. A
    /// glyph missing from the atlas is skipped but its advance is kept, so
    /// mixed CJK / Latin labels stay centred. Returns the advance width.
    #[allow(clippy::too_many_arguments)]
    pub fn text_rotated(
        &mut self,
        text: &str,
        cx: f32,
        cy: f32,
        px: f32,
        style: FontStyle,
        color: [f32; 4],
        tracking_em: f32,
        angle: f32,
    ) -> f32 {
        let px_i = px.round().max(1.0) as u32;
        let track = tracking_em * px_i as f32;
        let (ascent, descent) = self.line_metrics(text, px_i as f32, style);
        let mut glyphs: Vec<(Option<GlyphSlot>, f32, f32)> = Vec::with_capacity(text.len());
        let mut pen = 0.0f32;
        for ch in text.chars() {
            match self.atlas.get(&self.fonts, style, ch, px_i) {
                Some(slot) => {
                    let adv = slot.advance;
                    glyphs.push((Some(slot), pen, adv));
                    pen += adv + track;
                }
                None => {
                    let adv = self.fallback_advance(ch, px_i as f32);
                    glyphs.push((None, pen, adv));
                    pen += adv + track;
                }
            }
        }
        let total = if glyphs.is_empty() { 0.0 } else { pen - track };
        let base_y = ascent - (ascent + descent) * 0.5;
        let (sa, ca) = angle.sin_cos();
        for (slot, rel, _) in glyphs {
            let Some(slot) = slot else { continue };
            if !slot.has_bitmap {
                continue;
            }
            // glyph centre in the unrotated text frame
            let gx = -total * 0.5 + rel + slot.advance * 0.5;
            let gy = base_y;
            let qx = cx + gx * ca - gy * sa;
            let qy = cy + gx * sa + gy * ca;
            let (w, h) = (slot.w, slot.h);
            let rw = (w * ca.abs() + h * sa.abs()).max(1.0);
            let rh = (w * sa.abs() + h * ca.abs()).max(1.0);
            self.quads.push(UiQuad {
                rect: [qx - rw * 0.5, qy - rh * 0.5, rw, rh],
                uv: [slot.uv[0], slot.uv[1], slot.uv[2] - slot.uv[0], slot.uv[3] - slot.uv[1]],
                color,
                params: [0.25, 0.0, angle, 1.0],
            });
        }
        total
    }

    /// Atlas image (`uv` rect) fitted into a rotated, squashed rectangle:
    /// local +x spans `w` scaled by `rot_scale`, local y spans `h`. `uv` is
    /// the image's atlas rect `[u0, v0, u1, v1]` (as returned by
    /// `pointer_image_uv`); the shader samples the image with the fragment's
    /// position inside the unrotated local box.
    #[allow(clippy::too_many_arguments)]
    pub fn uv_rect_rot(&mut self, cx: f32, cy: f32, w: f32, h: f32, uv: [f32; 4], angle: f32, rot_scale: f32, color: [f32; 4]) {
        let (s, c) = angle.sin_cos();
        let lw = w * rot_scale;
        let bw = (lw * c.abs() + h * s.abs()).max(1.0);
        let bh = (lw * s.abs() + h * c.abs()).max(1.0);
        // uv.xy = atlas corner, uv.zw = (du, dv) span of the image
        let span = [uv[0], uv[1], uv[2] - uv[0], uv[3] - uv[1]];
        self.quads.push(UiQuad {
            rect: [cx - bw * 0.5, cy - bh * 0.5, bw, bh],
            uv: span,
            color,
            params: [4.5, 0.0, angle, rot_scale],
        });
    }

    /// Rotated icon: the atlas icon quad centred on `(cx, cy)`, rotated by
    /// `angle` around its centre and squashed along its local x axis by
    /// `rot_scale` (placed in the wheel's tilted plane). The atlas UVs are
    /// remapped through the unrotated icon plane in the fragment shader.
    #[allow(clippy::too_many_arguments)]
    pub fn icon_rotated(&mut self, icon: crate::icons::Icon, cx: f32, cy: f32, size: f32, angle: f32, rot_scale: f32, color: [f32; 4]) {
        let mut uv = [0.0f32; 4];
        for (k, &i) in crate::icons::ALL_ICONS.iter().enumerate() {
            if i as u8 == icon as u8 {
                match self.icons[k] {
                    Some(r) => uv = r,
                    None => return,
                }
            }
        }
        let (s, c) = angle.sin_cos();
        let lw = size * rot_scale;
        let bw = (lw * c.abs() + size * s.abs()).max(1.0);
        let bh = (lw * s.abs() + size * c.abs()).max(1.0);
        // mode 0.3 = rotated icon: uv = (u0, v0, du, dv), the icon's atlas corner and span
        let span = [uv[0], uv[1], uv[2] - uv[0], uv[3] - uv[1]];
        self.quads.push(UiQuad {
            rect: [cx - bw * 0.5, cy - bh * 0.5, bw, bh],
            uv: span,
            color,
            params: [0.3, 0.0, angle, rot_scale],
        });
    }

    /// Advance width of a character that has no glyph in the size's primary
    /// font: a full-width em for CJK / wide characters, half an em otherwise.
    fn fallback_advance(&self, ch: char, px: f32) -> f32 {
        let wide = matches!(ch as u32, 0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6);
        if ch == ' ' {
            return px * 0.28;
        }
        if wide { px * 1.0 } else { px * 0.55 }
    }

    /// Disc of radius `r` centred at `(cx, cy)` (just a rounded rect with the
    /// corner radius clamped to half the size by the shader).
    #[allow(dead_code)]
    pub fn disc(&mut self, cx: f32, cy: f32, r: f32, color: [f32; 4]) {
        self.rounded_rect(cx - r, cy - r, r * 2.0, r * 2.0, r, color);
    }

    /// Rounded rectangle outline of the given thickness (drawn inside the rect).
    /// Used only for the 2 px keyboard focus ring.
    #[allow(clippy::too_many_arguments)]
    pub fn rounded_outline(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        thickness: f32,
        color: [f32; 4],
    ) {
        self.quads.push(UiQuad {
            rect: [x, y, w, h],
            uv: [0.0; 4],
            color,
            params: [2.0, radius, thickness, 0.0],
        });
    }
}
