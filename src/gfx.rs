//! wgpu renderer: surface/device setup, pipelines and the per-frame draw.

use std::sync::Arc;

use anyhow::{anyhow, Result};
use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;
use winit::window::Window;

use crate::mesh::{self, MeshData, Vertex};
use crate::text::{TextSystem, UiQuad, DIGIT_ATLAS_H, DIGIT_ATLAS_W};

/// Uniform block shared by every 3D pipeline. Keep in sync with `Globals` in
/// `shaders/scene.wgsl` (all fields are 16-byte aligned).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, Default)]
pub struct Globals {
    pub view_proj: [[f32; 4]; 4],
    pub view: [[f32; 4]; 4],
    pub proj: [[f32; 4]; 4],
    pub cam_pos: [f32; 4],
    pub viewport: [f32; 4],
    pub key_dir: [f32; 4],
    pub accent: [f32; 4],
    /// x = 1 for the light theme (FlClash-style light palette), 0 = dark.
    pub light: [f32; 4],
}

/// One tile or the board. Keep in sync with `InstanceIn` in scene.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct SceneInstance {
    pub pos_h: [f32; 4],   // x, base y, z, base height
    pub dims: [f32; 4],    // width, depth, extra height, unused
    pub num: [f32; 4],     // printed value, digit count, unused, unused
    pub color: [f32; 4],   // sRGB tint, a = kind (0 tile, 1 board)
    pub extra: [f32; 4],   // flash, has_number, phase, gold glow
}

impl SceneInstance {
    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<SceneInstance>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![
            3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4
        ],
    };
}

/// Additive glow billboard. Keep in sync with `GlowInstance` in scene.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct GlowInstance {
    pub center: [f32; 4], // xyz, radius
    pub color: [f32; 4],  // rgb (linear), intensity
    pub params: [f32; 4], // x = falloff power, y = inner cut-out radius (0 = solid disc)
}

impl GlowInstance {
    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<GlowInstance>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4],
    };
}

/// The wheel instance. Keep in sync with `WheelIn` in scene.wgsl.
/// Colours are sRGB with alpha 1 (in play) or 0 (drawn in the no-repeat round).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct WheelInstance {
    pub center: [f32; 4], // xyz = wheel centre, w = radius
    pub params: [f32; 4], // sector count, sector rotation (radians), settle highlight
    pub colors: [[f32; 4]; 6],
}

impl WheelInstance {
    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<WheelInstance>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![
            3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4,
            8 => Float32x4, 9 => Float32x4, 10 => Float32x4
        ],
    };
}

/// What the 3D pass shows this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SceneKind {
    /// The number board: the slab tiles (empty instance list and the flat
    /// board in `build_frame` simply draws nothing beyond the background).
    Board,
    /// The spinning wheel: one `WheelInstance`.
    Wheel,
}

pub struct FrameData {
    pub globals: Globals,
    pub kind: SceneKind,
    pub instances: Vec<SceneInstance>,
    pub glows: Vec<GlowInstance>,
    /// The wheel (when `kind == SceneKind::Wheel`).
    pub wheel: Vec<WheelInstance>,
    /// False when the instance data is unchanged since the last frame, so the
    /// (multi-megabyte) instance upload can be skipped while the scene is idle.
    pub upload_instances: bool,
    /// Liquid Glass panes drawn over the composed frame, in draw order.
    pub glass: Vec<GlassPane>,
    /// Device pixels per dp (the pane rects are dp; the capture plan and the
    /// pane vertex mapping use it).
    pub scale: f32,
}

/// A Liquid Glass pane: its rect in dp, the style fields the capture plan
/// needs ([blur, rim_blur, dispersion, refraction]) and its per-pane shader
/// uniforms (`glass::GlassUniforms::f`), in the order of `FrameData::glass`.
#[derive(Clone, Debug, Default)]
pub struct GlassPane {
    pub rect: [f32; 4],
    pub style: [f32; 4],
    pub uniforms: Vec<f32>,
}

/// The capture plan of one frame's panes: a whole-view capture is taken at
/// `px_per_dp` (device px per dp divided by `divisor`), i.e. a
/// `(view_w, view_h) * px_per_dp` (rounded up) texture, and the backdrop is
/// blurred with Gaussian sigma `sigma` capture pixels. A layer that needs a
/// pane's uniforms (the UI) and the renderer that executes the capture share
/// this one function, as prism_ui's `LiquidGlassHost` does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassPlan {
    pub divisor: f32,
    pub px_per_dp: f32,
    pub size: (u32, u32),
    pub sigma: f32,
}

/// The capture plan for panes `styles` ([blur, rim_blur, dispersion,
/// refraction] in dp) on a view of `view_px` device pixels drawn at `scale`
/// device px per dp. Follows prism_ui's `_captureFrost` (2), `_maxDivisor`
/// (8), `_maxCaptureSide` (2048) and `_captureSoftness` (0.5):
/// `divisor = max(min(8, max(1, floor(blur / 2))), ceil(longest / 2048))`,
/// `frost = blur * scale / divisor`, `sigma = sqrt(frost^2 - softness^2)`.
pub fn glass_plan(view_px: (u32, u32), scale: f32, styles: &[[f32; 4]]) -> Option<GlassPlan> {
    let blur = styles.iter().map(|s| s[0]).fold(0.0f32, f32::max);
    if styles.is_empty() {
        return None;
    }
    let (w, h) = (view_px.0.max(1) as f32, view_px.1.max(1) as f32);
    let longest = w.max(h);
    let divisor = (blur.max(1.0) * scale.max(0.01) / GLASS_CAPTURE_FROST)
        .floor()
        .max(1.0)
        .min(GLASS_MAX_DIVISOR)
        .max((longest / GLASS_MAX_CAPTURE_SIDE).ceil());
    let px_per_dp = scale.max(0.01) / divisor;
    let cw = ((w * scale.max(0.01) / divisor).ceil() as u32).max(1);
    let ch = ((h * scale.max(0.01) / divisor).ceil() as u32).max(1);
    let frost = blur.max(1.0) * scale.max(0.01) / divisor;
    let softness = if divisor > 1.0 { GLASS_CAPTURE_SOFTNESS } else { 0.0 };
    let sigma = if frost > softness {
        (frost * frost - softness * softness).sqrt()
    } else {
        0.0
    };
    Some(GlassPlan { divisor, px_per_dp, size: (cw, ch), sigma })
}

