// Everything flat: boxes, letters, icons, shadows, lines, arrow heads and the finished 3D picture.
struct Globals { size: vec2f, dark: f32, pad: f32 }
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var stage: texture_2d<f32>;
@group(0) @binding(3) var pics: texture_2d_array<f32>;
@group(0) @binding(4) var smooth_: sampler;
@group(0) @binding(5) var photo: texture_2d<f32>;

struct In {
  @location(0) r: vec4f, @location(1) clip: vec4f, @location(2) color: vec4f, @location(3) rim: vec4f,
  @location(4) a: vec4f, // shape, corner radius, width, blur
  @location(5) p: vec4f, @location(6) q: vec4f, // points; the last two: radius of the clip, round corners
}
struct Out {
  @builtin(position) at: vec4f,
  @location(0) @interpolate(flat) r: vec4f, @location(1) @interpolate(flat) clip: vec4f, @location(2) @interpolate(flat) color: vec4f, @location(3) @interpolate(flat) rim: vec4f,
  @location(4) @interpolate(flat) a: vec4f, @location(5) @interpolate(flat) p: vec4f, @location(6) @interpolate(flat) q: vec4f,
}

@vertex fn vs(@builtin(vertex_index) i: u32, v: In) -> Out {
  let reach = select(1.0, v.a.w * 3.0 + 1.0, v.a.x == 2.0);
  var lo = max(v.r.xy - reach, v.clip.xy - 1.0);
  var hi = min(v.r.xy + v.r.zw + reach, v.clip.xy + v.clip.zw + 1.0);
  hi = max(hi, lo);
  let at = mix(lo, hi, vec2f(f32(i & 1u), f32(i >> 1u)));
  return Out(vec4f(at.x / g.size.x * 2.0 - 1.0, 1.0 - at.y / g.size.y * 2.0, 0.0, 1.0), v.r, v.clip, v.color, v.rim, v.a, v.p, v.q);
}

fn round_box(p: vec2f, b: vec2f, r: f32) -> f32 { let q = abs(p) - b + r; return min(max(q.x, q.y), 0.0) + length(max(q, vec2f(0.0))) - r; }
fn cover(d: f32) -> f32 { return clamp(0.5 - d, 0.0, 1.0); }
fn erf(x: vec2f) -> vec2f { let s = sign(x); let a = abs(x); var r = 1.0 + (0.278393 + (0.230389 + 0.078108 * (a * a)) * a) * a; r *= r; return s - s / (r * r); }
fn shade_row(x: f32, y: f32, s: f32, corner: f32, b: vec2f) -> f32 {
  let d = min(b.y - corner - abs(y), 0.0);
  let c = b.x - corner + sqrt(max(0.0, corner * corner - d * d));
  let i = 0.5 + 0.5 * erf((x + vec2f(-c, c)) * (sqrt(0.5) / s));
  return i.y - i.x;
}
fn shade(p: vec2f, b: vec2f, s: f32, corner: f32) -> f32 {
  let lo = clamp(-3.0 * s, p.y - b.y, p.y + b.y);
  let hi = clamp(3.0 * s, p.y - b.y, p.y + b.y);
  let step = (hi - lo) / 6.0;
  var y = lo + step * 0.5;
  var v = 0.0;
  for (var i = 0; i < 6; i++) { v += shade_row(p.x, p.y - y, s, corner, b) * exp(-(y * y) / (2.0 * s * s)) / (2.5066283 * s) * step; y += step; }
  return v;
}
fn three(p: vec2f, a: vec2f, b: vec2f, c: vec2f) -> f32 {
  let e0 = b - a; let e1 = c - b; let e2 = a - c;
  let v0 = p - a; let v1 = p - b; let v2 = p - c;
  let q0 = v0 - e0 * clamp(dot(v0, e0) / dot(e0, e0), 0.0, 1.0);
  let q1 = v1 - e1 * clamp(dot(v1, e1) / dot(e1, e1), 0.0, 1.0);
  let q2 = v2 - e2 * clamp(dot(v2, e2) / dot(e2, e2), 0.0, 1.0);
  let s = sign(e0.x * e2.y - e0.y * e2.x);
  let d = min(min(vec2f(dot(q0, q0), s * (v0.x * e0.y - v0.y * e0.x)), vec2f(dot(q1, q1), s * (v1.x * e1.y - v1.y * e1.x))), vec2f(dot(q2, q2), s * (v2.x * e2.y - v2.y * e2.x)));
  return -sqrt(d.x) * sign(d.y);
}

