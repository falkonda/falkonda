// The 3D stage: studio light, contact shadow, soft shading in corners, smooth edge lines, cut faces with hatching.
// Carried over from the approved concept (concept/js/gl.js), so that a part looks the same here.
struct Frame {
  vp: mat4x4f, flat_vp: mat4x4f, // the second one looks straight down, for the shadow
  eye: vec4f, view: vec4f, turn: vec4f, // cos and sin of the camera's turn, dark, mm in a pixel
  size: vec4f, // width, height of the picture; width, height of the half picture
  depth: vec4f, // near, far, reach, dark corners' radius
  pull: vec4f, clip: vec4f, ink: vec4f, mid: vec4f, rim: vec4f, shade: vec4f,
  box: vec4f, // the ground the shadow lies on
  low: vec4f, // height of the ground, two reaches, how much of the shadow is seen
  half: vec4f, // how wide and high the picture opens; the axis of the long lamps and how many there are
  right: vec4f, up: vec4f, cap_o: vec4f, cap_u: vec4f, cap_v: vec4f,
}
struct Item { m: mat4x4f, color: vec4f, look: vec4f, tint: vec4f, more: vec4f, edge: vec4f, ink: vec4f, cap: vec4f, line: vec4f, bend: vec4f, at: vec4u }
// color: rgb, metal | look: rough, alpha, back, flat | more: mode, corners on, cut on | edge: width, thin, fade, how many faces if some have a surface of their own | bend: how much larger bending is shown, where its lines begin in `places`, one through how far the colours reach, the value where they begin
// at: where the colours of its faces and edges begin in `paint`, and how its corners and the places of its lines move in `shifts`; 0 for none

@group(0) @binding(0) var<uniform> f: Frame;
@group(0) @binding(1) var smooth_: sampler;
@group(1) @binding(0) var<storage, read> things: array<vec4f>; // all items one after another, as `Item` has them but all in numbers
@group(1) @binding(1) var<storage, read> paint: array<vec4f>;
@group(1) @binding(2) var<storage, read> shifts: array<vec4f>; // value and movement: of the corners, then of the places of the lines
@group(2) @binding(0) var<storage, read> places: array<vec4u>; // of all lines, for `edge_vs`
@group(2) @binding(1) var<uniform> one: vec4u; // the item for `edge_old_vs`
@group(2) @binding(0) var pic: texture_2d<f32>;
@group(2) @binding(1) var deep: texture_depth_2d;
@group(2) @binding(2) var normals: texture_2d<f32>;
fn deep_at(p: vec2i) -> f32 { return textureLoad(deep, p, 0); }

// ---- the item that is drawn. Equal shapes are drawn at once, so each corner brings along whose it is ----
var<private> it: Item;
fn thing(first: u32, i: u32) -> vec4f { return things[min(first + i, arrayLength(&things) - 1u)]; }
fn whose(no: u32) {
  let k = no * 14u;
  it.m = mat4x4f(thing(k, 0u), thing(k, 1u), thing(k, 2u), thing(k, 3u)); it.more = thing(k, 7u); it.edge = thing(k, 8u); it.ink = thing(k, 9u); it.bend = thing(k, 12u); it.at = vec4u(thing(k, 13u) + 0.5);
}
fn painted(no: u32) {
  let k = no * 14u;
  it.color = thing(k, 4u); it.look = thing(k, 5u); it.tint = thing(k, 6u); it.more = thing(k, 7u); it.edge = thing(k, 8u); it.at = vec4u(thing(k, 13u) + 0.5);
}

