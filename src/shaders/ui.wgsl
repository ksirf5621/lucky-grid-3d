// Screen-space UI: glyph quads from the dynamic text atlas, rounded panels and
// outlines. Elevation is tonal only (no drop shadows — DESIGN.md §6).
// Colours are authored in sRGB and converted to linear here because the
// swapchain is an sRGB target.
//
// Rotated quads (wheel labels, icon discs and the pointer cone) travel in the
// same instance stream: the vertex stage sees the axis-aligned bounding box of
// the rotated shape, and the fragment stage turns the fragment offset back by
// -params.z (radians) and divides the local x by the squash (params.w, 1 for
// an unsquashed quad) before the atlas lookup or the rounded-box SDF, so every
// pixel is tested in the shape's own frame.
//
// All atlas quads carry uv = (u0, v0, du, dv): the atlas corner and the span
// of the glyph / icon / image. The fragment shader reconstructs the local
// 0..1 position inside the (unrotated, unsquashed) box and samples there.
//
// Quad modes (params.x):
//   0    glyph / icon quad, params.z = angle (0), params.w = squash (1)
//   0.25 rotated glyph:        params.z = angle, params.w = squash
//   0.3  rotated icon:         params.z = angle, params.w = squash
//   1    rounded rect, params.y = radius
//   1.5  rotated + squashed rounded rect fading along its local +y
//   2    rounded outline, params.y = radius, params.z = thickness
//   4    atlas image, local box 0..1 picks the texel
//   4.5  rotated + squashed atlas image (the pointer's radial fade)

struct UiGlobals {
    viewport: vec4<f32>, // w, h, 1/w, 1/h (physical pixels)
};

@group(0) @binding(0) var<uniform> u: UiGlobals;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;
@group(0) @binding(2) var atlas_samp: sampler;

struct UiInstance {
    @location(0) rect: vec4<f32>,   // x, y, w, h (physical pixels, top-left origin)
    @location(1) uv: vec4<f32>,     // see the mode table above
    @location(2) color: vec4<f32>,  // sRGB rgb, straight alpha
    @location(3) params: vec4<f32>, // mode, corner radius / thickness, angle, squash
};

struct UiOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) uv: vec4<f32>,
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
    // Pass the raw atlas rectangle through to the fragment stage; every
    // fragment reconstructs its own lookup position from the (rotated /
    // squashed) local frame, so glyphs, icons and atlas images share one
    // convention: uv = (u0, v0, du, dv).
    out.uv = inst.uv;
    out.color = inst.color;
    out.params = inst.params;
    return out;
}

fn sd_round_box(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let r = min(radius, min(half_size.x, half_size.y));
    let q = abs(p) - half_size + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// Rotate a fragment offset (relative to the quad centre) back by -ang and
// squash local x by `squash`.
fn rot_local(q: vec2<f32>, ang: f32, squash: f32) -> vec2<f32> {
    let cs = cos(ang);
    let sn = sin(ang);
    // params.w = 0 is the "unsquashed" sentinel used by plain quads.
    let sx = select(squash, 1.0, squash <= 0.0);
    return vec2<f32>(q.x * cs + q.y * sn, -q.x * sn + q.y * cs) / vec2<f32>(max(sx, 0.01), 1.0);
}

@fragment
fn fs_ui(fi: UiOut) -> @location(0) vec4<f32> {
    let lin = pow(vec3<f32>(max(fi.color.r, 0.0), max(fi.color.g, 0.0), max(fi.color.b, 0.0)), vec3<f32>(2.2));
    let mode = fi.params.x;
    let half_size = fi.size * 0.5;
    let c = fi.local - half_size;
    let q = rot_local(c, fi.params.z, fi.params.w);

    // glyphs: plain 0, rotated glyph 0.25 and rotated icon 0.3 all sample
    // `uv.xy + frac * uv.zw` where frac is the fragment's 0..1 position in
    // the unrotated, unsquashed box (so the wheel's tilted labels and icon
    // discs look up the atlas along their own local plane).
    if (mode < 0.5) {
        let frac = clamp((q + half_size) / max(fi.size, vec2<f32>(1.0)), vec2<f32>(0.0), vec2<f32>(1.0));
        let uv = fi.uv.xy + frac * fi.uv.zw;
        let a = textureSampleLevel(atlas_tex, atlas_samp, uv, 0.0).r;
        return vec4<f32>(lin, fi.color.a * a);
    }

    // rounded rects: plain 1, rotated + squashed + fade along local +y 1.5
    if (mode > 1.2 && mode < 1.8) {
        let rs = max(fi.params.w, 0.001);
        let rq = q / vec2<f32>(rs, 1.0);
        let hs = vec2<f32>(half_size.x / rs, half_size.y);
        let dd = sd_round_box(rq, hs, fi.params.y);
        let alpha = 1.0 - smoothstep(-0.6, 0.6, dd);
        let fy = clamp((rq.y + hs.y) / max(hs.y * 2.0, 1.0), 0.0, 1.0);
        return vec4<f32>(lin, fi.color.a * alpha * (1.0 - fy));
    }

    // atlas images: plain 4, rotated + squashed 4.5
    if (mode > 2.5) {
        let lq = clamp((q + half_size) / max(fi.size, vec2<f32>(1.0)), vec2<f32>(0.0), vec2<f32>(1.0));
        let a = textureSampleLevel(atlas_tex, atlas_samp, fi.uv.xy + lq * fi.uv.zw, 0.0).r;
        return vec4<f32>(lin, fi.color.a * a);
    }

    let d = sd_round_box(c, half_size, fi.params.y);
    if (mode < 1.5) {
        let alpha = 1.0 - smoothstep(-0.6, 0.6, d);
        return vec4<f32>(lin, fi.color.a * alpha);
    }
    // rounded outline (inside the rect bounds)
    let w = max(fi.params.z, 0.5);
    let alpha = 1.0 - smoothstep(-0.6, 0.6, abs(d + w * 0.5) - w * 0.5);
    return vec4<f32>(lin, fi.color.a * alpha);
}
