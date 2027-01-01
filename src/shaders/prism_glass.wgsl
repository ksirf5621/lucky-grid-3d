// Liquid Glass — WGSL port of prism_ui shaders/liquid_glass.frag
// (chen08209/prism_ui, GPL-3.0). One pane per instance: the vertex stage takes
// the pane rect (dp, top-left origin in the viewport) from the instance
// buffer; the fragment stage is the Dart shader's body, reading the captured
// backdrop `glass_tex` and the per-pane uniforms `u`.

// The floats are packed exactly as Flutter's FragmentShader.setFloat() fills
// them (Dart's _uniformsToShape + _mappingUniforms + _look, declaration order,
// no alignment padding), so the buffer is read as a flat float array and the
// named uniforms are views into it at their Dart float indices.
struct GlassUniforms {
  f: array<vec4<f32>, 57>,
};

// Flat float index -> value, as the buffer stores it.
fn gf(i: u32) -> f32 {
  return u.f[i / 4u][i % 4u];
}
fn gv4(i: u32) -> vec4<f32> {
  return vec4<f32>(gf(i), gf(i + 1u), gf(i + 2u), gf(i + 3u));
}
fn gv3(i: u32) -> vec3<f32> {
  return vec3<f32>(gf(i), gf(i + 1u), gf(i + 2u));
}
fn gv2(i: u32) -> vec2<f32> {
  return vec2<f32>(gf(i), gf(i + 1u));
}


// Module 1 — pane pass (group 0: pane uniforms + blurred capture; group 1: viewport).
// Pane pass (group 0): dynamic-offset uniform buffer slot for the pane,
// blurred backdrop capture, filtering sampler; group 1: the viewport.
@group(0) @binding(0) var<uniform> u: GlassUniforms;

// Uniform views: names as in shaders/liquid_glass.frag, at their Dart float indices.
fn uSize() -> vec2<f32> { return gv2(0u); }
fn uFrame() -> vec4<f32> { return gv4(2u); }
fn uSample() -> vec4<f32> { return gv4(6u); }
fn uClamp() -> vec4<f32> { return gv4(10u); }
fn uTexels() -> vec2<f32> { return gv2(14u); }
fn uHazeSample() -> vec4<f32> { return gv4(16u); }
fn uHazeClamp() -> vec4<f32> { return gv4(20u); }
fn uHaze() -> f32 { return gf(24u); }
fn uVeil() -> vec4<f32> { return gv4(25u); }
fn uShape() -> vec4<f32> { return gv4(29u); }
fn uCorners() -> vec4<f32> { return gv4(33u); }
fn uCurves(i: u32) -> vec4<f32> { return gv4(37u + i * 4u); }
fn uOptics() -> vec3<f32> { return gv3(85u); }
fn uTint() -> vec4<f32> { return gv4(88u); }
fn uLight() -> vec3<f32> { return gv3(92u); }
fn uGlow() -> vec4<f32> { return gv4(95u); }
fn uGlowSpread() -> vec2<f32> { return gv2(99u); }
fn uEdge() -> vec3<f32> { return gv3(101u); }
fn uGround() -> vec3<f32> { return gv3(104u); }
fn uRim() -> vec4<f32> { return gv4(107u); }
fn uOutlined() -> f32 { return gf(111u); }
fn uShineTurns(i: u32) -> vec4<f32> { return gv4(112u + i * 4u); }
fn uShineLit(i: u32) -> vec4<f32> { return gv4(120u + i * 4u); }
fn uShineEnds(i: u32) -> vec4<f32> { return gv4(128u + i * 4u); }
fn uShineShares(i: u32) -> vec4<f32> { return gv4(140u + i * 4u); }
fn uInner() -> vec4<f32> { return gv4(220u); }
fn uContrastUvFade() -> vec3<f32> { return gv3(224u); }
@group(0) @binding(1) var glass_tex: texture_2d<f32>;
@group(0) @binding(2) var glass_samp: sampler;
@group(1) @binding(0) var<uniform> g_vp: vec4<f32>;


struct VsOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) point: vec2<f32>,
};