// ---- light ----
fn turn(d: vec3f) -> vec3f { return vec3f(f.turn.x * d.x + f.turn.y * d.y, -f.turn.y * d.x + f.turn.x * d.y, d.z); } // x to the viewer, y to the right
fn lamp(d: vec3f, l: vec3f, u: vec3f, s: vec2f, k: f32) -> f32 {
  let c = dot(d, l);
  if (c <= 0.02) { return 0.0; }
  let v = cross(l, u);
  let p = vec2f(dot(d, u), dot(d, v)) / c;
  let q = smoothstep(s + k, s - k * 0.9, abs(p));
  return q.x * q.y * smoothstep(0.02, 0.25, c);
}
fn studio(w: vec3f, r: f32) -> vec3f {
  let d = turn(w); let k = 0.05 + r * 1.15; let g = 1.0 / (1.0 + r * 1.5);
  var c = mix(vec3f(0.30, 0.305, 0.315), vec3f(0.80, 0.815, 0.84), smoothstep(-0.75 - r * 0.4, 0.85 + r * 0.3, d.z));
  c += vec3f(1.35, 1.34, 1.31) * lamp(d, normalize(vec3f(0.25, -0.35, 1.0)), normalize(vec3f(0.0, 1.0, 0.35)), vec2f(0.95, 0.55), k) * g;
  c += vec3f(1.05, 1.06, 1.10) * lamp(d, normalize(vec3f(0.75, -1.0, 0.35)), normalize(vec3f(1.0, 0.75, 0.0)), vec2f(0.5, 0.85), k) * g;
  c += vec3f(0.70, 0.72, 0.76) * lamp(d, normalize(vec3f(0.35, 1.0, 0.18)), normalize(vec3f(1.0, -0.35, 0.0)), vec2f(0.18, 1.1), k) * g;
  c -= vec3f(0.30) * lamp(d, normalize(vec3f(1.0, 0.15, -0.1)), vec3f(0.0, 1.0, 0.0), vec2f(0.35, 0.5), k) * g * (1.0 - r);
  return max(c, vec3f(0.0)) * mix(1.0, 0.86, f.turn.z);
}
fn soft(n: vec3f) -> vec3f {
  let d = turn(n);
  let key = max(dot(d, normalize(vec3f(0.42, -0.62, 0.95))), 0.0); let side = max(dot(d, normalize(vec3f(0.35, 1.0, 0.15))), 0.0);
  return (mix(vec3f(0.36, 0.365, 0.38), vec3f(0.60, 0.61, 0.625), d.z * 0.5 + 0.5) + vec3f(0.50, 0.495, 0.48) * key + vec3f(0.13, 0.135, 0.145) * side) * mix(1.0, 0.84, f.turn.z);
}
fn film(q: vec3f) -> vec3f { let c = max(q, vec3f(0.0)); return pow(c * (1.0 + c * 0.22) / (1.0 + c * 0.52), vec3f(1.0 / 2.2)); }
fn lin(c: vec3f) -> vec3f { return pow(max(c, vec3f(0.0)), vec3f(2.2)); }
fn away(z: f32) -> f32 { return f.depth.x * f.depth.y / (f.depth.y - z * (f.depth.y - f.depth.x)); }

// ---- the faces ----
struct MeshOut { @builtin(position) at: vec4f, @location(0) p: vec3f, @location(1) n: vec3f, @location(2) @interpolate(flat) face: u32, @location(3) value: f32, @location(4) @interpolate(flat) who: u32 }

fn shift(first: u32, i: u32) -> vec4f { if (first == 0u) { return vec4f(0.0); } return shifts[min(first + i, arrayLength(&shifts) - 1u)]; }
fn colour(first: u32, i: u32) -> vec4f { if (first == 0u) { return vec4f(0.0); } return paint[min(first + i, arrayLength(&paint) - 1u)]; }
// a direction that was folded onto a square
fn unpacked(q: vec2f) -> vec3f { let z = 1.0 - abs(q.x) - abs(q.y); let t = max(-z, 0.0); return normalize(vec3f(q.x - select(-t, t, q.x >= 0.0), q.y - select(-t, t, q.y >= 0.0), z)); }
fn moved(p: vec3f, i: u32) -> vec4f { return it.m * vec4f(p + shift(it.at.z, i).yzw * it.bend.x, 1.0); }

@vertex fn mesh_vs(@builtin(vertex_index) i: u32, @location(0) p: vec3f, @location(1) n: vec2f, @location(2) face: u32, @location(3) who: u32) -> MeshOut {
  whose(who);
  let w = moved(p, i);
  return MeshOut(f.vp * w, w.xyz, (it.m * vec4f(unpacked(n), 0.0)).xyz, face, (shift(it.at.z, i).x - it.bend.w) * it.bend.z, who);
}

