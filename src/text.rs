//! Font loading, glyph rasterisation and a tiny immediate-mode UI layer.
//!
//! * Three faces, one ladder: Noto Sans Regular (body), Noto Sans Bold
//!   (labels, titles, display) and Noto Sans CJK when the system has it, so
//!   Chinese and Latin text share one family. The digits on the 3D tiles stay
//!   in the bundled Liberation Sans Bold so the heavy tile numerals stay
//!   crisp.
//! * `build_digit_atlas` rasterises the ten digits 0-9 into a small static R8
//!   texture; the 3D tile shader composes any 1-5 digit number on the fly, so
//!   the draw range never needs a re-bake.
//! * `TextSystem` rasterises arbitrary UI strings (Chinese + Latin) into a
//!   dynamic glyph atlas and emits textured / rounded-rect / outline / shadow
//!   quads that the UI pipeline draws in screen space. The design-system icon
//!   set is pasted into the same atlas as small coverage bitmaps.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use fontdue::{Font, FontSettings};

/// Static digit atlas for the 3D tiles: ten digits in a 5 x 2 grid of cells.
/// Each cell is the digit's advance box, so cells laid side by side form a
/// correctly spaced number of any length. Keep in sync with `scene.wgsl`.
pub const DIGIT_ATLAS_W: u32 = 1280; // 5 columns x 256 px
pub const DIGIT_ATLAS_H: u32 = 704; // 2 rows x 352 px
pub const DIGIT_CELL_W: u32 = 256;
pub const DIGIT_CELL_H: u32 = 352;
pub const DIGIT_COLS: u32 = 5; // 2 rows hold the 10 digits

const UI_ATLAS_SIZE: u32 = 2048;

const LIBERATION_BOLD: &[u8] = include_bytes!("../assets/LiberationSans-Bold.ttf");
const NOTO_REGULAR: &[u8] = include_bytes!("../assets/NotoSans-Regular.ttf");
const NOTO_BOLD: &[u8] = include_bytes!("../assets/NotoSans-Bold.ttf");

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
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// One screen-space quad. `params.x` selects the fragment mode:
/// 0 = glyph/texture quad, 1 = rounded rect, 2 = rounded outline, 3 = soft shadow.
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

struct Fonts {
    entries: Vec<Font>,
    cjk_regular: Option<usize>,
    cjk_bold: Option<usize>,
}