@vertex
fn vs_glass(@builtin(vertex_index) vi: u32, @location(0) rect: vec4<f32>) -> VsOut {
  var corners = array<vec2<f32>, 6>(
    vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
  );
  let c = corners[vi];
  let px = rect.xy + c * rect.zw;
  var out: VsOut;
  out.clip = vec4<f32>(px.x * g_vp.z * 2.0 - 1.0, 1.0 - px.y * g_vp.w * 2.0, 0.0, 1.0);
  out.point = px;
  return out;
}


const kLuma = vec3<f32>(0.2126, 0.7152, 0.0722);
// Fewer taps leave a swirl over sharp text; 64 leave a faint one at 3x, too
// fine to see. A count taken from a uniform costs as much as 96 constant taps,
// so a narrower frost takes a constant count of its own, its taps no further
// apart than 64 leave those of the widest.
const kFrostTaps: i32 = 64;
const kGoldenAngle: f32 = 2.39996322973;
// 1.2 times the engine's kernel reach of (sigma - 0.5) * sqrt(3) pixels, which
// on a Vogel disc fits its blur best.
const kFrostReach: f32 = 2.07846096908;
// Measured on iOS 27: the width of the dark line in dp and the most it takes
// off a channel of the backdrop.
const kLine: f32 = 0.67;
const kLineCap: f32 = 0.298;
// The most the engine's superellipse corner lies inside a circular one, as a
// share of the radius, with room to spare over the 1.8% it reaches.
const kCornerGap: f32 = 0.03;
// How far in dp a lens's ends darken in from the rim.
const kEndShade: f32 = 3.0;
// How far in dp from the rim the color channels part, and where they start
// to close: iOS parts them nearly as far across a lens's band as at its rim.
const kPartReach: f32 = 10.0;
const kPartHold: f32 = 7.0;
// Measured on iOS 27 controls: how far in dp the highlight's tail reaches.
const kRimTail: f32 = 4.5;
// A frost this wide in dp reads the backdrop's luma once, as a haze does.
const kSteadyFrost: f32 = 8.0;

fn veiled(color: vec4<f32>) -> vec4<f32> {
  return color * (1.0 - uVeil().a) + vec4<f32>(uVeil().rgb * uVeil().a, uVeil().a);
}

fn texel(pixel: vec2<f32>) -> vec4<f32> {
  // uSample().zw: origin, step; the clamp rect (Dart uClamp) is the atlas
  // reduced by half a texel so the bilinear filter never leaves it.
  let last = vec2<f32>(uSize().x - 0.5, uSize().y - 0.5);
  let p = clamp(pixel, vec2<f32>(0.0), last);
  return textureSampleLevel(glass_tex, glass_samp, p / uSize(), 0.0);
}

fn sampleGlass(point: vec2<f32>) -> vec4<f32> {
  return texel((point - uSample().xy) / uSample().zw);
}

fn sampleHaze(point: vec2<f32>) -> vec4<f32> {
  return texel((point - uHazeSample().xy) / uHazeSample().zw);
}

fn frostDisc(center: vec2<f32>, reach: vec2<f32>, falloff: f32, taps: i32) -> vec4<f32> {
  let n = f32(taps);
  let decay = exp(-falloff / n);
  var weight = sqrt(decay);
  let turn = vec2<f32>(cos(kGoldenAngle), sin(kGoldenAngle));
  var ray = vec2<f32>(1.0, 0.0);
  var sum = vec4<f32>(0.0);
  var total = 0.0;
  for (var i = 0; i < taps; i = i + 1) {
    let spread = sqrt((f32(i) + 0.5) / n);
    sum = sum + texel(center + ray * reach * spread) * weight;
    total = total + weight;
    weight = weight * decay;
    ray = vec2<f32>(ray.x * turn.x - ray.y * turn.y, ray.x * turn.y + ray.y * turn.x);
  }
  return sum / total;
}

fn frostDisc16(center: vec2<f32>, reach: vec2<f32>, falloff: f32) -> vec4<f32> {
  return frostDisc(center, reach, falloff, 16);
}

fn frostDisc32(center: vec2<f32>, reach: vec2<f32>, falloff: f32) -> vec4<f32> {
  return frostDisc(center, reach, falloff, 32);
}

fn frostDisc64(center: vec2<f32>, reach: vec2<f32>, falloff: f32) -> vec4<f32> {
  return frostDisc(center, reach, falloff, kFrostTaps);
}