fn corners_dark(at: vec4f) -> f32 {
  if (it.more.y < 0.5) { return 1.0; }
  let uv = at.xy / f.size.xy; let z = away(at.z); let px = 2.0 / f.size.xy;
  var s = 0.0; var w = 0.0;
  var o = array<vec2f, 5>(vec2f(0.0), vec2f(0.75, 0.25), vec2f(-0.75, -0.25), vec2f(-0.25, 0.75), vec2f(0.25, -0.75));
  for (var i = 0; i < 5; i++) {
    let q = clamp(uv + px * o[i], vec2f(0.0), vec2f(1.0));
    let d = away(deep_at(vec2i(min(q * f.size.zw, f.size.zw - 1.0))));
    let k = 1.0 / (1e-3 + abs(d - z) / f.depth.z * 60.0);
    s += textureSampleLevel(pic, smooth_, q, 0.0).r * k; w += k;
  }
  return s / w;
}
// from deep blue over pale to burnt orange: a fifth of it is told apart by every eye (test in theme.rs)
fn ramp(v: f32) -> vec3f {
  let t = clamp(v, 0.0, 1.0);
  let a = vec3f(0.05, 0.10, 0.42); let b = vec3f(0.14, 0.42, 0.74); let c = vec3f(0.82, 0.89, 0.86); let d = vec3f(0.97, 0.70, 0.25); let e = vec3f(0.72, 0.26, 0.02);
  if (t < 0.25) { return mix(a, b, t / 0.25); }
  if (t < 0.5) { return mix(b, c, (t - 0.25) / 0.25); }
  if (t < 0.75) { return mix(c, d, (t - 0.5) / 0.25); }
  return mix(d, e, (t - 0.75) / 0.25);
}

// long lamps all around the part, seen from a place that turns with it: only the shape moves them
fn lamps(n: vec3f) -> f32 {
  var d = vec3f(1.0, 0.0, 0.0);
  if (f.half.z > 1.5) { d = vec3f(0.0, 0.0, 1.0); } else if (f.half.z > 0.5) { d = vec3f(0.0, 1.0, 0.0); }
  let u = d.zxy; let v = d.yzx;
  let r = reflect(-normalize(u + v * 0.8 + d * 0.45), n);
  let s = sin(atan2(dot(r, u), dot(r, v)) * f.half.w);
  let w = fwidth(s) * 1.1 + 0.02;
  return smoothstep(-w, w, s);
}

