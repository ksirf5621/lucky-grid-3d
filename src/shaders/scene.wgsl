// Shared 3D shaders: background, lit tiles/board and additive glow billboards.
// All entry points share the same Globals + number atlas bind group.

struct Globals {
    view_proj: mat4x4<f32>,
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
    cam_pos: vec4<f32>,  // xyz = eye position, w = time (seconds)
    viewport: vec4<f32>, // w, h, 1/w, 1/h (physical pixels)
    key_dir: vec4<f32>,  // xyz = direction towards the key light
    accent: vec4<f32>,   // sRGB accent colour for winner / rolling / background tint
    light: vec4<f32>,    // x = 1 for the light theme (light wash of the stage), 0 = dark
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
    let is_light = g.light.x > 0.5;

    if (is_light) {
        // light theme: warm paper-white gradient with a soft accent pool
        let uy = 1.0 - uv.y; // WebGPU target rows run top-down
        let tint = srgb_to_linear(g.accent.rgb);
        let top = srgb_to_linear(vec3<f32>(0.985, 0.975, 0.965));
        let bottom = srgb_to_linear(vec3<f32>(0.945, 0.930, 0.915)) + tint * 0.015;
        var col = mix(bottom, top, smoothstep(0.0, 1.0, uy));
        let p = vec2<f32>((uv.x - 0.5) * aspect, uy - 0.47);
        let d = length(p);
        col = mix(col, col + tint * 0.10 + vec3<f32>(0.015), exp(-d * d * 2.6) * 0.65);
        let vq = vec2<f32>((uv.x - 0.5) * aspect, uy - 0.5);
        col *= mix(1.0, 0.90, smoothstep(0.35, 1.25, length(vq)));
        let n = fract(sin(dot(in.pos.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453);
        col += (n - 0.5) * (0.8 / 255.0);
        return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
    }

    // neutral charcoal tinted (a few percent) toward the accent colour
    let tint = g.accent.rgb;
    let top = srgb_to_linear(vec3<f32>(0.050, 0.050, 0.056)) + srgb_to_linear(tint) * 0.014;
    let bottom = srgb_to_linear(vec3<f32>(0.112, 0.110, 0.118)) + srgb_to_linear(tint) * 0.040;
    var col = mix(bottom, top, smoothstep(0.0, 1.0, uv.y));

    // soft light pool behind the board, gently coloured by the accent
    let p = vec2<f32>((uv.x - 0.5) * aspect, uv.y - 0.47);
    let d = length(p);
    let pool = mix(vec3<f32>(0.26, 0.25, 0.25), srgb_to_linear(tint) * 0.85 + vec3<f32>(0.06), 0.38);
    col += srgb_to_linear(pool) * exp(-d * d * 3.4) * 0.40;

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
    @location(4) dims: vec4<f32>,    // width, depth, extra height, unused (kept 0)
    @location(5) num: vec4<f32>,     // printed value, digit count, drawn-dim (0..1), unused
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
    // Already-drawn blocks get shorter through dims.z (the animated height
    // offset, already carrying the sink), never through a shrink: the
    // footprint (dims.x / dims.y) is always the full block size. dims.w is kept
    // at 0 by the host; the dimming factor travels in num.z.
    let width_s = inst.dims.x;
    let depth_s = inst.dims.y;
    let height = max(inst.pos_h.w + inst.dims.z, 0.002);
    let base = vec3<f32>(inst.pos_h.x, inst.pos_h.y, inst.pos_h.z);
    let world = base + vec3<f32>(v.pos.x * width_s, v.pos.y * height, v.pos.z * depth_s);
    let n = normalize(v.normal);

    var out: SceneOut;
    out.clip = g.view_proj * vec4<f32>(world, 1.0);
    out.world_pos = world;
    out.world_normal = n;
    out.local_uv = v.uv;
    out.num = inst.num;
    out.local_pos = v.pos;
    out.color = inst.color;
    out.extra = inst.extra;
    // dimming factor comes from num.z (dims.w stays 0: no shrinking)
    out.drawn = inst.num.z;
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
    // drawn blocks keep their footprint and only lose height, so the printed
    // number keeps its regular size. Resting tiles print warm off-white ink;
    // highlighted tiles switch to the dark on-accent ink below.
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

    // accent: the winner is the saturated accent body (the accent comes from
    // the UI palette), the rolling candidate is a lighter wash of the same hue.
    let acc = g.accent.rgb;
    let accent_body = srgb_to_linear(acc);
    let roll_body = mix(srgb_to_linear(acc), vec3<f32>(0.98, 0.95, 0.88), 0.62);
    albedo = mix(albedo, accent_body, clamp(gold, 0.0, 1.0) * 0.88);
    albedo = mix(albedo, roll_body, clamp(flash, 0.0, 1.0) * 0.55);
    // Highlighted tiles (settled winner = gold, rolling candidate = flash)
    // print the dark on-accent ink, the same role Android uses for onPrimary /
    // onTertiary: white numerals on the bright accent body wash out under the
    // key light and the highlight bloom (DESIGN.md §8, §12).
    let hi_ink = clamp(max(clamp(gold, 0.0, 1.0), clamp(flash, 0.0, 1.0)), 0.0, 1.0);
    num_albedo = mix(num_albedo, srgb_to_linear(vec3<f32>(0.110, 0.082, 0.045)), hi_ink);

    // ---- direct lighting (linear): one warm key, one neutral rim, hemisphere
    let Lk = normalize(g.key_dir.xyz);
    let key_col = vec3<f32>(1.0, 0.95, 0.88) * 1.45;
    let Lf = normalize(vec3<f32>(0.75, 0.30, 0.55));
    let fill_col = vec3<f32>(0.86, 0.90, 1.0) * 0.22;

    let ndl_key = max(dot(N, Lk), 0.0);
    let ndl_fill = max(dot(N, Lf), 0.0);
    let hemi = mix(vec3<f32>(0.095, 0.095, 0.105), vec3<f32>(0.29, 0.28, 0.27), N.y * 0.5 + 0.5);
    var lighting = hemi + key_col * ndl_key + fill_col * ndl_fill;
    // light theme: softer, flatter studio lighting so light tile albedos do not blow out
    let light_k = clamp(g.light.x, 0.0, 1.0);
    lighting = mix(lighting, vec3<f32>(0.80, 0.79, 0.77) + vec3<f32>(0.32, 0.31, 0.29) * ndl_key + vec3<f32>(0.08, 0.08, 0.09) * ndl_fill, light_k * 0.55);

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
    var ink_cov = 0.0; // printed-digit coverage on the top face (0..1)
    let top_mask = topness * has_num;
    if (has_num > 0.5) {
        let value = in.num.x;
        let digits = i32(clamp(in.num.y, 1.0, 5.0));
        // face-space width of one digit cell: longer numbers use smaller digits.
        var gw = 0.14;
        if (digits == 1) { gw = 0.36; }
        else if (digits == 2) { gw = 0.27; }
        else if (digits == 3) { gw = 0.20; }
        else if (digits == 4) { gw = 0.165; }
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
        ink_cov = a * top_mask;
        base = mix(base, num_col, ink_cov);
        lighting *= 1.0 - 0.55 * drop * top_mask;
    }

    var col = base * lighting + spec;
    if (!is_board) {
        // the highlight itself: the accent body glows softly when settled, the
        // rolling candidate is a bright warm wash (no neon hue change). The
        // glow lights the tile body only — the printed digits keep their dark
        // ink so the number stays readable in every accent colour.
        let accent_em = srgb_to_linear(acc) * 0.92;
        let roll_em = mix(srgb_to_linear(acc), vec3<f32>(1.0, 0.90, 0.70), 0.55);
        let body = 1.0 - ink_cov;
        col += accent_em * gold * (0.52 + 0.20 * pulse) * (0.35 + 0.65 * topness) * body;
        col += roll_em * flash * 0.80 * (0.35 + 0.65 * topness) * body;
    }

    // exponential tonemap, then the sRGB target does the gamma encoding
    // (the light theme rolls off harder so bright tiles stay calm)
    col = vec3<f32>(1.0) - exp(-col * mix(1.35, 0.98, clamp(g.light.x, 0.0, 1.0)));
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
    // params.y > 0 cuts a hollow core out of the disc (a ring): the highlight
    // bloom uses it so additive light hugs the block without washing its digits.
    let ring = mix(1.0, smoothstep(in.params.y, in.params.y + 0.32, r), step(0.001, in.params.y));
    return vec4<f32>(in.color.rgb * in.color.a * fall * ring, 0.0);
}

// ---------------------------------------------------------------------------
// Wheel: a round, beveled plinth painted with equal-width wedge sectors.
// The geometry is rotated by the wheel angle on the host; the wedge pattern
// is evaluated per fragment from the top face's local position, so each
// sector carries its label's colour. The pointer math matches, which is what
// makes the landing deterministic.
// ---------------------------------------------------------------------------

struct WheelIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) center: vec4<f32>,      // xyz = wheel centre, w = radius
    @location(4) params: vec4<f32>,      // sector count, sector rotation (radians), settle highlight, unused
    @location(5) color_a: vec4<f32>,     // sRGB colour 0, a = 1 (in the "no repeat" round) / 0 (drawn)
    @location(6) color_b: vec4<f32>,
    @location(7) color_c: vec4<f32>,
    @location(8) color_d: vec4<f32>,
    @location(9) color_e: vec4<f32>,
    @location(10) color_f: vec4<f32>,
};