// The engine's Gaussian of a frost sigma in device pixels, past what the
// texture holds, read on a Vogel disc.
fn sampleFrosted(point: vec2<f32>, frost: f32) -> vec4<f32> {
  let s0 = frost / uSample().zw;
  let sigma = sqrt(max(s0 * s0 - vec2<f32>(uTexels().y * uTexels().y), vec2<f32>(0.0)));
  let reach = max(sigma - vec2<f32>(0.5), vec2<f32>(0.0)) * kFrostReach;
  if (reach.x <= 0.0 || reach.y <= 0.0) {
    return sampleGlass(point);
  }
  let ratio = reach / sigma;
  let falloff = 0.5 * ratio.x * ratio.y;
  let center = (point - uSample().xy) / uSample().zw;
  let widest = max(sigma.x, sigma.y);
  if (widest <= 2.0) {
    return frostDisc16(center, reach, falloff);
  }
  if (widest <= 3.5) {
    return frostDisc32(center, reach, falloff);
  }
  return frostDisc64(center, reach, falloff);
}

// Its taps sit a frost sigma apart, so that a glyph passing under one point
// does not flicker the tint; a haze or a wide frost is blurred enough to read
// once.
fn sampleBehind(point: vec2<f32>) -> vec4<f32> {
  if (uHaze() > 0.0) {
    return sampleHaze(point);
  }
  if (uShape().w >= kSteadyFrost) {
    return sampleGlass(point);
  }
  let spread = vec2<f32>(uShape().w, -uShape().w);
  return 0.25 * (sampleGlass(point + spread.xx)
      + sampleGlass(point + spread.yy)
      + sampleGlass(point + spread.xy)
      + sampleGlass(point + spread.yx));
}

fn roundedBoxDistance(p: vec2<f32>, halfSize: vec2<f32>, radius: f32) -> f32 {
  let q = abs(p) - halfSize + radius;
  return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

fn roundedBoxNormal(p: vec2<f32>, halfSize: vec2<f32>, radius: f32) -> vec2<f32> {
  let q = abs(p) - halfSize + radius;
  var n = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), q.x > q.y);
  if (q.x > 0.0 && q.y > 0.0) {
    n = normalize(q);
  }
  return n * vec2<f32>(select(1.0, -1.0, p.x < 0.0), select(1.0, -1.0, p.y < 0.0));
}

// How far inside one octant of the engine's rounded superellipse a point lies,
// in the octant's frame (impeller/geometry/round_superellipse_param.cc): a
// superellipse of half side a up to J, then a circular arc. Close to exact
// only within a few dp of the curve.
fn octantInset(point: vec2<f32>, a: f32, curve: vec4<f32>, center: vec2<f32>) -> f32 {
  let fromCenter = point - center;
  let toJoint = curve.yz - center;
  if (toJoint.x * fromCenter.y < toJoint.y * fromCenter.x) {
    return curve.w - length(fromCenter);
  }
  let n = curve.x;
  let s = max(point, vec2<f32>(0.0)) / a;
  let major = max(max(s.x, s.y), 1e-4);
  let norm = major * pow(1.0 + pow(min(s.x, s.y) / major, n), 1.0 / n);
  let slope = pow(s / norm, vec2<f32>(n - 1.0));
  return a * (1.0 - norm) / max(length(slope), 1e-4);
}

// A corner's quadrant lies about the pane's center, as the engine lays it when
// all corners are alike, and its octants part along the diagonal through where
// their arcs meet, half the difference of the sides off center.
fn cornerInset(p: vec2<f32>, halfSize: vec2<f32>) -> f32 {
  let side = step(vec2<f32>(0.0), p);
  let along = mix(
    mix(uCurves(u32(0)), uCurves(u32(3)), side.x),
    mix(uCurves(u32(9)), uCurves(u32(6)), side.x),
    side.y
  );
  let across = mix(
    mix(uCurves(u32(1)), uCurves(u32(4)), side.x),
    mix(uCurves(u32(10)), uCurves(u32(7)), side.x),
    side.y
  );
  let centers = mix(
    mix(uCurves(u32(2)), uCurves(u32(5)), side.x),
    mix(uCurves(u32(11)), uCurves(u32(8)), side.x),
    side.y
  );
  let q = abs(p);
  if (along.x < 2.0) {
    return min(halfSize.x - q.x, halfSize.y - q.y);
  }
  let c = halfSize.x - halfSize.y;
  if (q.y + c >= q.x) {
    return octantInset(vec2<f32>(q.x, q.y + c), halfSize.x, along, centers.xy);
  }
  return octantInset(vec2<f32>(q.y, q.x - c), halfSize.y, across, centers.zw);
}