@fragment fn mesh_fs(v: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4f {
  painted(v.who);
  let wide = fwidth(v.value * 10.0);
  if (it.more.z > 0.5 && dot(v.p, f.clip.xyz) > f.clip.w) { discard; }
  let V = normalize(f.eye.xyz - v.p);
  var N = normalize(v.n);
  let back = !front;
  if (back) { N = -N; }
  if (dot(N, V) < 0.0) { N = normalize(N - 1.02 * dot(N, V) * V); }
  let st = colour(it.at.x, v.face);
  var base = lin(it.color.rgb); var metal = it.color.a; var rough = it.look.x;
  let own = u32(it.edge.w + 0.5);
  if (own > 0u && v.face < own) { let k = own + v.face * 2u; let b = colour(it.at.x, k + 1u); if (b.y > 0.5) { let a = colour(it.at.x, k); base = lin(a.rgb); metal = a.w; rough = b.x; } }
  let mode = u32(it.more.x + 0.5);
  // (below nothing: no colour of its own there)
  if (mode == 4u && v.value > -0.5) { base = lin(ramp(v.value)); let band = abs(fract(v.value * 10.0) - 0.5); if (wide > 1e-4) { base *= mix(0.78, 1.0, smoothstep(0.0, wide * 1.4, 0.5 - band)); } metal = 0.0; rough = 0.6; }
  if (mode == 3u) { let a = degrees(asin(clamp(dot(N, f.pull.xyz), -1.0, 1.0))); base = lin(select(select(vec3f(0.62, 0.30, 0.52), vec3f(0.93, 0.45, 0.16), a > -0.5), vec3f(0.36, 0.60, 0.62), a > 1.95)); metal = 0.0; rough = 0.6; }
  base = mix(base, lin(st.rgb), st.a * 0.80); metal *= 1.0 - st.a * 0.75;
  base = mix(base, lin(it.tint.rgb), it.tint.a); metal *= 1.0 - it.tint.a * 0.6;
  let R = reflect(-V, N); let nv = max(dot(N, V), 0.0); let A = corners_dark(v.at); let a2 = mix(1.0, A, 0.95);
  let F0 = mix(vec3f(0.045), base, metal);
  var fr = F0 + (max(vec3f(1.0 - rough), F0) - F0) * pow(1.0 - nv, 5.0);
  if (mode == 4u) { fr *= 0.25; }
  var c = base * (1.0 - metal * 0.72) * soft(N) * a2 + fr * studio(R, rough) * mix(1.0, A, 0.8);
  if (mode == 2u) { let q = turn(R); let s = sin(atan2(q.z, q.y + q.x * 0.15) * 13.0); let w = fwidth(s) * 1.1 + 0.02; c = mix(vec3f(0.035), vec3f(0.86), smoothstep(-w, w, s)) * mix(0.8, 1.0, A) + fr * 0.05; }
  if (mode == 5u) { c = mix(vec3f(0.035), vec3f(0.86), lamps(normalize(v.n))) * mix(0.8, 1.0, A) + fr * 0.05; }
  if (it.look.w > 0.0) { c = mix(c, base * mix(0.75, 1.0, nv), it.look.w); }
  if (st.a > 0.0) { c += lin(st.rgb) * st.a * 0.10; }
  var al = it.look.y;
  if (mode == 1u) { al = mix(0.10, 0.55, pow(1.0 - nv, 2.2)) * it.look.y; c *= 1.05; if (st.a > 0.0) { al = mix(al, 0.8, st.a); } }
  if (back && mode != 1u) { c *= it.look.z; }
  let o = vec4f(film(c), 1.0) * al;
  return vec4f(o.rgb, select(o.a, 1.0, mode != 1u && it.look.y >= 1.0));
}

// ---- depth and direction at half size, for the dark corners ----
@fragment fn deep_fs(v: MeshOut) -> @location(0) vec4f {
  it.more = thing(v.who * 14u, 7u);
  if (it.more.z > 0.5 && dot(v.p, f.clip.xyz) > f.clip.w) { discard; }
  var n = normalize(v.n);
  n = vec3f(dot(n, f.right.xyz), dot(n, f.up.xyz), dot(n, f.view.xyz));
  if (n.z < 0.0) { n = -n; }
  return vec4f(n * 0.5 + 0.5, 1.0);
}

struct Full { @builtin(position) at: vec4f, @location(0) uv: vec2f }
@vertex fn full_vs(@builtin(vertex_index) i: u32) -> Full { let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u)); return Full(vec4f(p * 2.0 - 1.0, 0.0, 1.0), vec2f(p.x, 1.0 - p.y)); }

fn place(q: vec2f, z: f32) -> vec3f { let d = away(z); return vec3f((q.x / f.size.z * 2.0 - 1.0) * f.half.x * d, (1.0 - q.y / f.size.w * 2.0) * f.half.y * d, -d); }
// how much of the room around a point is filled
@fragment fn dark_fs(v: Full) -> @location(0) vec4f {
  let at = v.at.xy; let z = deep_at(vec2i(at));
  if (z >= 1.0) { return vec4f(1.0); }
  let p = place(at, z); let n = normalize(textureLoad(normals, vec2i(at), 0).xyz * 2.0 - 1.0); let R = f.depth.w;
  let reach = min(R / (f.half.y * -p.z) * 0.5, 0.16) * f.size.w;
  let ph = fract(52.9829189 * fract(dot(at, vec2f(0.06711056, 0.00583715)))) * 6.2831853;
  var s = 0.0;
  for (var i = 0; i < 14; i++) {
    let k = (f32(i) + 0.5) / 14.0; let a = ph + f32(i) * 2.3999632;
    let q = at + vec2f(cos(a), sin(a)) * reach * k;
    if (q.x < 0.0 || q.y < 0.0 || q.x >= f.size.z || q.y >= f.size.w) { continue; }
    let zz = deep_at(vec2i(q));
    if (zz >= 1.0) { continue; }
    let d = place(q, zz) - p; let d2 = dot(d, d);
    s += max(0.0, dot(d, n) - R * 0.012) / (d2 + R * R * 0.004) * R * max(0.0, 1.0 - d2 / (R * R)) * mix(0.6, 1.0, k);
  }
  return vec4f(vec3f(clamp(1.0 - s * 2.3 / 14.0, 0.0, 1.0)), 1.0);
}
fn blur(at: vec2f, step: vec2f) -> vec4f {
  let z = away(deep_at(vec2i(at))); var s = 0.0; var w = 0.0;
  for (var i = -3; i <= 3; i++) {
    let q = clamp(at + step * f32(i), vec2f(0.0), f.size.zw - 1.0);
    let d = away(deep_at(vec2i(q)));
    let k = exp(-f32(i * i) * 0.14) / (1.0 + abs(d - z) / f.depth.z * 90.0);
    s += textureLoad(pic, vec2i(q), 0).r * k; w += k;
  }
  return vec4f(vec3f(s / w), 1.0);
}
@fragment fn blur_x(v: Full) -> @location(0) vec4f { return blur(v.at.xy, vec2f(1.0, 0.0)); }
@fragment fn blur_y(v: Full) -> @location(0) vec4f { return blur(v.at.xy, vec2f(0.0, 1.0)); }