@fragment fn fs(v: Out) -> @location(0) vec4f {
  let at = v.at.xy;
  let half = v.clip.zw * 0.5;
  let clip = cover(round_box(at - v.clip.xy - half, half, v.q.z));
  if (clip <= 0.0) { discard; }
  let b = v.r.zw * 0.5;
  let p = at - v.r.xy - b;
  let shape = u32(v.a.x + 0.5);
  switch shape {
    case 0u: {
      let bits = u32(v.q.w + 0.5);
      let corner = select(select(8u, 4u, p.x > 0.0), select(1u, 2u, p.x > 0.0), p.y < 0.0);
      let d = round_box(p, b, select(0.0, v.a.y, (bits & corner) != 0u));
      let outer = cover(d);
      let fill = v.color.a * outer;
      var o = vec4f(v.color.rgb * fill, fill);
      if (v.a.z > 0.0) { let e = v.rim.a * (outer - cover(d + v.a.z)); o = vec4f(v.rim.rgb * e, e) + o * (1.0 - e); }
      return o * clip;
    }
    case 1u: {
      var m = textureLoad(atlas, vec2i(v.p.xy + floor(at - v.r.xy)), 0).r;
      if (at.x < v.r.x || at.y < v.r.y || at.x >= v.r.x + v.r.z || at.y >= v.r.y + v.r.w) { m = 0.0; }
      // dark letters on a light ground look thinner than light ones on a dark ground
      let l = dot(v.color.rgb, vec3f(0.3, 0.59, 0.11));
      let a = v.color.a * mix(pow(m, 0.80), m, l) * clip;
      return vec4f(v.color.rgb * a, a);
    }
    case 2u: { let a = v.color.a * shade(p, b, v.a.w, v.a.y) * clip; return vec4f(v.color.rgb * a, a); }
    case 3u: {
      // where two pieces of a line meet, each pixel belongs to one of them: nothing is painted twice
      if (v.q.x < 4.0 && dot(at - v.p.xy, vec2f(cos(v.q.x), sin(v.q.x))) <= 0.0) { discard; }
      if (v.q.y < 4.0 && dot(at - v.p.zw, vec2f(cos(v.q.y), sin(v.q.y))) > 0.0) { discard; }
      let d = v.p.zw - v.p.xy; let q = at - v.p.xy;
      let t = clamp(dot(q, d) / max(dot(d, d), 1e-6), 0.0, 1.0);
      let a = v.color.a * clamp(v.a.z * 0.5 + 0.5 - length(q - d * t), 0.0, min(v.a.z, 1.0)) * clip;
      return vec4f(v.color.rgb * a, a);
    }
    case 4u: { let a = cover(round_box(p, b, v.a.y)) * clip * v.color.a; return vec4f(textureLoad(stage, vec2i(at - v.r.xy), 0).rgb * a, a); }
    case 5u: { let a = v.color.a * cover(three(at, v.p.xy, v.p.zw, v.q.xy)) * clip; return vec4f(v.color.rgb * a, a); }
    case 6u: {
      let bits = u32(v.q.w + 0.5);
      let corner = select(select(8u, 4u, p.x > 0.0), select(1u, 2u, p.x > 0.0), p.y < 0.0);
      let a = cover(round_box(p, b, select(0.0, v.a.y, (bits & corner) != 0u))) * clip * v.color.a;
      let size = vec2f(textureDimensions(pics, 0));
      // only a piece of it: what lies beside it there must not shine in
      if (v.q.x > 0.0) {
        let lod = clamp(log2(v.q.x / v.r.z), 0.0, 3.0);
        let e = 0.5 * exp2(ceil(lod));
        let at_ = clamp(v.p.zw + (p / v.r.zw + 0.5) * v.q.xy, v.p.zw + e, v.p.zw + v.q.xy - e);
        return textureSampleLevel(pics, smooth_, at_ / size, i32(v.p.x + 0.5), lod) * a;
      }
      // the picture covers the box, what does not fit is cut off
      let k = max(v.r.z / size.x, v.r.w / size.y) * v.p.y;
      let uv = p / (size * k) + 0.5;
      return vec4f(textureSampleLevel(pics, smooth_, uv, i32(v.p.x + 0.5), max(log2(1.0 / k), 0.0)).rgb * a, a);
    }
    case 8u: { let a = cover(round_box(p, b, v.a.y)) * clip * v.color.a; return textureSampleLevel(photo, smooth_, p / v.r.zw + 0.5, 0.0) * a; }
    case 7u: {
      let e = v.p.zw - v.p.xy; let f = v.q.xy - v.p.xy; let q = at - v.p.xy;
      let n = e.x * f.y - e.y * f.x; let m = max(abs(n), 1e-4) * select(-1.0, 1.0, n >= 0.0);
      let s = (q.x * f.y - q.y * f.x) / m; let t = (e.x * q.y - e.y * q.x) / m;
      let d = max(max(-s, s - 1.0) * abs(n) / max(length(f), 1e-3), max(-t, t - 1.0) * abs(n) / max(length(e), 1e-3));
      let a = v.color.a * cover(d) * clip;
      return vec4f(v.color.rgb * a, a);
    }
    default: { return vec4f(0.0); }
  }
}