// The highlight's bands over depths a to b in from the rim, on average.
fn shineAcross(a: f32, b: f32) -> f32 {
  var sum = 0.0;
  var start = 0.0;
  for (var i = 0; i < 3; i = i + 1) {
    let ends = uShineEnds(u32(i));
    let starts = vec4<f32>(start, ends.xyz);
    sum += dot(
      uShineShares(u32(i)),
      max(min(vec4<f32>(b), ends) - max(vec4<f32>(a), starts), vec4<f32>(0.0))
    );
    start = ends.w;
  }
  return sum / max(b - a, 1e-4);
}

// The highlight's brightness a turn from the vertical, as the sweep the
// fallback draws it with lays it out.
fn shineAround(turn: f32) -> f32 {
  let startTurns = uShineTurns(u32(0));
  let lastTurns = uShineTurns(u32(1));
  let startLit = uShineLit(u32(0));
  let lastLit = uShineLit(u32(1));
  let firstEnds = vec4<f32>(startTurns.yzw, lastTurns.x);
  let lastEnds = lastTurns.yzw;
  let firstRise = vec4<f32>(startLit.yzw, lastLit.x) - startLit;
  let lastRise = vec4<f32>(lastLit.y - lastLit.x, lastLit.z - lastLit.y, lastLit.w - lastLit.z, 0.0);
  let t = vec4<f32>(turn);
  let a = clamp((t - startTurns) / max(firstEnds - startTurns, vec4<f32>(1e-5)), vec4<f32>(0.0), vec4<f32>(1.0));
  let lastTurnsW = vec4<f32>(lastTurns.x, lastTurns.y, lastTurns.z, 0.0);
  let lastEndsW = vec4<f32>(lastEnds.x, lastEnds.y, lastEnds.z, 0.0);
  let b = clamp((t - lastTurnsW) / max(lastEndsW - lastTurnsW, vec4<f32>(1e-5)), vec4<f32>(0.0), vec4<f32>(1.0));
  return startLit.x + dot(firstRise, a) + dot(lastRise, b);
}