// ---- background and the shadow on the ground ----
@fragment fn back_fs(v: Full) -> @location(0) vec4f {
  var p = vec2f(v.uv.x, 1.0 - v.uv.y) - vec2f(0.5, 0.56);
  p.x *= f.size.x / f.size.y * 0.62;
  let c = mix(f.mid.rgb, f.rim.rgb, smoothstep(0.02, 0.98, length(p) * 1.18));
  let n = fract(sin(dot(v.at.xy, vec2f(12.9898, 78.233))) * 43758.5453);
  return vec4f(c + (n - 0.5) / 255.0, 1.0);
}
@vertex fn low_vs(@builtin(vertex_index) i: u32, @location(0) p: vec3f, @location(1) n: vec2f, @location(2) face: u32, @location(3) who: u32) -> MeshOut { whose(who); let w = moved(p, i); return MeshOut(f.flat_vp * w, w.xyz, unpacked(n), face, 0.0, who); }
@fragment fn low_fs(v: MeshOut) -> @location(0) vec4f {
  it.more = thing(v.who * 14u, 7u);
  if (it.more.z > 0.5 && dot(v.p, f.clip.xyz) > f.clip.w) { discard; }
  let h = max(0.0, v.p.z - f.low.x);
  return vec4f(exp(-h / f.low.y), exp(-h / f.low.z), 0.0, 1.0);
}
fn spread(uv: vec2f, step: vec2f) -> vec4f {
  var s = vec2f(0.0); var w = 0.0;
  for (var i = -9; i <= 9; i++) { let k = exp(-f32(i * i) / 32.0); s += vec2f(textureSampleLevel(pic, smooth_, uv + step * f32(i) * 0.45, 0.0).r, textureSampleLevel(pic, smooth_, uv + step * f32(i) * 1.7, 0.0).g) * k; w += k; }
  return vec4f(s / w, 0.0, 1.0);
}
@fragment fn spread_x(v: Full) -> @location(0) vec4f { return spread(v.uv, vec2f(1.0 / 256.0, 0.0)); }
@fragment fn spread_y(v: Full) -> @location(0) vec4f { return spread(v.uv, vec2f(0.0, 1.0 / 256.0)); }
@vertex fn floor_vs(@builtin(vertex_index) i: u32) -> Full { let p = vec2f(f32(i & 1u), f32(i >> 1u)); return Full(f.vp * vec4f(mix(f.box.xy, f.box.zw, p), f.low.x, 1.0), p); }
@fragment fn floor_fs(v: Full) -> @location(0) vec4f {
  let s = textureSample(pic, smooth_, vec2f(v.uv.x, 1.0 - v.uv.y)).rg;
  let e = smoothstep(vec2f(0.0), vec2f(0.12), v.uv) * smoothstep(vec2f(1.0), vec2f(0.88), v.uv);
  let a = (1.0 - (1.0 - s.r * 0.55) * (1.0 - s.g * 0.55)) * f.shade.a * f.low.w * e.x * e.y;
  return vec4f(f.shade.rgb * a, a);
}

