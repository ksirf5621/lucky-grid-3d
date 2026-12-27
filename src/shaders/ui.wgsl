// Screen-space UI: glyph quads from the dynamic text atlas, rounded panels,
// outlines and soft shadows. Colours are authored in sRGB and converted to
// linear here because the swapchain is an sRGB target.

struct UiGlobals {
    viewport: vec4<f32>, // w, h, 1/w, 1/h (physical pixels)
};

@group(0) @binding(0) var<uniform> u: UiGlobals;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;
@group(0) @binding(2) var atlas_samp: sampler;

struct UiInstance {
    @location(0) rect: vec4<f32>,   // x, y, w, h (physical pixels, top-left origin)
    @location(1) uv: vec4<f32>,     // u0, v0, u1, v1
    @location(2) color: vec4<f32>,  // sRGB rgb, straight alpha
    @location(3) params: vec4<f32>, // mode, corner radius, thickness / blur
};

struct UiOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) color: vec4<f32>,
    @location(4) @interpolate(flat) params: vec4<f32>,
};

@vertex
fn vs_ui(@builtin(vertex_index) vi: u32, inst: UiInstance) -> UiOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let c = corners[vi];
    let px = inst.rect.xy + c * inst.rect.zw;

    var out: UiOut;
    out.clip = vec4<f32>(
        px.x * u.viewport.z * 2.0 - 1.0,
        1.0 - px.y * u.viewport.w * 2.0,
        0.0,
        1.0,
    );
    out.local = c * inst.rect.zw;
    out.size = inst.rect.zw;
    out.uv = mix(inst.uv.xy, inst.uv.zw, c);
    out.color = inst.color;
    out.params = inst.params;
    return out;
}

fn sd_round_box(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let r = min(radius, min(half_size.x, half_size.y));
    let q = abs(p) - half_size + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fs_ui(in: UiOut) -> @location(0) vec4<f32> {
    let lin = pow(max(in.color.rgb, vec3<f32>(0.0)), vec3<f32>(2.2));
    let mode = in.params.x;

    if (mode < 0.5) {
        // glyph quad from the coverage atlas
        let a = textureSampleLevel(atlas_tex, atlas_samp, in.uv, 0.0).r;
        return vec4<f32>(lin, in.color.a * a);
    }

    let p = in.local - in.size * 0.5;
    let d = sd_round_box(p, in.size * 0.5, in.params.y);

    if (mode < 1.5) {
        // filled rounded rect
        let alpha = 1.0 - smoothstep(-0.6, 0.6, d);
        return vec4<f32>(lin, in.color.a * alpha);
    } else if (mode < 2.5) {
        // rounded outline (inside the rect bounds)
        let w = max(in.params.z, 0.5);
        let alpha = 1.0 - smoothstep(-0.6, 0.6, abs(d + w * 0.5) - w * 0.5);
        return vec4<f32>(lin, in.color.a * alpha);
    } else {
        // soft drop shadow; the quad is expected to be pre-expanded by `blur`
        let blur = max(in.params.z, 1.0);
        let alpha = 1.0 - smoothstep(-blur * 0.35, blur, d);
        return vec4<f32>(lin, in.color.a * alpha);
    }
}