struct GpuMesh {
    vertex: wgpu::Buffer,
    index: wgpu::Buffer,
    index_count: u32,
}

impl GpuMesh {
    fn upload(device: &wgpu::Device, label: &str, data: &MeshData) -> Self {
        let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label} vertices")),
            contents: bytemuck::cast_slice(&data.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label} indices")),
            contents: bytemuck::cast_slice(&data.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        Self {
            vertex,
            index,
            index_count: data.indices.len() as u32,
        }
    }
}

const ADDITIVE_BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

pub struct Renderer {
    /// `None` for the windowless frame dump.
    surface: Option<wgpu::Surface<'static>>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    size: (u32, u32),
    depth_view: wgpu::TextureView,

    // scene resources
    scene_bind_group: wgpu::BindGroup,
    globals_buf: wgpu::Buffer,
    tile_pipeline: wgpu::RenderPipeline,
    bg_pipeline: wgpu::RenderPipeline,
    glow_pipeline: wgpu::RenderPipeline,
    wheel_pipeline: wgpu::RenderPipeline,
    slab_mesh: GpuMesh,
    wheel_mesh: GpuMesh,
    instance_buf: wgpu::Buffer,
    instance_capacity: usize,
    glow_buf: wgpu::Buffer,
    glow_capacity: usize,
    wheel_instance_buf: wgpu::Buffer,

    // UI resources
    ui_pipeline: wgpu::RenderPipeline,
    ui_bind_group: wgpu::BindGroup,
    ui_globals_buf: wgpu::Buffer,
    ui_quad_buf: wgpu::Buffer,
    ui_capacity: usize,

    // static digit atlas texture (kept alive for the bind group)
    _num_atlas: wgpu::Texture,
    pub text: TextSystem,

    // ---- Liquid Glass (prism_ui port): capture, blur and pane passes
    // ---- Liquid Glass (prism_ui port): capture, blur and pane passes
    /// composed scene + UI target the glass reads and the final image lives on
    glass_scene_tex: wgpu::Texture,
    glass_scene_view: wgpu::TextureView,
    glass_depth_view: wgpu::TextureView,
    glass_cap_tex: wgpu::Texture,
    glass_cap_view: wgpu::TextureView,
    glass_blur_view: wgpu::TextureView,
    glass_blur_tex: wgpu::Texture,
    glass_aux_view: wgpu::TextureView,
    /// capture / blur params: one 256-byte slot each, dynamic offsets 0/256
    glass_params_buf: wgpu::Buffer,
    capture_pipeline: wgpu::RenderPipeline,
    blur_pipeline: wgpu::RenderPipeline,
    glass_cap_bgl: wgpu::BindGroupLayout,
    glass_blur_bgl: wgpu::BindGroupLayout,
    glass_pane_tex_bgl: wgpu::BindGroupLayout,
    glass_pane_vp_bgl: wgpu::BindGroupLayout,
    glass_pipeline: wgpu::RenderPipeline,
    glass_vp_buf: wgpu::Buffer,
    glass_vp_bg: wgpu::BindGroup,
    glass_cap_bg: wgpu::BindGroup,
    glass_blur_x_bg: wgpu::BindGroup,
    glass_blur_y_src_bg: wgpu::BindGroup,
    glass_pane_bg: wgpu::BindGroup,
    glass_instance_buf: wgpu::Buffer,
    glass_instance_capacity: usize,
    glass_uniform_buf: wgpu::Buffer,
    glass_uniform_capacity: u64,
    glass_uniform_stride: u64,
    glass_cap_size: (u32, u32),
    glass_copy_pipeline: wgpu::RenderPipeline,
    glass_sampler: wgpu::Sampler,
}

impl Renderer {
    pub fn new(window: Arc<Window>) -> Result<Self> {
        pollster::block_on(Self::new_async(window))
    }