// ---- edge lines, as wide as told at any distance ----
struct EdgeOut { @builtin(position) at: vec4f, @location(0) c: vec4f, @location(1) d: f32, @location(2) @interpolate(flat) w: f32, @location(3) p: vec3f, @location(4) @interpolate(flat) who: u32 }
fn way(a: vec4f, b: vec4f) -> vec2f { let d = (b.xy / b.w - a.xy / a.w) * f.size.xy * 0.5; let l = length(d); return select(vec2f(0.0), d / max(l, 1e-6), l > 1e-4); }
// Two pieces of a line share the corners where they meet, so nothing between them is painted twice or left out.
// Each piece is given four places one after another. It lies between the middle two; the outer ones count where they belong to the same line.
const SHARP = 0x80000000u; const BEYOND = 0x40000000u; const NONE = 0x3fffffffu;
// The places are looked up, so that the lines of all equal things are drawn at once.
@vertex fn edge_vs(@builtin(vertex_index) i: u32, @location(3) who: u32) -> EdgeOut {
  let no = i / 6u; let k = u32(thing(who * 14u, 12u).y + 0.5) + no;
  let a = places[k]; let b = places[k + 1u]; let c = places[k + 2u]; let d = places[k + 3u];
  var side = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u);
  return edge(side[i % 6u], no, who, bitcast<vec3f>(a.xyz), a.w, bitcast<vec3f>(b.xyz), b.w, bitcast<vec3f>(c.xyz), c.w, bitcast<vec3f>(d.xyz), d.w);
}
// Old cards cannot, and take one thing after another.
@vertex fn edge_old_vs(@builtin(vertex_index) i: u32, @builtin(instance_index) no: u32, @location(0) p0: vec3f, @location(1) n0: u32, @location(2) p1: vec3f, @location(3) n1: u32, @location(4) p2: vec3f, @location(5) n2: u32, @location(6) p3: vec3f, @location(7) n3: u32) -> EdgeOut { return edge(i, no, one.x, p0, n0, p1, n1, p2, n2, p3, n3); }
fn edge(i: u32, no: u32, who: u32, p0: vec3f, n0: u32, p1: vec3f, n1: u32, p2: vec3f, n2: u32, p3: vec3f, n3: u32) -> EdgeOut {
  let id = n1 & NONE;
  if (id == NONE || id != (n2 & NONE) || ((n1 | n2) & BEYOND) != 0u) { return EdgeOut(vec4f(2.0, 2.0, 2.0, 1.0), vec4f(0.0), 0.0, 0.0, vec3f(0.0), who); }
  whose(who);
  let sharp = select(0.0, 1.0, (n1 & SHARP) != 0u); let k = it.at.w;
  let a0 = p1 + shift(k, no + 1u).yzw * it.bend.x; let b0 = p2 + shift(k, no + 2u).yzw * it.bend.x;
  let before = select(a0, p0 + shift(k, no).yzw * it.bend.x, (n0 & NONE) == id); let after = select(b0, p3 + shift(k, no + 3u).yzw * it.bend.x, (n3 & NONE) == id);
  let st = colour(it.at.y, id);
  let wa = it.m * vec4f(a0, 1.0); let wb = it.m * vec4f(b0, 1.0); let A = f.vp * wa; let B = f.vp * wb;
  var t = way(A, B); if (dot(t, t) < 0.5) { t = vec2f(1.0, 0.0); }
  let w = mix(it.edge.x * mix(it.edge.y, 1.0, sharp), it.edge.x * 2.3, st.a); let h = w * 0.5 + 1.0;
  let s = select(1.0, -1.0, (i & 1u) == 0u); let e = i > 1u; var P = select(A, B, e);
  let O = f.vp * (it.m * vec4f(select(before, after, vec3<bool>(e)), 1.0)); let q = select(way(O, A), way(B, O), e); let mid = t + q; let c = 0.5 * dot(mid, mid) / max(length(mid), 1e-6);
  let off = select(vec2f(-t.y, t.x) * s * h + t * select(-0.4, 0.4, e) * w, vec2f(-mid.y, mid.x) / max(length(mid) * c, 1e-6) * s * h, dot(q, q) > 0.5 && c > 0.5);
  P = vec4f(P.xy + off / (f.size.xy * 0.5) * P.w, P.z - (0.01 / f.depth.z + 0.75e-5) * (1.0 + st.a * 2.0) * P.w, P.w);
  return EdgeOut(P, vec4f(mix(it.ink.rgb, st.rgb, st.a), mix(it.ink.a * mix(0.34, 1.0, sharp), 1.0, st.a)), s * h, w, select(wa.xyz, wb.xyz, e), who);
}
@fragment fn edge_fs(v: EdgeOut) -> @location(0) vec4f {
  it.more = thing(v.who * 14u, 7u); it.edge = thing(v.who * 14u, 8u);
  if (it.more.z > 0.5 && dot(v.p, f.clip.xyz) > f.clip.w) { discard; }
  let a = v.c.a * it.edge.z * (1.0 - smoothstep(v.w * 0.5 - 0.55, v.w * 0.5 + 0.55, abs(v.d)));
  if (a < 0.004) { discard; }
  return vec4f(v.c.rgb * a, a);
}
@fragment fn hidden_fs(v: EdgeOut) -> @location(0) vec4f {
  it.more = thing(v.who * 14u, 7u); it.cap = thing(v.who * 14u, 10u);
  if (it.more.z > 0.5 && dot(v.p, f.clip.xyz) > f.clip.w) { discard; }
  let a = v.c.a * it.cap.w * (1.0 - smoothstep(v.w * 0.5 - 0.55, v.w * 0.5 + 0.55, abs(v.d)));
  if (a < 0.004) { discard; }
  return vec4f(v.c.rgb * a, a);
}

