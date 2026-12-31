// Shared 3D shaders: background, lit tiles/board and additive glow billboards.
// All entry points share the same Globals + number atlas bind group.

struct Globals {
    view_proj: mat4x4<f32>,
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
    cam_pos: vec4<f32>,  // xyz = eye position, w = time (seconds)
    viewport: vec4<f32>, // w, h, 1/w, 1/h (physical pixels)
    key_dir: vec4<f32>,  // xyz = direction towards the key light
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var num_tex: texture_2d<f32>;
@group(0) @binding(2) var num_samp: sampler;

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2));
}

// ---------------------------------------------------------------------------
// Background: full-screen gradient with a soft glow behind the board and a
// vignette.
// ---------------------------------------------------------------------------

struct BgOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_background(@builtin(vertex_index) vi: u32) -> BgOut {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = pts[vi];
    var out: BgOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = p * 0.5 + 0.5;
    return out;
}

@fragment
fn fs_background(in: BgOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let aspect = g.viewport.x * g.viewport.w;

    // neutral charcoal: the blocks provide the only chroma on the stage
    let top = srgb_to_linear(vec3<f32>(0.050, 0.050, 0.056));
    let bottom = srgb_to_linear(vec3<f32>(0.112, 0.110, 0.118));
    var col = mix(bottom, top, smoothstep(0.0, 1.0, uv.y));

    // soft neutral light pool behind the board
    let p = vec2<f32>((uv.x - 0.5) * aspect, uv.y - 0.47);
    let d = length(p);
    col += srgb_to_linear(vec3<f32>(0.26, 0.25, 0.25)) * exp(-d * d * 3.4) * 0.40;

    // vignette
    let vq = vec2<f32>((uv.x - 0.5) * aspect, uv.y - 0.5);
    col *= mix(0.42, 1.0, smoothstep(1.25, 0.35, length(vq)));

    // dither against banding
    let n = fract(sin(dot(in.pos.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453);
    col += (n - 0.5) * (0.8 / 255.0);
    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}

// ---------------------------------------------------------------------------
// Tiles and board: plain boxes whose height grows when highlighted.
// ---------------------------------------------------------------------------

struct VertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct InstanceIn {
    @location(3) pos_h: vec4<f32>,   // x, base y, z, base height
    @location(4) dims: vec4<f32>,    // width, depth, extra height, drawn (0..1)
    @location(5) num: vec4<f32>,     // printed value, digit count, unused, unused
    @location(6) color: vec4<f32>,   // sRGB tint, a = kind (0 tile, 1 board)
    @location(7) extra: vec4<f32>,   // flash, has_number, phase, gold glow
};

struct SceneOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) local_uv: vec2<f32>,
    @location(3) @interpolate(flat) num: vec4<f32>,
    @location(4) local_pos: vec3<f32>,
    @location(5) @interpolate(flat) color: vec4<f32>,
    @location(6) @interpolate(flat) extra: vec4<f32>,
    @location(7) drawn: f32,
};

@vertex
fn vs_scene(v: VertexIn, inst: InstanceIn) -> SceneOut {
    // Already-drawn blocks (dims.w = 1) sink lower than the resting blocks and
    // shrink a little, so the free numbers stand proud of them. The base stays
    // on the board; highlighting extrudes the block upward.
    let sink = 0.25 * clamp(inst.dims.w, 0.0, 1.0);
    let shrink = 1.0 - 0.30 * clamp(inst.dims.w, 0.0, 1.0);
    let width_s = inst.dims.x * shrink;
    let depth_s = inst.dims.y * shrink;
    let height = max(inst.pos_h.w + inst.dims.z - sink, 0.002);
    let base = vec3<f32>(inst.pos_h.x, inst.pos_h.y, inst.pos_h.z);
    let world = base + vec3<f32>(v.pos.x * width_s, v.pos.y * height, v.pos.z * depth_s);
    let n = normalize(vec3<f32>(v.normal.x / width_s, v.normal.y / height, v.normal.z / depth_s));

    var out: SceneOut;
    out.clip = g.view_proj * vec4<f32>(world, 1.0);
    out.world_pos = world;
    out.world_normal = n;
    out.local_uv = v.uv;
    out.num = inst.num;
    out.local_pos = v.pos;
    out.color = inst.color;
    out.extra = inst.extra;
    out.drawn = inst.dims.w;
    return out;
}

