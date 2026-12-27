//! Font loading, glyph rasterisation and a tiny immediate-mode UI layer.
//!
//! * `build_number_atlas` bakes the numbers of the current draw range (up to
//!   144 values) into one R8 texture that the 3D tile shader samples.
//! * `TextSystem` rasterises arbitrary UI strings (Chinese + Latin) into a
//!   dynamic glyph atlas and emits textured / rounded-rect quads that the UI
//!   pipeline draws in screen space.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use fontdue::{Font, FontSettings};

pub const NUM_ATLAS_SIZE: u32 = 2048;
pub const NUM_CELL: u32 = 170;
pub const NUM_COLS: u32 = 12;

const UI_ATLAS_SIZE: u32 = 2048;

const LIBERATION_BOLD: &[u8] = include_bytes!("../assets/LiberationSans-Bold.ttf");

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
///
/// * Windows ships Microsoft YaHei (`msyh.ttc` regular / `msyhbd.ttc` bold,
///   collection index 0) in `%WINDIR%\Fonts`, with SimHei / DengXian / SimSun as
///   fallbacks.
/// * Linux distros ship Noto Sans CJK (collection index 2 = Simplified Chinese).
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

struct Fonts {
    entries: Vec<Font>,
    cjk_regular: Option<usize>,
    cjk_bold: Option<usize>,
}

impl Fonts {
    fn load() -> Self {
        let latin = Font::from_bytes(LIBERATION_BOLD, FontSettings::default())
            .expect("bundled Liberation Sans Bold must be a valid font");
        let mut entries = vec![latin];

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
        let order: [Option<usize>; 4] = match style {
            FontStyle::Bold => [Some(0), self.cjk_bold, self.cjk_regular, None],
            FontStyle::Regular => [self.cjk_regular, self.cjk_bold, Some(0), None],
        };
        for idx in order.into_iter().flatten() {
            let font = &self.entries[idx];
            if ch.is_whitespace() || font.lookup_glyph_index(ch) != 0 {
                return Some(idx);
            }
        }
        None
    }