fn shade(point_in: vec2<f32>) -> vec4<f32> {
  let point = point_in;
  let halfSize = uShape().xy * 0.5;
  let halfMinor = min(halfSize.x, halfSize.y);
  let centered = point - halfSize;
  // A pixel here takes only what the whole pane does, by the same sums.
  var whole = false;
  var inset = 0.0;
  var nrm = vec2<f32>(0.0, -1.0);
  // The inset of the line and the highlight. A pane is clipped to the engine's
  // superellipse, up to half a dp inside its circular corners where a long side
  // runs into them, and they keep to it; the optics read deeper than its inset
  // holds true, so they keep the circles. Only the band the line and the
  // highlight can reach works it out.
  var edge = 0.0;
  var lens = uOptics().x < 0.0;
  var shift = vec2<f32>(0.0);
  var frost = uShape().w;
  if (!whole) {
    var litRim = uEdge().x > 0.0 || uRim().w > 0.0 || uLight().x > 0.0;
    let traced = max(
      select(0.0, kLine + uLight().y, litRim),
      select(0.0, uShineEnds(u32(2)).w, uShineLit(u32(0)).x > 0.0)
    );
    if (true) {
      let side = step(vec2<f32>(0.0), centered);
      let radius = min(
        mix(
          mix(uCorners().x, uCorners().y, side.x),
          mix(uCorners().w, uCorners().z, side.x),
          side.y
        ),
        halfMinor
      );
      inset = max(-roundedBoxDistance(centered, halfSize, radius), 0.0);
      nrm = roundedBoxNormal(centered, halfSize, radius);
      edge = inset;
      if (traced > 0.0 && inset < traced + uTexels().x + kCornerGap * radius) {
        edge = max(cornerInset(centered, halfSize), 0.0);
      }
    }

    let bevel = max(min(uShape().z, halfMinor * 0.5), 1e-3);
    let rise = 1.0 - clamp(inset / bevel, 0.0, 1.0);
    if (lens) {
      // As measured on iOS 27, the raised lens reads outward along its nrm
      // all around, by nothing at the rim and its full depth a bevel in, so
      // its outer band draws out what lies right under the rim; the depth then
      // eases off toward the middle.
      shift = nrm * -uOptics().x * smoothstep(0.0, bevel, inset)
          * (1.0 - smoothstep(bevel, halfMinor, inset));
    } else {
      // A bevel of circular profile, fitted to small panes: flat where it
      // meets the face and steepening toward the rim, which reads from so far
      // inside that its outermost band shows the content squeezed and
      // mirrored.
      let depth = min(uOptics().x, halfMinor) * (1.0 - sqrt(1.0 - rise * rise));
      shift = -nrm * depth;
    }
    frost = uShape().w + uEdge().z * rise * rise;
  }

  var base = sampleFrosted(point + shift, frost);
  if (!whole && uEdge().y > 0.0 && inset < kPartReach) {
    // iOS 27 parts red from blue along the nrm's mirror image, across it
    // at the sides and along it at the corners. Along the top and bottom the
    // parting narrows from the rim to what it holds around the ends. At the
    // edge of content drawn alone a channel reaches past the others, so the
    // cover is the widest of them and each channel short of it shows the
    // ground for the rest; left empty it would composite as black.
    let part = nrm.yx * 0.5 * uEdge().y
        * (0.6 + 0.4 * abs(nrm.y) * max(1.0 - inset / kPartHold, 0.0))
        * (1.0 - smoothstep(kPartHold, kPartReach, inset));
    let red = sampleFrosted(point + shift + part, frost);
    let blue = sampleFrosted(point + shift - part, frost);
    let covers = vec3<f32>(red.a, base.a, blue.a);
    let widest = max(base.a, max(red.a, blue.a));
    base = vec4<f32>(
      vec3<f32>(red.r, base.g, blue.b) + (widest - covers) * uGround().xyz,
      widest
    );
  }
  if (uHaze() > 0.0) {
    base = mix(base, sampleHaze(point + shift), uHaze());
  }
  base = veiled(base);
  let alpha = base.a;
  let rawColor = base.rgb / max(alpha, 1e-4);
  var color = mix(vec3<f32>(dot(rawColor, kLuma)), rawColor, uOptics().y) * uOptics().z;
  if (!whole) {
    color *= 1.0 - uLight().z * abs(nrm.x) * exp(-inset / kEndShade);
  }

  let cover = uTint().a;
  var coverage = alpha * (1.0 - cover) + cover;
  var glass = color * alpha * (1.0 - cover) + uTint().rgb * cover;

  if (!whole) {
    // iOS lights the top and bottom of its glass, just inside the line, and
    // on its tab bar fades that around the rounded ends with the nrm's
    // upward part squared, out only at their tips; its controls dim far
    // faster. All screened toward white, a pale tint would clip into a flat
    // white ring. The tail reads the circular inset, as it reaches past where
    // the edge's is worked out, and moves too slowly for the difference to
    // show.
    let within = max(edge - kLine, 0.0);
    var facing: f32;
    if (lens) {
      facing = smoothstep(0.65, 0.95, abs(nrm.y));
    } else {
      let rise2 = nrm.y * nrm.y;
      let rise4 = rise2 * rise2;
      let rise16 = rise4 * rise4 * rise4 * rise4;
      facing = mix(rise2, 0.5 * rise2 * abs(nrm.y) * (1.0 + rise16), uRim().y);
    }
    let band = clamp(1.0 - within / max(uLight().y, 1e-3), 0.0, 1.0);
    let tail = clamp(1.0 - max(inset - kLine, 0.0) / kRimTail, 0.0, 1.0);
    let shine = min(uLight().x * facing * mix(band, tail, uRim().x), 1.0);
    glass += (vec3<f32>(coverage) - (1.0 - uRim().z) * glass) * shine;

    // iOS 27 outlines its glass with a dark line, which UIKit draws just
    // outside the bounds, over the backdrop, where the pane cannot draw, so it
    // takes the outermost pixels here. iOS draws it darkest at the sides; the
    // dock keeps it as faint all around as along the top, as its darker sides
    // read as brackets.
    let line = clamp((kLine - edge) / uTexels().x + 0.5, 0.0, 1.0);
    let across = abs(nrm.x);
    let darken = mix(uEdge().x, uRim().w, across * across * across);
    if ((uEdge().x > 0.0 || uRim().w > 0.0) && line > 0.0) {
      let under = veiled(sampleGlass(point));
      let dark = max(under.rgb - kLineCap * under.a, 0.22 * under.rgb);
      glass = mix(glass, mix(under.rgb, dark, darken), line);
      coverage = mix(coverage, under.a, line);
    }
  }

  // A pixel the rim crosses takes the bands it covers, as the rasterizer
  // weighs the rest by its coverage.
  if (!whole && uShineLit(u32(0)).x > 0.0
      && edge < uShineEnds(u32(2)).w + uTexels().x) {
    let turn = atan2(abs(centered.x), abs(centered.y));
    let pixel = 0.5 * uTexels().x;
    glass += coverage * shineAround(turn)
        * shineAcross(max(edge - pixel, 0.0), edge + pixel);
  }

  return vec4<f32>(min(glass, vec3<f32>(coverage)) * uContrastUvFade().z, coverage * uContrastUvFade().z);
}