impl Fonts {
    fn load() -> Self {
        let digits = Font::from_bytes(LIBERATION_BOLD, FontSettings::default())
            .expect("bundled Liberation Sans Bold must be a valid font");
        let regular = Font::from_bytes(NOTO_REGULAR, FontSettings::default())
            .expect("bundled Noto Sans Regular must be a valid font");
        let bold = Font::from_bytes(NOTO_BOLD, FontSettings::default())
            .expect("bundled Noto Sans Bold must be a valid font");
        let mut entries = vec![digits, regular, bold];

        let mut cjk_regular = None;
        let mut cjk_bold = None;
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
        if cjk_regular.is_none() {
            log::warn!(
                "no CJK font found - falling back to English UI labels (looked for {:?})",
                cjk_candidates(true)
            );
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
        };
        // Noto Sans Regular carries the body text; Noto Sans Bold the labels.
        // CJK falls back to the system collection, then Latin crosses over to
        // the other weight before giving up.
        let order: [Option<usize>; 4] = match style {
            FontStyle::Bold => [Some(FACE_BOLD), self.cjk_bold, self.cjk_regular, Some(FACE_REGULAR)],
            FontStyle::Regular => [Some(FACE_REGULAR), self.cjk_regular, self.cjk_bold, Some(FACE_BOLD)],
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
        const ICON: u32 = 24;
        const PAD: u32 = 1;
        let alloc = ICON + PAD * 2;
        if self.pen_x + alloc > self.size {
            self.pen_x = 0;
            self.pen_y += self.row_h;
            self.row_h = 0;
        }
        if self.pen_y + alloc > self.size {
            return None;
        }
        let x0 = self.pen_x + PAD;
        let y0 = self.pen_y + PAD;
        self.pen_x += alloc;
        self.row_h = self.row_h.max(alloc);
        let size = self.size as usize;
        for row in 0..ICON as usize {
            let dst = (y0 as usize + row) * size + x0 as usize;
            for col in 0..ICON as usize {
                self.pixels[dst + col] = (bm[row * ICON as usize + col] * 255.0 + 0.5) as u8;
            }
        }
        self.dirty = true;
        let sf = self.size as f32;
        Some([
            x0 as f32 / sf,
            y0 as f32 / sf,
            (x0 + ICON) as f32 / sf,
            (y0 + ICON) as f32 / sf,
        ])
    }
}

/// A tiny immediate-mode text + shape builder backed by a dynamic glyph atlas.
pub struct TextSystem {
    fonts: Fonts,
    atlas: GlyphAtlas,
    /// UV rectangles of the design-system icons rasterised into the atlas.
    icons: [Option<[f32; 4]>; crate::icons::ALL_ICONS.len()],
    pub quads: Vec<UiQuad>,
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
        let px = cell * 0.82;
        for d in 0..10u32 {
            let ch = char::from_digit(d, 10).unwrap();
            let (metrics, bitmap) = font.rasterize(ch, px);
            let col = d % DIGIT_COLS;
            let row = d / DIGIT_COLS;
            let cell_x = (col * DIGIT_CELL_W) as i32;
            let cell_y = (row * DIGIT_CELL_H) as i32;
            // centre the glyph's ink box inside the cell
            let box_w = metrics.width as i32;
            let box_h = metrics.height as i32;
            let ink_left = metrics.xmin;
            let ink_bottom = metrics.ymin;
            let ink_top = ink_bottom + box_h;
            let target_left = cell_x + ((DIGIT_CELL_W as i32) - box_w) / 2;
            let target_top = cell_y + ((DIGIT_CELL_H as i32) - box_h) / 2;
            let x0 = target_left - ink_left;
            let baseline = target_top + ink_top;
            for gy in 0..metrics.height {
                for gx in 0..metrics.width {
                    let v = bitmap[gy * metrics.width + gx];
                    if v == 0 {
                        continue;
                    }
                    let px_x = x0 + gx as i32;
                    let px_y = baseline - (ink_bottom + gy as i32);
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
                    uv: slot.uv,
                    color,
                    params: [0.0, 0.0, 0.0, 0.0],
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
                match self.icons[k] {
                    Some(r) => uv = r,
                    None => return,
                }
            }
        }
        self.quads.push(UiQuad {
            rect: [cx - size * 0.5, cy - size * 0.5, size, size],
            uv,
            color,
            params: [0.0, 0.0, 0.0, 0.0],
        });
    }

    /// Text with a soft dark drop shadow underneath (keeps labels legible over
    /// the 3D scene).
    #[allow(clippy::too_many_arguments)]
    pub fn text_shadowed(
        &mut self,
        text: &str,
        x: f32,
        top: f32,
        px: f32,
        style: FontStyle,
        color: [f32; 4],
        align: Align,
        shadow_offset: f32,
        tracking_em: f32,
    ) -> f32 {
        let alpha = color[3];
        self.text_tracked(
            text,
            x,
            top + shadow_offset,
            px,
            style,
            [0.0, 0.0, 0.0, 0.55 * alpha],
            align,
            tracking_em,
        );
        self.text_tracked(text, x, top, px, style, color, align, tracking_em)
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

    /// Soft drop shadow for a rounded rect; `blur` is the spread in pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn soft_shadow(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, blur: f32, color: [f32; 4]) {
        self.quads.push(UiQuad {
            rect: [x, y, w, h],
            uv: [0.0; 4],
            color,
            params: [3.0, radius, blur, 0.0],
        });
    }
}