@fragment
fn fs_scene(in: SceneOut) -> @location(0) vec4<f32> {
    let N = normalize(in.world_normal);
    let V = normalize(g.cam_pos.xyz - in.world_pos);
    let time = g.cam_pos.w;

    let is_board = in.color.a > 0.5;
    // width of one tile face in screen pixels (derivative taken in uniform
    // control flow so it can drive the number LOD below)
    let face_px = 1.0 / max(fwidth(in.local_uv.x), 1e-6);
    let topness = smoothstep(0.985, 0.999, N.y);
    let flash = in.extra.x;
    let has_num = in.extra.y;
    let phase = in.extra.z;
    let gold = in.extra.w;
    let pulse = 0.5 + 0.5 * sin(time * 3.2 + phase);

    // ---- albedo (linear)
    var albedo = srgb_to_linear(in.color.rgb);
    // drawn blocks are shrunk in the vertex shader (drawn_w): their printed
    // number's face is proportionally larger, so the glyph box grows to match
    var num_albedo = srgb_to_linear(vec3<f32>(0.94, 0.92, 0.88));
    // already drawn this round: darker, flatter, no speculars
    let drawn = clamp(in.drawn, 0.0, 1.0);

    if (is_board) {
        // soft radial falloff on the board's top face, grounded darker walls
        let p = in.local_uv - vec2<f32>(0.5);
        albedo *= 1.0 - 0.38 * smoothstep(0.22, 0.70, length(p)) * topness;
        albedo *= mix(0.55, 1.0, smoothstep(0.0, 0.85, in.local_pos.y));
    } else {
        // subtle sheen across each tile top and a faint inset frame line
        albedo *= mix(1.06, 0.90, smoothstep(0.0, 1.0, in.local_uv.y));
        let edge = min(min(in.local_uv.x, 1.0 - in.local_uv.x), min(in.local_uv.y, 1.0 - in.local_uv.y));
        let groove = 1.0 - smoothstep(0.0, 0.016, abs(edge - 0.075));
        albedo *= 1.0 - 0.16 * groove * topness;
        // walls darken towards the board so stacked blocks read as grounded
        albedo *= mix(0.62, 1.0, smoothstep(0.0, 0.55, in.local_pos.y));
        // already drawn: clearly darker and desaturated so the free numbers pop
        let gray = dot(albedo, vec3<f32>(0.299, 0.587, 0.114));
        albedo = mix(albedo, vec3<f32>(gray) * 0.80, drawn * 0.55);
        albedo *= mix(1.0, 0.42, drawn);
    }

    // single-theme accent: the winner is the saturated accent body, the
    // rolling candidate warms toward the ink color instead of flashing neon.
    let accent_body = srgb_to_linear(vec3<f32>(1.0, 0.66, 0.20));
    let roll_body = srgb_to_linear(vec3<f32>(0.98, 0.90, 0.72));
    albedo = mix(albedo, accent_body, clamp(gold, 0.0, 1.0) * 0.88);
    albedo = mix(albedo, roll_body, clamp(flash, 0.0, 1.0) * 0.55);
    num_albedo = mix(num_albedo, vec3<f32>(0.99, 0.96, 0.88), clamp(gold, 0.0, 1.0) * 0.9);
    num_albedo = mix(num_albedo, vec3<f32>(1.0, 0.95, 0.82), clamp(flash, 0.0, 1.0) * 0.7);

    // ---- direct lighting (linear): one warm key, one neutral rim, hemisphere
    let Lk = normalize(g.key_dir.xyz);
    let key_col = vec3<f32>(1.0, 0.95, 0.88) * 1.45;
    let Lf = normalize(vec3<f32>(0.75, 0.30, 0.55));
    let fill_col = vec3<f32>(0.86, 0.90, 1.0) * 0.22;

    let ndl_key = max(dot(N, Lk), 0.0);
    let ndl_fill = max(dot(N, Lf), 0.0);
    let hemi = mix(vec3<f32>(0.095, 0.095, 0.105), vec3<f32>(0.29, 0.28, 0.27), N.y * 0.5 + 0.5);
    var lighting = hemi + key_col * ndl_key + fill_col * ndl_fill;

    let Hk = normalize(Lk + V);
    let Hf = normalize(Lf + V);
    var spec = vec3<f32>(0.0);
    spec += key_col * pow(max(dot(N, Hk), 0.0), 56.0) * 0.40;
    spec += fill_col * pow(max(dot(N, Hf), 0.0), 40.0) * 0.35;
    let fres = pow(1.0 - max(dot(N, V), 0.0), 4.0);
    spec += vec3<f32>(0.85, 0.85, 0.90) * fres * 0.14;
    // drawn blocks are flat: kill their sheen
    spec *= (1.0 - drawn * 0.9);

    // ---- embossed number (top faces only), composed from the static digit
    // atlas (5 x 2 cells of 256 x 352 px: digit d sits at (d % 5, d / 5)).
    var base = albedo;
    var emissive = vec3<f32>(0.0);
    let top_mask = topness * has_num;
    if (has_num > 0.5) {
        let value = in.num.x;
        let digits = i32(clamp(in.num.y, 1.0, 5.0));
        // face-space width of one digit cell: longer numbers use smaller
        // digits. `local_uv` runs across the *shrunk* face of drawn blocks,
        // so the glyph box is scaled by the inverse shrink to keep the printed
        // number centred and readable on the smaller top.
        var gw = 0.14;
        if (digits == 1) { gw = 0.36; }
        else if (digits == 2) { gw = 0.27; }
        else if (digits == 3) { gw = 0.20; }
        else if (digits == 4) { gw = 0.165; }
        let grow = 1.0 / (1.0 - 0.30 * drawn);
        gw *= grow;
        let gh = gw * (352.0 / 256.0);
        let total_w = gw * f32(digits);
        let fx = (in.local_uv.x - (0.5 - total_w * 0.5)) / gw;
        let fy = (in.local_uv.y - (0.5 - gh * 0.5)) / gh;
        // hide the digits once a tile is only a few pixels wide (overview)
        let num_fade = smoothstep(7.0, 13.0, face_px);
        var a = 0.0;
        var a_l = 0.0;
        var a_r = 0.0;
        if (num_fade > 0.001 && fx >= 0.0 && fx < f32(digits) && fy >= 0.0 && fy <= 1.0) {
            let di = i32(floor(fx));
            let fu = fx - f32(di);
            let place = pow(10.0, f32(digits - 1 - di));
            let dv = i32(floor(value / place + 1e-4)) % 10;
            let cell = vec2<f32>(f32(dv % 5), f32(dv / 5));
            let uv = (cell + vec2<f32>(fu, fy)) * vec2<f32>(1.0 / 5.0, 1.0 / 2.0);
            let lod = clamp(log2(256.0 / max(face_px * gw, 1e-3)), 0.0, 10.0);
            let texel = vec2<f32>(1.15 / 1280.0, 1.15 / 704.0);
            a = textureSampleLevel(num_tex, num_samp, uv, lod).r;
            a_l = textureSampleLevel(num_tex, num_samp, uv - texel, lod).r;
            a_r = textureSampleLevel(num_tex, num_samp, uv + texel, lod).r;
        }
        a *= num_fade;
        a_l *= num_fade;
        a_r *= num_fade;
        let hl = clamp(a - a_l, 0.0, 1.0);
        let sh = clamp(a - a_r, 0.0, 1.0);
        let drop = clamp(a_l - a, 0.0, 1.0);
        let emboss = 1.0 + 0.55 * hl - 0.50 * sh;
        let num_col = num_albedo * emboss;
        base = mix(base, num_col, a * top_mask);
        lighting *= 1.0 - 0.55 * drop * top_mask;

        // the printed number: warm when lit, cool-ink for a rolling candidate,
        // and visibly dimmer on blocks that were already drawn this round
        num_albedo *= mix(1.0, 0.55, drawn * (1.0 - max(clamp(gold, 0.0, 1.0), clamp(flash, 0.0, 1.0))));
        let glow_col = mix(vec3<f32>(1.0, 0.93, 0.78), vec3<f32>(1.0, 0.76, 0.36), clamp(gold, 0.0, 1.0));
        let glow_amt = gold * (1.30 + 0.28 * pulse) + flash * 1.05;
        emissive += glow_col * glow_amt * a * top_mask;
    }

    var col = base * lighting + spec;
    if (!is_board) {
        // the highlight itself: the accent body glows softly when settled, the
        // rolling candidate is a bright warm wash (no neon hue change)
        let accent_em = srgb_to_linear(vec3<f32>(1.0, 0.60, 0.16));
        let roll_em = srgb_to_linear(vec3<f32>(1.0, 0.88, 0.66));
        col += accent_em * gold * (0.52 + 0.20 * pulse) * (0.35 + 0.65 * topness);
        col += roll_em * flash * 0.80 * (0.35 + 0.65 * topness);
    }
    col += emissive;

    // exponential tonemap, then the sRGB target does the gamma encoding
    col = vec3<f32>(1.0) - exp(-col * 1.35);
    let n = fract(sin(dot(in.clip.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453);
    col += (n - 0.5) * (0.8 / 255.0);
    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

// ---------------------------------------------------------------------------
// Additive camera-facing glow billboards (highlight bloom, dust motes).
// ---------------------------------------------------------------------------

struct GlowInstance {
    @location(0) center: vec4<f32>, // xyz = centre, w = radius (world units)
    @location(1) color: vec4<f32>,  // rgb = linear colour, a = intensity
    @location(2) params: vec4<f32>, // x = radial falloff power
};

struct GlowOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    @location(2) @interpolate(flat) params: vec4<f32>,
};

@vertex
fn vs_glow(@builtin(vertex_index) vi: u32, inst: GlowInstance) -> GlowOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let c = corners[vi];
    let center_v = (g.view * vec4<f32>(inst.center.xyz, 1.0)).xyz;
    let offset = c * inst.center.w;
    let pos_v = center_v + vec3<f32>(offset.x, offset.y, 0.0);

    var out: GlowOut;
    out.clip = g.proj * vec4<f32>(pos_v, 1.0);
    out.local = c;
    out.color = inst.color;
    out.params = inst.params;
    return out;
}

@fragment
fn fs_glow(in: GlowOut) -> @location(0) vec4<f32> {
    let r = length(in.local);
    let fall = pow(clamp(1.0 - r, 0.0, 1.0), in.params.x);
    return vec4<f32>(in.color.rgb * in.color.a * fall, 0.0);
}