    async fn new_async(window: Arc<Window>) -> Result<Self> {
        let size = window.inner_size();
        let width = size.width.max(1);
        let height = size.height.max(1);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });
        let surface = instance.create_surface(window.clone())?;
        Self::new_with_surface(instance, surface, width, height).await
    }

    async fn new_with_surface(
        instance: wgpu::Instance,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<Self> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| anyhow!("no suitable GPU adapter found"))?;
        log_adapter(&adapter);
        let (device, queue) = request_device(&adapter).await?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
            wgpu::PresentMode::Fifo
        } else {
            wgpu::PresentMode::AutoVsync
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width,
            height,
            present_mode,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        // assemble(); the surface is configured once the renderer exists
        let r = Self::assemble_impl(Some(surface), device, queue, format, width, height, config);
        if let Some(surface) = r.surface.as_ref() {
            surface.configure(&r.device, &r.config);
        }
        Ok(r)
    }

    /// Shared device/queue/pipeline setup: the windowed renderer and the
    /// headless frame dump both come through here. `surface` is `None` for
    /// the dump; the windowed caller configures its surface afterwards.
    #[allow(clippy::too_many_arguments)]
    fn assemble_impl(
        surface: Option<wgpu::Surface<'static>>,
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        config: wgpu::SurfaceConfiguration,
    ) -> Self {
        // ---- text system + static digit atlas (with a mip chain so numbers
        // stay smooth at any zoom level, from a 6 x 6 board to 182 x 181)
        let text = TextSystem::new(&device, &queue);
        let digit_pixels = text.build_digit_atlas();
        let digit_mips = build_mip_chain(&digit_pixels, DIGIT_ATLAS_W, DIGIT_ATLAS_H);
        let num_atlas = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("digit atlas"),
            size: wgpu::Extent3d {
                width: DIGIT_ATLAS_W,
                height: DIGIT_ATLAS_H,
                depth_or_array_layers: 1,
            },
            mip_level_count: digit_mips.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, (lw, lh, data)) in digit_mips.iter().enumerate() {
            queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &num_atlas,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(*lw),
                    rows_per_image: Some(*lh),
                },
                wgpu::Extent3d {
                    width: *lw,
                    height: *lh,
                    depth_or_array_layers: 1,
                },
            );
        }
        let num_view = num_atlas.create_view(&wgpu::TextureViewDescriptor::default());
        let num_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("digit atlas sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // ---- bind group layouts
        let scene_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene bind group layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let scene_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scene bind group"),
            layout: &scene_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&num_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&num_sampler),
                },
            ],
        });

        let ui_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui bind group layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let ui_globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui globals"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ui_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui bind group"),
            layout: &ui_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ui_globals_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(text.atlas_view()),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(text.sampler()),
                },
            ],
        });

        // ---- pipelines
        let scene_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/scene.wgsl").into()),
        });
        let ui_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/ui.wgsl").into()),
        });

        let scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scene pipeline layout"),
            bind_group_layouts: &[&scene_bgl],
            push_constant_ranges: &[],
        });
        let ui_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui pipeline layout"),
            bind_group_layouts: &[&ui_bgl],
            push_constant_ranges: &[],
        });

        let depth_state = |write: bool, compare: wgpu::CompareFunction| wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: write,
            depth_compare: compare,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        };

        let bg_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("background pipeline"),
            layout: Some(&scene_layout),
            vertex: wgpu::VertexState {
                module: &scene_shader,
                entry_point: "vs_background",
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_state(false, wgpu::CompareFunction::Always)),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &scene_shader,
                entry_point: "fs_background",
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
        });

        let tile_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tile pipeline"),
            layout: Some(&scene_layout),
            vertex: wgpu::VertexState {
                module: &scene_shader,
                entry_point: "vs_scene",
                compilation_options: Default::default(),
                buffers: &[Vertex::LAYOUT, SceneInstance::LAYOUT],
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(depth_state(true, wgpu::CompareFunction::Less)),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &scene_shader,
                entry_point: "fs_scene",
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
        });

        let wheel_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("wheel pipeline"),
            layout: Some(&scene_layout),
            vertex: wgpu::VertexState {
                module: &scene_shader,
                entry_point: "vs_wheel",
                compilation_options: Default::default(),
                buffers: &[Vertex::LAYOUT, WheelInstance::LAYOUT],
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(depth_state(true, wgpu::CompareFunction::Less)),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &scene_shader,
                entry_point: "fs_wheel",
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
        });

        let glow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glow pipeline"),
            layout: Some(&scene_layout),
            vertex: wgpu::VertexState {
                module: &scene_shader,
                entry_point: "vs_glow",
                compilation_options: Default::default(),
                buffers: &[GlowInstance::LAYOUT],
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(depth_state(false, wgpu::CompareFunction::Always)),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &scene_shader,
                entry_point: "fs_glow",
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(ADDITIVE_BLEND),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
        });

        let ui_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui pipeline"),
            layout: Some(&ui_layout),
            vertex: wgpu::VertexState {
                module: &ui_shader,
                entry_point: "vs_ui",
                compilation_options: Default::default(),
                buffers: &[UiQuad::LAYOUT],
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(depth_state(false, wgpu::CompareFunction::Always)),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &ui_shader,
                entry_point: "fs_ui",
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
        });

        let slab_mesh = GpuMesh::upload(&device, "slab", &mesh::slab());
        let wheel_mesh = GpuMesh::upload(&device, "wheel", &mesh::wheel());
        let wheel_instance_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("wheel instance"),
            contents: bytemuck::bytes_of(&WheelInstance::zeroed()),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        let instance_capacity = 64;
        let instance_buf = create_dynamic_buffer(
            &device,
            "scene instances",
            instance_capacity * std::mem::size_of::<SceneInstance>(),
            wgpu::BufferUsages::VERTEX,
        );
        let glow_capacity = 64;
        let glow_buf = create_dynamic_buffer(
            &device,
            "glow instances",
            glow_capacity * std::mem::size_of::<GlowInstance>(),
            wgpu::BufferUsages::VERTEX,
        );
        let ui_capacity = 1024;
        let ui_quad_buf = create_dynamic_buffer(
            &device,
            "ui quads",
            ui_capacity * std::mem::size_of::<UiQuad>(),
            wgpu::BufferUsages::VERTEX,
        );

        let depth_view = create_depth_view(&device, width, height);

        // ---- Liquid Glass resources (prism_ui port)
        let gl_tex = wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC;
        let mk_glass_tex = |label: &str, w: u32, h: u32, format: wgpu::TextureFormat| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: gl_tex,
                view_formats: &[],
            })
        };
        let glass_scene_tex = mk_glass_tex("glass scene", width, height, format);
        let glass_scene_view = glass_scene_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let glass_depth_view = create_depth_view(&device, width, height);
        let glass_cap_size = glass_capture_size((width, height), 2.5);
        let glass_cap_tex = mk_glass_tex("glass capture", glass_cap_size.0, glass_cap_size.1, format);
        let glass_cap_view = glass_cap_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let glass_aux_view = mk_glass_tex("glass blur aux", glass_cap_size.0, glass_cap_size.1, format)
            .create_view(&wgpu::TextureViewDescriptor::default());
        let glass_blur_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glass blur"),
            size: wgpu::Extent3d { width: glass_cap_size.0.max(1), height: glass_cap_size.1.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: gl_tex | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let glass_blur_view = glass_blur_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let (pane_wgsl, pass_wgsl) = crate::glass::glass_modules();
        let glass_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass pane shader"),
            source: wgpu::ShaderSource::Wgsl(pane_wgsl.into()),
        });
        let glass_pass_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass capture shader"),
            source: wgpu::ShaderSource::Wgsl(pass_wgsl.into()),
        });
        let glass_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("glass sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let tex_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let samp_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let uni_entry = |binding: u32, vis: wgpu::ShaderStages, dynamic: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: vis,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: dynamic,
                min_binding_size: None,
            },
            count: None,
        };
        // capture / blur shader module (module 2): group 0 = source texture +
        // sampler + one dynamic params slot (slot 0 = capture params, slot 1 =
        // blur-x params, slot 2 = blur-y params). Both layouts carry binding 2
        // so every entry point of that module matches.
        let glass_cap_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass cap bgl"),
            entries: &[tex_entry(0), samp_entry(1), uni_entry(2, wgpu::ShaderStages::FRAGMENT, true)],
        });
        let glass_blur_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass blur bgl"),
            entries: &[tex_entry(0), samp_entry(1), uni_entry(2, wgpu::ShaderStages::FRAGMENT, true)],
        });
        let glass_pane_tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass pane tex bgl"),
            entries: &[uni_entry(0, wgpu::ShaderStages::FRAGMENT, true), tex_entry(1), samp_entry(2)],
        });
        let glass_pane_vp_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass pane vp bgl"),
            entries: &[uni_entry(0, wgpu::ShaderStages::VERTEX, false)],
        });
        let cap_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glass cap layout"),
            bind_group_layouts: &[&glass_cap_bgl],
            push_constant_ranges: &[],
        });
        let blur_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glass blur layout"),
            bind_group_layouts: &[&glass_blur_bgl],
            push_constant_ranges: &[],
        });
        let pane_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glass pane layout"),
            bind_group_layouts: &[&glass_pane_tex_bgl, &glass_pane_vp_bgl],
            push_constant_ranges: &[],
        });
        let capture_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glass capture pipeline"),
            layout: Some(&cap_layout),
            vertex: wgpu::VertexState { module: &glass_pass_shader, entry_point: "vs_full", compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &glass_pass_shader,
                entry_point: "fs_capture",
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview: None,
        });
        let glass_copy_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glass copy pipeline"),
            layout: Some(&cap_layout),
            vertex: wgpu::VertexState { module: &glass_pass_shader, entry_point: "vs_full", compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &glass_pass_shader,
                entry_point: "fs_copy",
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview: None,
        });
        let blur_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glass blur pipeline"),
            layout: Some(&blur_layout),
            vertex: wgpu::VertexState { module: &glass_pass_shader, entry_point: "vs_full", compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &glass_pass_shader,
                entry_point: "fs_blur",
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview: None,
        });
        let glass_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glass pane pipeline"),
            layout: Some(&pane_layout),
            vertex: wgpu::VertexState {
                module: &glass_shader,
                entry_point: "vs_glass",
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4],
                }],
            },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &glass_shader,
                entry_point: "fs_glass",
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview: None,
        });
        let mk_uni = |label: &str, size: u64| device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // param slots: 0 = capture, 1 = blur x, 2 = blur y (256 bytes each)
        let glass_params_buf = mk_uni("glass params", 768);
        let glass_vp_buf = mk_uni("glass vp", 16);
        let params_entry = |binding: u32| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &glass_params_buf, offset: 0, size: wgpu::BufferSize::new(256) }),
        };
        let glass_cap_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass cap bg"),
            layout: &glass_cap_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&glass_scene_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&glass_sampler) },
                params_entry(2),
            ],
        });
        let glass_blur_x_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass blur x bg"),
            layout: &glass_blur_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&glass_cap_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&glass_sampler) },
                params_entry(2),
            ],
        });
        let glass_blur_y_src_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass blur y src bg"),
            layout: &glass_blur_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&glass_aux_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&glass_sampler) },
                params_entry(2),
            ],
        });
        let glass_uniform_stride: u64 = 256 * 8;
        let glass_uniform_capacity = 64u64;
        let glass_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glass uniforms"),
            size: glass_uniform_stride * glass_uniform_capacity,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let glass_pane_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass pane bg"),
            layout: &glass_pane_tex_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &glass_uniform_buf,
                        offset: 0,
                        size: wgpu::BufferSize::new(glass_uniform_stride),
                    }),
                },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&glass_blur_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&glass_sampler) },
            ],
        });
        let glass_vp_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass vp bg"),
            layout: &glass_pane_vp_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: glass_vp_buf.as_entire_binding() }],
        });
        let glass_instance_capacity = 64usize;
        let glass_instance_buf = create_dynamic_buffer(&device, "glass instances", glass_instance_capacity * 16, wgpu::BufferUsages::VERTEX);

        let renderer = Self {
            surface,
            device,
            queue,
            config,
            size: (width, height),
            depth_view,
            scene_bind_group,
            globals_buf,
            tile_pipeline,
            bg_pipeline,
            glow_pipeline,
            wheel_pipeline,
            slab_mesh,
            wheel_mesh,
            instance_buf,
            instance_capacity,
            glow_buf,
            glow_capacity,
            wheel_instance_buf,
            ui_pipeline,
            ui_bind_group,
            ui_globals_buf,
            ui_quad_buf,
            ui_capacity,
            _num_atlas: num_atlas,
            text,
            glass_scene_tex,
            glass_scene_view,
            glass_depth_view,
            glass_cap_tex,
            glass_cap_view,
            glass_blur_view,
            glass_blur_tex,
            glass_aux_view,
            glass_params_buf,
            capture_pipeline,
            glass_copy_pipeline,
            blur_pipeline,
            glass_cap_bgl,
            glass_blur_bgl,
            glass_pane_tex_bgl,
            glass_pane_vp_bgl,
            glass_pipeline,
            glass_vp_buf,
            glass_vp_bg,
            glass_cap_bg,
            glass_blur_x_bg,
            glass_blur_y_src_bg,
            glass_pane_bg,
            glass_instance_buf,
            glass_instance_capacity,
            glass_uniform_buf,
            glass_uniform_capacity,
            glass_uniform_stride,
            glass_cap_size,
            glass_sampler,
        };
        renderer
    }

    /// Headless renderer for the frame dump (`LUCKY_DUMP_FRAME`), which the
    /// visual QA tests use: draws `draw`'s UI into an offscreen sRGB texture
    /// and returns the RGBA8 pixels (top-down rows). The scene is cleared to
    /// the board's dark backdrop colour so the dump mirrors the windowed look
    /// of the screen-space UI layer.
    #[allow(dead_code)]
    pub fn dump_png(width: u32, height: u32, draw: impl FnOnce(&mut TextSystem) -> Vec<GlassPane>) -> Result<Vec<u8>> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| anyhow!("no suitable GPU adapter found"))?;
        log_adapter(&adapter);
        let (device, queue) = pollster::block_on(request_device(&adapter))?;
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Opaque,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        let mut renderer = Self::assemble_impl(None, device, queue, format, width, height, config);
        let drawn = draw(&mut renderer.text);
        let frame = FrameData {
            globals: Globals::default(),
            kind: SceneKind::Board,
            instances: Vec::new(),
            glows: Vec::new(),
            wheel: Vec::new(),
            upload_instances: false,
            glass: drawn,
            scale: 1.0,
        };
        renderer.dump_frame(&frame)
    }

    /// Upload the glass pane data: instance rects, per-pane uniforms (256-byte
    /// aligned dynamic offsets) and the viewport uniform. Returns false when
    /// there is nothing to draw.
    fn upload_glass(&mut self, width: u32, height: u32, panes: &[GlassPane], scale: f32) -> bool {
        if panes.is_empty() {
            return false;
        }
        if panes.len() > self.glass_instance_capacity {
            self.glass_instance_capacity = panes.len().next_power_of_two();
            self.glass_instance_buf = create_dynamic_buffer(
                &self.device,
                "glass instances",
                self.glass_instance_capacity * 16,
                wgpu::BufferUsages::VERTEX,
            );
        }
        let rects: Vec<[f32; 4]> = panes.iter().map(|p| p.rect).collect();
        self.queue
            .write_buffer(&self.glass_instance_buf, 0, bytemuck::cast_slice(&rects));
        let stride = self.glass_uniform_stride as usize;
        if panes.len() as u64 > self.glass_uniform_capacity {
            self.glass_uniform_capacity = (panes.len() as u64).next_power_of_two();
            self.glass_uniform_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glass uniforms"),
                size: self.glass_uniform_stride * self.glass_uniform_capacity,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.glass_pane_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glass pane bg"),
                layout: &self.glass_pane_tex_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &self.glass_uniform_buf,
                            offset: 0,
                            size: wgpu::BufferSize::new(self.glass_uniform_stride),
                        }),
                    },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.glass_blur_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.glass_sampler) },
                ],
            });
        }
        // one buffer upload holding every pane's slot
        let mut bytes = vec![0u8; stride * panes.len()];
        for (i, pane) in panes.iter().enumerate() {
            let n = pane.uniforms.len().min(stride / 4);
            let src = bytemuck::cast_slice(&pane.uniforms[..n]);
            bytes[i * stride..i * stride + src.len()].copy_from_slice(src);
        }
        self.queue.write_buffer(&self.glass_uniform_buf, 0, &bytes);
        let vp: [f32; 4] = [width as f32, height as f32, 1.0 / width as f32, 1.0 / height as f32];
        self.queue.write_buffer(&self.glass_vp_buf, 0, bytemuck::cast_slice(&vp));
        let _ = scale;
        true
    }

    /// Capture + blur for a frame's panes: the capture plan follows the
    /// largest blur among the panes (`scale` = device px per dp).
    fn record_blur_for_frame(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        panes: &[GlassPane],
        scale: f32,
    ) -> Option<GlassPlan> {
        let styles: Vec<[f32; 4]> = panes.iter().map(|p| p.style).collect();
        let plan = glass_plan(self.size, scale, &styles)?;
        if plan.size != self.glass_cap_size {
            log::warn!("glass capture plan {:?} differs from allocated {:?}", plan.size, self.glass_cap_size);
        }
        self.record_capture_and_blur(encoder, plan.sigma);
        Some(plan)
    }

    /// Capture the composed frame (scene + UI, in `glass_scene_view`) into the
    /// downscaled capture, blur it along x into aux and along y into the blur
    /// texture the panes sample. `sigma` is the Gaussian sigma in capture px.
    fn record_capture_and_blur(&self, encoder: &mut wgpu::CommandEncoder, sigma: f32) {
        let (cw, ch) = self.glass_cap_size;
        let cap_params: [f32; 8] = [0.0, cw as f32, ch as f32, 1.0, 0.0, 0.0, 0.0, 0.0];
        let bx: [f32; 8] = [sigma, cw as f32, ch as f32, 1.0, 0.0, 0.0, 0.0, 0.0];
        let by: [f32; 8] = [sigma, cw as f32, ch as f32, 0.0, 0.0, 0.0, 0.0, 0.0];
        self.queue.write_buffer(&self.glass_params_buf, 0, bytemuck::cast_slice(&cap_params));
        self.queue.write_buffer(&self.glass_params_buf, 256, bytemuck::cast_slice(&bx));
        self.queue.write_buffer(&self.glass_params_buf, 512, bytemuck::cast_slice(&by));
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glass capture"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.glass_cap_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.capture_pipeline);
            pass.set_bind_group(0, &self.glass_cap_bg, &[0]);
            pass.draw(0..6, 0..1);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glass blur x"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.glass_aux_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.blur_pipeline);
            pass.set_bind_group(0, &self.glass_blur_x_bg, &[256]);
            pass.draw(0..6, 0..1);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glass blur y"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.glass_blur_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.blur_pipeline);
            pass.set_bind_group(0, &self.glass_blur_y_src_bg, &[512]);
            pass.draw(0..6, 0..1);
        }
    }

    /// Draw every pane over the scene target (`glass_scene_view`) with
    /// `load_op`, then the frame is complete.
    fn record_panes(&self, encoder: &mut wgpu::CommandEncoder, load_op: wgpu::LoadOp<wgpu::Color>, panes: &[GlassPane]) {
        if panes.is_empty() {
            return;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("glass pane pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.glass_scene_view,
                resolve_target: None,
                ops: wgpu::Operations { load: load_op, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&self.glass_pipeline);
        pass.set_bind_group(1, &self.glass_vp_bg, &[]);
        pass.set_vertex_buffer(0, self.glass_instance_buf.slice(..));
        for i in 0..panes.len() {
            let off = (i as u64 * self.glass_uniform_stride) as u32;
            pass.set_bind_group(0, &self.glass_pane_bg, &[off]);
            pass.draw(0..6, i as u32..i as u32 + 1);
        }
    }

    /// Copy the finished glass scene onto the swapchain texture (an sRGB
    /// copy pass, so the premultiplied pixels land exactly as composed).
    fn record_blit(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("glass blit"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&self.glass_copy_pipeline);
        pass.set_bind_group(0, &self.glass_cap_bg, &[0]);
        pass.draw(0..6, 0..1);
    }

    /// Dump the UI quads to an offscreen sRGB texture and read back RGBA8.
    #[allow(dead_code)]
    fn dump_frame(&mut self, frame: &FrameData) -> Result<Vec<u8>> {
        let (width, height) = self.size;
        self.text.upload(&self.queue);

        // upload the quad stream exactly like the windowed path
        self.queue.write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&frame.globals));
        let quad_count = self.text.quads.len();
        if quad_count > self.ui_capacity {
            self.ui_capacity = quad_count.next_power_of_two();
            self.ui_quad_buf = create_dynamic_buffer(
                &self.device,
                "ui quads",
                self.ui_capacity * std::mem::size_of::<UiQuad>(),
                wgpu::BufferUsages::VERTEX,
            );
        }
        if quad_count > 0 {
            self.queue
                .write_buffer(&self.ui_quad_buf, 0, bytemuck::cast_slice(&self.text.quads));
        }
        self.queue
            .write_buffer(&self.wheel_instance_buf, 0, bytemuck::bytes_of(&WheelInstance::zeroed()));
        let ui_viewport: [f32; 4] = [
            width as f32,
            height as f32,
            1.0 / width as f32,
            1.0 / height as f32,
        ];
        self.queue
            .write_buffer(&self.ui_globals_buf, 0, bytemuck::cast_slice(&ui_viewport));

        // offscreen sRGB target with copy-out
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("dump target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let padded = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("dump readback"),
            size: (padded * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let has_glass = self.upload_glass(width, height, &frame.glass, 1.0);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("dump encoder") });
        let compose_view: &wgpu::TextureView = if has_glass { &self.glass_scene_view } else { &view };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("dump pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: compose_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.006,
                            g: 0.006,
                            b: 0.006,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            // draw only the screen-space UI layer (glyph + shape quads)
            if quad_count > 0 {
                pass.set_pipeline(&self.ui_pipeline);
                pass.set_bind_group(0, &self.ui_bind_group, &[]);
                pass.set_vertex_buffer(0, self.ui_quad_buf.slice(..));
                pass.draw(0..6, 0..quad_count as u32);
            }
        }
        if has_glass {
            // glass over the composed backdrop, then the finished frame is
            // blitted into the readback target
            self.record_blur_for_frame(&mut encoder, &frame.glass, 1.0);
            self.record_panes(&mut encoder, wgpu::LoadOp::Load, &frame.glass);
            self.record_blit(&mut encoder, &view);
        }
        encoder.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &readback,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        readback.slice(..).map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()??;
        let data = readback.slice(..).get_mapped_range();
        let mut out = Vec::with_capacity((width * height * 4) as usize);
        for row in 0..height as usize {
            out.extend_from_slice(&data[row * padded as usize..row * padded as usize + width as usize * 4]);
        }
        drop(data);
        readback.unmap();
        Ok(out)
    }

    /// Record the scene + UI passes of one frame into `pass` (the caller
    /// owns the render pass descriptor). Shared by the windowed present path
    /// and the headless dump so both draw the same pixels.
    fn record_frame<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, frame: &FrameData, quad_count: usize) {

        // 1. background gradient
        pass.set_pipeline(&self.bg_pipeline);
        pass.set_bind_group(0, &self.scene_bind_group, &[]);
        pass.draw(0..3, 0..1);

        // 2. opaque board + tiles, or the spinning wheel
        match frame.kind {
            SceneKind::Board => {
                if !frame.instances.is_empty() {
                    pass.set_pipeline(&self.tile_pipeline);
                    pass.set_bind_group(0, &self.scene_bind_group, &[]);
                    pass.set_vertex_buffer(0, self.slab_mesh.vertex.slice(..));
                    pass.set_vertex_buffer(1, self.instance_buf.slice(..));
                    pass.set_index_buffer(self.slab_mesh.index.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(
                        0..self.slab_mesh.index_count,
                        0,
                        0..frame.instances.len() as u32,
                    );
                }
            }
            SceneKind::Wheel => {
                pass.set_pipeline(&self.wheel_pipeline);
                pass.set_bind_group(0, &self.scene_bind_group, &[]);
                pass.set_vertex_buffer(0, self.wheel_mesh.vertex.slice(..));
                // one static instance buffer holding the frame's wheel
                pass.set_vertex_buffer(1, self.wheel_instance_buf.slice(..));
                pass.set_index_buffer(self.wheel_mesh.index.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..self.wheel_mesh.index_count, 0, 0..1);
            }
        }

        // 3. additive glow billboards
        if !frame.glows.is_empty() {
            pass.set_pipeline(&self.glow_pipeline);
            pass.set_bind_group(0, &self.scene_bind_group, &[]);
            pass.set_vertex_buffer(0, self.glow_buf.slice(..));
            pass.draw(0..6, 0..frame.glows.len() as u32);
        }

        // 4. screen-space UI
        if quad_count > 0 {
            pass.set_pipeline(&self.ui_pipeline);
            pass.set_bind_group(0, &self.ui_bind_group, &[]);
            pass.set_vertex_buffer(0, self.ui_quad_buf.slice(..));
            pass.draw(0..6, 0..quad_count as u32);
        }
    }

    fn configure_surface(&self) {
        if let Some(surface) = self.surface.as_ref() {
            surface.configure(&self.device, &self.config);
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.size = (width, height);
        self.config.width = width;
        self.config.height = height;
        self.configure_surface();
        self.depth_view = create_depth_view(&self.device, width, height);
        // glass scene target follows the view size (format = surface format)
        let format = self.config.format;
        let scene_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glass scene"),
            size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let scene_view = scene_tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.glass_scene_tex = scene_tex;
        self.glass_scene_view = scene_view;
        self.glass_depth_view = create_depth_view(&self.device, width, height);
        self.glass_cap_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass cap bg"),
            layout: &self.glass_cap_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&self.glass_scene_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.glass_sampler) },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.glass_params_buf, offset: 0, size: wgpu::BufferSize::new(256) }),
                },
            ],
        });
    }

    pub fn render(&mut self, frame: &FrameData) -> Result<()> {
        let (width, height) = self.size;
        if width == 0 || height == 0 {
            return Ok(());
        }

        self.text.upload(&self.queue);

        // ---- upload per-frame data (grow buffers on demand)
        self.queue
            .write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&frame.globals));

        let mut reallocated = false;
        if frame.instances.len() > self.instance_capacity {
            self.instance_capacity = frame.instances.len().next_power_of_two();
            self.instance_buf = create_dynamic_buffer(
                &self.device,
                "scene instances",
                self.instance_capacity * std::mem::size_of::<SceneInstance>(),
                wgpu::BufferUsages::VERTEX,
            );
            reallocated = true;
        }
        if !frame.instances.is_empty() && (frame.upload_instances || reallocated) {
            self.queue.write_buffer(
                &self.instance_buf,
                0,
                bytemuck::cast_slice(&frame.instances),
            );
        }

        if frame.glows.len() > self.glow_capacity {
            self.glow_capacity = frame.glows.len().next_power_of_two();
            self.glow_buf = create_dynamic_buffer(
                &self.device,
                "glow instances",
                self.glow_capacity * std::mem::size_of::<GlowInstance>(),
                wgpu::BufferUsages::VERTEX,
            );
        }
        if !frame.glows.is_empty() {
            self.queue
                .write_buffer(&self.glow_buf, 0, bytemuck::cast_slice(&frame.glows));
        }

        match frame.kind {
            SceneKind::Wheel => {
                if let Some(w) = frame.wheel.first() {
                    self.queue
                        .write_buffer(&self.wheel_instance_buf, 0, bytemuck::bytes_of(w));
                }
            }
            SceneKind::Board => {}
        }

        let ui_viewport: [f32; 4] = [
            width as f32,
            height as f32,
            1.0 / width as f32,
            1.0 / height as f32,
        ];
        self.queue
            .write_buffer(&self.ui_globals_buf, 0, bytemuck::cast_slice(&ui_viewport));

        let quad_count = self.text.quads.len();
        if quad_count > self.ui_capacity {
            self.ui_capacity = quad_count.next_power_of_two();
            self.ui_quad_buf = create_dynamic_buffer(
                &self.device,
                "ui quads",
                self.ui_capacity * std::mem::size_of::<UiQuad>(),
                wgpu::BufferUsages::VERTEX,
            );
        }
        if quad_count > 0 {
            self.queue.write_buffer(
                &self.ui_quad_buf,
                0,
                bytemuck::cast_slice(&self.text.quads),
            );
        }

        // ---- acquire frame
        let surface = self.surface.as_ref().expect("windowed renderer");
        let output = match surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.configure_surface();
                match self.surface.as_ref().expect("windowed renderer").get_current_texture() {
                    Ok(frame) => frame,
                    Err(wgpu::SurfaceError::OutOfMemory) => return Err(anyhow!("surface out of memory")),
                    Err(err) => {
                        log::warn!("skipping frame: {err:?}");
                        return Ok(());
                    }
                }
            }
            Err(wgpu::SurfaceError::OutOfMemory) => {
                return Err(anyhow!("surface out of memory"));
            }
            Err(err) => {
                log::warn!("skipping frame: {err:?}");
                return Ok(());
            }
        };
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame encoder"),
            });

        let scale = frame.scale.max(0.01);
        let has_glass = self.upload_glass(width, height, &frame.glass, scale);
        let (compose_view, compose_depth): (&wgpu::TextureView, &wgpu::TextureView) = if has_glass {
            (&self.glass_scene_view, &self.glass_depth_view)
        } else {
            (&view, &self.depth_view)
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: compose_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: compose_depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.record_frame(&mut pass, frame, quad_count);
        }
        if has_glass {
            // prism_ui's LiquidGlassHost: capture the composed backdrop, blur
            // it once, draw the panes over it, and present the result.
            self.record_blur_for_frame(&mut encoder, &frame.glass, scale);
            self.record_panes(&mut encoder, wgpu::LoadOp::Load, &frame.glass);
            self.record_blit(&mut encoder, &view);
        }

        self.queue.submit(Some(encoder.finish()));
        output.present();
        Ok(())
    }
}