struct WheelOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) local_uv: vec2<f32>,
    @location(3) local_pos: vec3<f32>,
    @location(4) @interpolate(flat) center: vec4<f32>,
    @location(5) @interpolate(flat) params: vec4<f32>,
    @location(6) @interpolate(flat) col0: vec4<f32>,
    @location(7) @interpolate(flat) col1: vec4<f32>,
    @location(8) @interpolate(flat) col2: vec4<f32>,
    @location(9) @interpolate(flat) col3: vec4<f32>,
    @location(10) @interpolate(flat) col4: vec4<f32>,
    @location(11) @interpolate(flat) col5: vec4<f32>,
};

@vertex
fn vs_wheel(v: WheelIn) -> WheelOut {
    let r = v.center.w;
    let world = v.center.xyz + v.pos * r;
    var out: WheelOut;
    out.clip = g.view_proj * vec4<f32>(world, 1.0);
    out.world_pos = world;
    out.world_normal = normalize(v.normal);
    out.local_uv = v.uv;
    out.local_pos = v.pos;
    out.center = v.center;
    out.params = v.params;
    out.col0 = v.color_a;
    out.col1 = v.color_b;
    out.col2 = v.color_c;
    out.col3 = v.color_d;
    out.col4 = v.color_e;
    out.col5 = v.color_f;
    return out;
}