// ---- cut faces ----
@fragment fn skin_fs(v: MeshOut) { if (dot(v.p, f.clip.xyz) > f.clip.w) { discard; } }
@fragment fn wipe_fs() {} // only the stencil is written
struct CapOut { @builtin(position) at: vec4f, @location(0) uv: vec2f, @location(1) @interpolate(flat) who: u32 }
@vertex fn cap_vs(@builtin(vertex_index) i: u32, @location(3) who: u32) -> CapOut { let p = (vec2f(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0) * f.cap_o.w; return CapOut(f.vp * vec4f(f.cap_o.xyz + f.cap_u.xyz * p.x + f.cap_v.xyz * p.y, 1.0), p, who); }
@fragment fn cap_fs(v: CapOut) -> @location(0) vec4f {
  it.cap = thing(v.who * 14u, 10u); it.line = thing(v.who * 14u, 11u);
  let gap = it.line.w; let px = f.turn.w; let g = abs(gap) * px;
  // the lines keep their width in pixels from wherever the cut is looked at
  let t = (v.uv.x * sign(gap) + v.uv.y) * 0.70710678 / g; let d = (0.5 - abs(fract(t) - 0.5)) / max(fwidth(t) * 0.8, 1e-6);
  return vec4f(mix(it.cap.rgb, it.line.rgb, 1.0 - smoothstep(0.2, 1.2, d)), 1.0);
}

// ---- pictures that lie in space ----
struct SheetOut { @builtin(position) at: vec4f, @location(0) uv: vec2f, @location(1) a: f32 }
@vertex fn sheet_vs(@location(0) p: vec3f, @location(1) c: vec3f) -> SheetOut { return SheetOut(f.vp * vec4f(p, 1.0), c.xy, c.z); }
@fragment fn sheet_fs(v: SheetOut) -> @location(0) vec4f { let c = textureSample(pic, smooth_, v.uv); let a = c.a * v.a; return vec4f(c.rgb * a, a); }

// ---- loose coloured triangles ----
struct FreeOut { @builtin(position) at: vec4f, @location(0) c: vec4f }
@vertex fn free_vs(@location(0) p: vec3f, @location(1) c: vec4f) -> FreeOut { return FreeOut(f.vp * vec4f(p, 1.0), c); }
@fragment fn free_fs(v: FreeOut) -> @location(0) vec4f { return vec4f(v.c.rgb * v.c.a, v.c.a); }