@fragment
fn fs_glass(fi: VsOut) -> @location(0) vec4<f32> {
  // vs_glass writes the absolute screen pixel into `point`; the shader's
  // glass space starts at the pane's top-left corner (uFrame.xy).
  if (uShape().x < 0.0) {
    let halfPane = vec2<f32>(-uShape().x, uShape().y) * 0.5;
    let behind = sampleBehind(halfPane)
        + sampleBehind(halfPane * vec2<f32>(0.4, 0.6))
        + sampleBehind(halfPane * vec2<f32>(1.6, 0.6))
        + sampleBehind(halfPane * vec2<f32>(0.4, 1.4))
        + sampleBehind(halfPane * vec2<f32>(1.6, 1.4));
    return behind * 0.2;
  }
  let out = shade(fi.point - uFrame().xy);
  return out * vec4<f32>(1.0, 1.0, 1.0, uContrastUvFade().z);
}


// Module 2 — capture / blur passes (group 0: source texture + sampler; group 1: params).

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
  var corners = array<vec2<f32>, 6>(
    vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
  );
  let c = corners[vi];
  return vec4<f32>(c.x * 2.0 - 1.0, 1.0 - c.y * 2.0, 0.0, 1.0);
}

// Capture / blur pass (group 0): source texture + sampler; group 1: sigma
// px, capture size px (x, y), softness.
@group(0) @binding(0) var cap_tex: texture_2d<f32>;
@group(0) @binding(1) var cap_samp: sampler;
@group(0) @binding(2) var<uniform> cap_p: vec4<f32>;


// Downsample the composed frame into the capture (linear filter averages
// the divisor's texels once, as Flutter's atlas capture does).
@fragment
fn fs_capture(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
  return textureSampleLevel(cap_tex, cap_samp, pos.xy / cap_p.yz, 0.0);
}

// Final copy of the finished glass scene onto the present target (1:1).
@fragment
fn fs_copy(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
  return textureLoad(cap_tex, vec2<i32>(pos.xy), 0);
}

// Separable Gaussian of the capture, sigma cap_p.x px, applied once along x
// and once along y as two draws of the same pass (params.zw hold the axis).
@fragment
fn fs_blur(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
  let size = cap_p.yz;
  let sigma = cap_p.x;
  if (sigma <= 0.0) {
    return textureSampleLevel(cap_tex, cap_samp, pos.xy / size, 0.0);
  }
  let axis = cap_p.w;
  let radius = i32(ceil(min(sigma * 2.5, 48.0)));
  let stepPx = max(sigma * 1.0 / 3.0, 0.5);
  var total = vec4<f32>(0.0);
  var weight = 0.0;
  let dir = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), axis > 0.5);
  for (var i = -radius; i <= radius; i = i + 1) {
    let o = f32(i) * stepPx;
    let wgt = exp(-0.5 * (o / max(sigma, 0.25)) * (o / max(sigma, 0.25)));
    let p = clamp(pos.xy + dir * o, vec2<f32>(0.5), size - vec2<f32>(0.5));
    total = total + textureSampleLevel(cap_tex, cap_samp, p / size, 0.0) * wgt;
    weight = weight + wgt;
  }
  return total / weight;
}