fn wheel_color(index: i32, a: vec4<f32>, b: vec4<f32>, c: vec4<f32>, d: vec4<f32>, e: vec4<f32>, f: vec4<f32>) -> vec4<f32> {
    let k = ((index % 6) + 6) % 6;
    if (k == 0) { return a; }
    if (k == 1) { return b; }
    if (k == 2) { return c; }
    if (k == 3) { return d; }
    if (k == 4) { return e; }
    return f;
}

@fragment
fn fs_wheel(in: WheelOut) -> @location(0) vec4<f32> {
    let N = normalize(in.world_normal);
    let V = normalize(g.cam_pos.xyz - in.world_pos);
    let time = g.cam_pos.w;
    let topness = smoothstep(0.985, 0.999, N.y);
    let n = max(in.params.x, 1.0);
    let sector_rot = in.params.y;      // the wheel's spin angle (radians)
    let highlight = clamp(in.params.z, 0.0, 1.0);

    // ---- albedo (linear)
    var albedo = vec3<f32>(0.0);
    var label_mask = 0.0;  // 1 of the label zone on the top face (tint / glow target)
    var dim = 1.0;         // 1 for a sector still in play, 0 once drawn

    if (topness > 0.001) {
        let p = (in.local_uv - vec2<f32>(0.5)) * 2.0;   // -1..1 across the disc
        let r = length(p);
        let a = atan2(p.y, p.x);
        let step_a = 6.28318530718 / n;
        let rel = fract((a - sector_rot) / 6.28318530718 + 10.0) * n;
        let idx = i32(floor(rel)) % i32(n);
        let f = rel - floor(rel);                        // 0..1 across the sector
        let c = wheel_color(idx, in.col0, in.col1, in.col2, in.col3, in.col4, in.col5);
        albedo = srgb_to_linear(c.rgb);
        dim = c.a;
        // drawn sectors (no-repeat round): desaturated and darker
        let gray = dot(albedo, vec3<f32>(0.299, 0.587, 0.114));
        albedo = mix(albedo, vec3<f32>(gray) * 0.80 + vec3<f32>(0.020), (1.0 - dim) * 0.55);
        // radial shading: a little lighter in the middle, grounded at the rim
        albedo *= mix(0.88, 1.05, smoothstep(0.98, 0.40, r));
        // sector separators: soft dark lines between wedges (2 % of a sector wide)
        let sep = 1.0 - smoothstep(0.0, 0.020, min(f, 1.0 - f));
        // rim ring: the outer 9 % of the radius
        let rim = smoothstep(0.905, 0.915, r);
        // label zone: from just outside the hub (0.30) to the inner rim (0.62),
        // plus the band the icon discs live in (0.62 .. 0.80)
        let body = smoothstep(0.300, 0.310, r) * (1.0 - rim);
        label_mask = body;
        // separators between sectors (not through the hub)
        let sep_col = srgb_to_linear(vec3<f32>(0.100, 0.098, 0.105));
        albedo = mix(albedo, sep_col, sep * body * 0.80);
        // rim ring: dark, with a soft bevel line
        let rim_col = srgb_to_linear(vec3<f32>(0.170, 0.164, 0.170));
        albedo = mix(albedo, rim_col, rim);
        let bevel_line = 1.0 - smoothstep(0.0, 0.02, abs(r - 0.918));
        albedo *= 1.0 + 0.40 * bevel_line * rim;
        // hub: a dark ringed cap in the middle
        let hub_outer = 1.0 - smoothstep(0.296, 0.304, r);
        let hub_groove = 1.0 - smoothstep(0.0, 0.012, abs(r - 0.292));
        let hub_cap = 1.0 - smoothstep(0.218, 0.226, r);
        let hub_core = 1.0 - smoothstep(0.150, 0.160, r);
        let hub_col = srgb_to_linear(vec3<f32>(0.150, 0.146, 0.152));
        let cap_col = srgb_to_linear(vec3<f32>(0.205, 0.198, 0.196));
        let core_col = srgb_to_linear(vec3<f32>(0.135, 0.132, 0.138));
        albedo = mix(albedo, hub_col, hub_outer);
        albedo = mix(albedo, cap_col, hub_cap);
        albedo = mix(albedo, core_col, hub_core);
        albedo *= 1.0 - 0.55 * hub_groove;
    } else {
        // walls / bevel: neutral plinth tones, darker toward the ground
        let base = srgb_to_linear(vec3<f32>(0.150, 0.146, 0.152));
        albedo = base * mix(1.35, 0.60, smoothstep(0.0, 0.85, in.local_uv.y));
        // the top edge of the bevel catches a little of the accent
        let rim_glow = (1.0 - smoothstep(0.0, 0.10, in.local_uv.y)) * 0.10;
        albedo += srgb_to_linear(g.accent.rgb) * rim_glow;
    }

    // ---- lighting: the same key / fill / hemisphere rig as the tiles
    let Lk = normalize(g.key_dir.xyz);
    let key_col = vec3<f32>(1.0, 0.95, 0.88) * 1.45;
    let Lf = normalize(vec3<f32>(0.75, 0.30, 0.55));
    let fill_col = vec3<f32>(0.86, 0.90, 1.0) * 0.22;
    let ndl_key = max(dot(N, Lk), 0.0);
    let ndl_fill = max(dot(N, Lf), 0.0);
    // flat top under the key: hemispheric ambient kept comparatively high so
    // the saturations stay vivid, with a gentle directional lift
    let hemi = mix(vec3<f32>(0.20, 0.20, 0.22), vec3<f32>(0.60, 0.58, 0.56), N.y * 0.5 + 0.5);
    var lighting = hemi + key_col * ndl_key * 0.26 + fill_col * ndl_fill * 0.85;

    let Hk = normalize(Lk + V);
    let Hf = normalize(Lf + V);
    var spec = vec3<f32>(0.0);
    // the sectors are printed matte faces: a restrained sheen only
    spec += key_col * pow(max(dot(N, Hk), 0.0), 90.0) * 0.20 * topness;
    spec += fill_col * pow(max(dot(N, Hf), 0.0), 40.0) * 0.20;
    let fres = pow(1.0 - max(dot(N, V), 0.0), 4.0);
    spec += vec3<f32>(0.85, 0.85, 0.90) * fres * 0.10;

    var col = albedo * lighting + spec;

    // settle highlight: the winning sector glows softly with the accent
    let pulse = 0.5 + 0.5 * sin(time * 3.2);
    let accent_em = srgb_to_linear(g.accent.rgb) * 0.92;
    col += accent_em * highlight * (0.22 + 0.06 * pulse) * label_mask;

    // exponential tonemap, then the sRGB target does the gamma encoding
    // (light theme rolls off harder so the vivid sectors stay calm on paper)
    col = vec3<f32>(1.0) - exp(-col * mix(1.35, 1.05, clamp(g.light.x, 0.0, 1.0)));
    let nse = fract(sin(dot(in.clip.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453);
    col += (nse - 0.5) * (0.8 / 255.0);
    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