    /// The font that supplies vertical metrics (ascent/descent) for a string.
    fn primary(&self, style: FontStyle, text: &str) -> usize {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .find_map(|c| self.resolve(style, c))
            .unwrap_or(match style {
                FontStyle::Bold => 0,
                FontStyle::Regular => self.cjk_regular.unwrap_or(0),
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
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    pixels: Vec<u8>,
    pen_x: u32,
    pen_y: u32,
    row_h: u32,
    cache: HashMap<(u8, char, u32), Option<GlyphSlot>>,
    dirty: bool,
}

impl GlyphAtlas {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let size = UI_ATLAS_SIZE;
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
        let pixels = vec![0u8; (size * size) as usize];
        let mut atlas = Self {
            size,
            texture,
            view,
            sampler,
            pixels,
            pen_x: 0,
            pen_y: 0,
            row_h: 0,
            cache: HashMap::new(),
            dirty: true,
        };
        atlas.upload(queue);
        atlas
    }

    fn upload(&mut self, queue: &wgpu::Queue) {
        if !self.dirty {
            return;
        }
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.texture,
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
            None => (px * 0.88, -px * 0.2),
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
        let (ascent, _descent) = Self::line_metrics(font, px_f);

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
        let _ = ascent;
        self.cache.insert(key, Some(slot));
        Some(slot)
    }
}

/// A tiny immediate-mode text + shape builder backed by a dynamic glyph atlas.
pub struct TextSystem {
    fonts: Fonts,
    atlas: GlyphAtlas,
    pub quads: Vec<UiQuad>,
}

impl TextSystem {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let fonts = Fonts::load();
        let atlas = GlyphAtlas::new(device, queue);
        Self {
            fonts,
            atlas,
            quads: Vec::with_capacity(512),
        }
    }

    pub fn has_cjk(&self) -> bool {
        self.fonts.has_cjk()
    }

    pub fn atlas_view(&self) -> &wgpu::TextureView {
        &self.atlas.view
    }

    pub fn sampler(&self) -> &wgpu::Sampler {
        &self.atlas.sampler
    }

    pub fn begin_frame(&mut self) {
        self.quads.clear();
    }

    pub fn upload(&mut self, queue: &wgpu::Queue) {
        self.atlas.upload(queue);
    }

    /// Bake the tile numbers `min..=max` into a square R8 texture, one cell per
    /// value in row-major order (at most `NUM_COLS * NUM_COLS` = 144 values).
    /// Returns the pixels and a table of UV rects indexed by `value - min`.
    pub fn build_number_atlas(&self, min: usize, max: usize) -> (Vec<u8>, Vec<[f32; 4]>) {
        let font = &self.fonts.entries[0];
        let size = NUM_ATLAS_SIZE;
        let max_cells = (NUM_COLS * NUM_COLS) as usize;
        let count = (max.saturating_sub(min) + 1).clamp(1, max_cells);
        let max = min + count - 1;
        let mut pixels = vec![0u8; (size * size) as usize];
        let mut cells = vec![[0.0f32; 4]; count];

        // three-digit values need a smaller face to stay inside their cell
        let font_px = match max.to_string().len() {
            1 => 126.0f32,
            2 => 108.0f32,
            _ => 78.0f32,
        };
        let mut glyphs: HashMap<char, (fontdue::Metrics, Vec<u8>)> = HashMap::new();
        for d in '0'..='9' {
            glyphs.insert(d, font.rasterize(d, font_px));
        }

        for (idx, n) in (min..=max).enumerate() {
            let cell = idx as u32;
            let cx = (cell % NUM_COLS) * NUM_CELL;
            let cy = (cell / NUM_COLS) * NUM_CELL;

            let mut pen = 0i32;
            let mut min_x = i32::MAX;
            let mut max_x = i32::MIN;
            let mut min_y = i32::MAX;
            let mut max_y = i32::MIN;
            let mut placed: Vec<(i32, &fontdue::Metrics, &Vec<u8>)> = Vec::new();
            for ch in n.to_string().chars() {
                let (m, bmp) = &glyphs[&ch];
                placed.push((pen, m, bmp));
                min_x = min_x.min(pen + m.xmin);
                max_x = max_x.max(pen + m.xmin + m.width as i32);
                min_y = min_y.min(m.ymin);
                max_y = max_y.max(m.ymin + m.height as i32);
                pen += m.advance_width.round() as i32;
            }
            let bbox_w = max_x - min_x;
            let bbox_h = max_y - min_y;
            let target_cx = NUM_CELL as i32 / 2;
            let target_cy = NUM_CELL as i32 / 2;
            let origin_x = target_cx - bbox_w / 2 - min_x;
            let baseline = target_cy + bbox_h / 2;

            for (pen_x, m, bmp) in placed {
                let gx = cx as i32 + origin_x + pen_x + m.xmin;
                let gy = cy as i32 + baseline - (m.ymin + m.height as i32);
                for row in 0..m.height {
                    let py = gy + row as i32;
                    if py < 0 || py >= size as i32 {
                        continue;
                    }
                    for col in 0..m.width {
                        let px = gx + col as i32;
                        if px < 0 || px >= size as i32 {
                            continue;
                        }
                        let v = bmp[row * m.width + col];
                        let idx = py as usize * size as usize + px as usize;
                        pixels[idx] = pixels[idx].max(v);
                    }
                }
            }

            let u0 = cx as f32 / size as f32;
            let v0 = cy as f32 / size as f32;
            let u1 = (cx + NUM_CELL) as f32 / size as f32;
            let v1 = (cy + NUM_CELL) as f32 / size as f32;
            cells[idx] = [u0, v0, u1, v1];
        }

        (pixels, cells)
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