fn log_adapter(adapter: &wgpu::Adapter) {
    let info = adapter.get_info();
    log::info!(
        "GPU: {} | backend: {:?} | driver: {} {}",
        info.name,
        info.backend,
        info.driver,
        info.driver_info
    );
}

async fn request_device(adapter: &wgpu::Adapter) -> Result<(wgpu::Device, wgpu::Queue)> {
    Ok(adapter
        .request_device(
            &wgpu::DeviceDescriptor {
                label: Some("lucky-grid device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults()
                    .using_resolution(adapter.limits()),
            },
            None,
        )
        .await?)
}

fn create_dynamic_buffer(
    device: &wgpu::Device,
    label: &str,
    size: usize,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size as u64,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Box-filtered mip chain for an R8 texture, level 0 first.
fn build_mip_chain(src: &[u8], w: u32, h: u32) -> Vec<(u32, u32, Vec<u8>)> {
    let mut levels: Vec<(u32, u32, Vec<u8>)> = vec![(w, h, src.to_vec())];
    loop {
        let (pw, ph, prev) = levels.last().expect("level 0");
        if *pw <= 1 && *ph <= 1 {
            break;
        }
        let (pw, ph) = (*pw, *ph);
        let nw = (pw / 2).max(1);
        let nh = (ph / 2).max(1);
        let mut next = vec![0u8; (nw * nh) as usize];
        for y in 0..nh {
            for x in 0..nw {
                let mut sum = 0u32;
                for dy in 0..2 {
                    for dx in 0..2 {
                        let sx = (x * 2 + dx).min(pw - 1);
                        let sy = (y * 2 + dy).min(ph - 1);
                        sum += prev[(sy * pw + sx) as usize] as u32;
                    }
                }
                next[(y * nw + x) as usize] = (sum / 4) as u8;
            }
        }
        levels.push((nw, nh, next));
    }
    levels
}

/// Capture plan: prism_ui's `_captureFrost` (2 dp per capture px),
/// `_maxDivisor` (8), `_maxCaptureSide` (2048): the divisor scales the
/// capture down so the blur that supersedes the shader's own frost is
/// applied once at a cheap size.
const GLASS_CAPTURE_FROST: f32 = 2.0;
const GLASS_MAX_DIVISOR: f32 = 8.0;
const GLASS_MAX_CAPTURE_SIDE: f32 = 2048.0;
const GLASS_CAPTURE_SOFTNESS: f32 = 0.5;

fn glass_capture_size(view_px: (u32, u32), blur_dp: f32) -> (u32, u32) {
    glass_plan(view_px, 1.0, &[[blur_dp, 0.0, 0.0, 0.0]])
        .map(|p| p.size)
        .unwrap_or((view_px.0.max(1), view_px.1.max(1)))
}

fn create_depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth buffer"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}
