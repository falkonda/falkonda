// The stage of the window (crates/app-draw/src/stage.wgsl) for browsers: the same lamps, the same lines, the same shadow.
// What differs: many equal parts are drawn at once, and pictures begin at the bottom here. `#part` begins a piece that a program can ask for.
#part head
#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
uniform vec4 f[27];
#define VP mat4(f[0], f[1], f[2], f[3])
#define FLAT_VP mat4(f[4], f[5], f[6], f[7])
#define EYE f[8]
#define TURN f[9]
#define SIZE f[10]
#define DEPTH f[11]
#define CLIP f[12]
#define INK f[13]
#define MID f[14]
#define RIM f[15]
#define SHADE f[16]
#define BOX f[17]
#define LOW f[18]
#define HALF f[19]
#define RIGHT f[20]
#define UP f[21]
#define VIEW f[22]
#define CAP f[23]
#define CAP_LINE f[24]
#define MARK f[25]
#define MORE f[26]
// MORE: dark corners on, width of lines, smallest angle of hatching, nothing
vec4 spot(vec4 p) { return vec4(p.xy, 2.0 * p.z - p.w, p.w); }
float away(float z) { return DEPTH.x * DEPTH.y / (DEPTH.y - z * (DEPTH.y - DEPTH.x)); }
#part light
vec3 turn(vec3 d) { return vec3(TURN.x * d.x + TURN.y * d.y, -TURN.y * d.x + TURN.x * d.y, d.z); }
float lamp(vec3 d, vec3 l, vec3 u, vec2 s, float k) {
  float c = dot(d, l);
  if (c <= 0.02) return 0.0;
  vec3 v = cross(l, u);
  vec2 p = vec2(dot(d, u), dot(d, v)) / c;
  vec2 e0 = s + k, e1 = s - k * 0.9;
  vec2 t = clamp((abs(p) - e0) / (e1 - e0), 0.0, 1.0);
  vec2 q = t * t * (3.0 - 2.0 * t);
  return q.x * q.y * smoothstep(0.02, 0.25, c);
}
vec3 studio(vec3 w, float r) {
  vec3 d = turn(w); float k = 0.05 + r * 1.15; float g = 1.0 / (1.0 + r * 1.5);
  vec3 c = mix(vec3(0.30, 0.305, 0.315), vec3(0.80, 0.815, 0.84), smoothstep(-0.75 - r * 0.4, 0.85 + r * 0.3, d.z));
  c += vec3(1.35, 1.34, 1.31) * lamp(d, normalize(vec3(0.25, -0.35, 1.0)), normalize(vec3(0.0, 1.0, 0.35)), vec2(0.95, 0.55), k) * g;
  c += vec3(1.05, 1.06, 1.10) * lamp(d, normalize(vec3(0.75, -1.0, 0.35)), normalize(vec3(1.0, 0.75, 0.0)), vec2(0.5, 0.85), k) * g;
  c += vec3(0.70, 0.72, 0.76) * lamp(d, normalize(vec3(0.35, 1.0, 0.18)), normalize(vec3(1.0, -0.35, 0.0)), vec2(0.18, 1.1), k) * g;
  c -= vec3(0.30) * lamp(d, normalize(vec3(1.0, 0.15, -0.1)), vec3(0.0, 1.0, 0.0), vec2(0.35, 0.5), k) * g * (1.0 - r);
  return max(c, vec3(0.0)) * mix(1.0, 0.86, TURN.z);
}
vec3 soft(vec3 n) {
  vec3 d = turn(n);
  float key = max(dot(d, normalize(vec3(0.42, -0.62, 0.95))), 0.0), side = max(dot(d, normalize(vec3(0.35, 1.0, 0.15))), 0.0);
  return (mix(vec3(0.36, 0.365, 0.38), vec3(0.60, 0.61, 0.625), d.z * 0.5 + 0.5) + vec3(0.50, 0.495, 0.48) * key + vec3(0.13, 0.135, 0.145) * side) * mix(1.0, 0.84, TURN.z);
}
vec3 film(vec3 q) { vec3 c = max(q, vec3(0.0)); return pow(c * (1.0 + c * 0.22) / (1.0 + c * 0.52), vec3(1.0 / 2.2)); }
vec3 lin(vec3 c) { return pow(max(c, vec3(0.0)), vec3(2.2)); }
#part mesh_vs
layout(location = 0) in vec3 p;
layout(location = 1) in vec2 n;
layout(location = 2) in uint own;
layout(location = 3) in vec4 m0;
layout(location = 4) in vec4 m1;
layout(location = 5) in vec4 m2;
layout(location = 6) in vec4 how; // its look, how much of it shows, how strongly it is marked, cut or not
uniform sampler2D looks;
out vec3 P; out vec3 N; flat out vec4 C; flat out vec4 K;
vec3 unfolded(vec2 q) { float z = 1.0 - abs(q.x) - abs(q.y); float t = max(-z, 0.0); return vec3(q.x - (q.x >= 0.0 ? t : -t), q.y - (q.y >= 0.0 ? t : -t), z); }
void main() {
  vec4 a = vec4(p, 1.0);
  P = vec3(dot(m0, a), dot(m1, a), dot(m2, a));
  vec3 d = unfolded(n);
  N = normalize(vec3(dot(m0.xyz, d), dot(m1.xyz, d), dot(m2.xyz, d)));
  int k = own == 0u ? int(how.x) : int(own) - 1;
  ivec2 at = ivec2(k % 1024, k / 1024 * 2);
  C = texelFetch(looks, at, 0);
  vec4 q = texelFetch(looks, at + ivec2(0, 1), 0);
  K = vec4(q.x, how.y, how.z, how.w);
#ifdef LOW_DOWN
  gl_Position = spot(FLAT_VP * vec4(P, 1.0));
#else
  gl_Position = spot(VP * vec4(P, 1.0));
#endif
}
#part mesh_fs
in vec3 P; in vec3 N; flat in vec4 C; flat in vec4 K;
uniform sampler2D dark; uniform sampler2D deep;
out vec4 o;
float corners_dark() {
  if (MORE.x < 0.5) return 1.0;
  vec2 uv = gl_FragCoord.xy / SIZE.xy; float z = away(gl_FragCoord.z); vec2 px = 2.0 / SIZE.xy;
  float s = 0.0, w = 0.0;
  for (int i = 0; i < 5; i++) {
    vec2 k2 = i == 0 ? vec2(0.0) : i == 1 ? vec2(0.75, 0.25) : i == 2 ? vec2(-0.75, -0.25) : i == 3 ? vec2(-0.25, 0.75) : vec2(0.25, -0.75);
    vec2 q = clamp(uv + px * k2, vec2(0.0), vec2(1.0));
    float d = away(texelFetch(deep, ivec2(min(q * SIZE.zw, SIZE.zw - 1.0)), 0).r);
    float k = 1.0 / (1e-3 + abs(d - z) / DEPTH.z * 60.0);
    s += textureLod(dark, q, 0.0).r * k; w += k;
  }
  return s / w;
}
void main() {
  if (K.w > 0.5 && dot(P, CLIP.xyz) > CLIP.w) discard;
  vec3 V = normalize(EYE.xyz - P), n = normalize(N);
  bool back = !gl_FrontFacing;
  if (back) n = -n;
  if (dot(n, V) < 0.0) n = normalize(n - 1.02 * dot(n, V) * V);
  vec3 base = lin(C.rgb); float metal = C.a, rough = K.x;
  base = mix(base, lin(MARK.rgb), K.z * 0.80); metal *= 1.0 - K.z * 0.75;
  float nv = max(dot(n, V), 0.0), A = corners_dark(), a2 = mix(1.0, A, 0.95);
  vec3 F0 = mix(vec3(0.045), base, metal);
  vec3 fr = F0 + (max(vec3(1.0 - rough), F0) - F0) * pow(1.0 - nv, 5.0);
  vec3 c = base * (1.0 - metal * 0.72) * soft(n) * a2 + fr * studio(reflect(-V, n), rough) * mix(1.0, A, 0.8);
  c += lin(MARK.rgb) * K.z * 0.10;
  float al = K.y;
#ifdef GLASS
  al = mix(0.10, 0.55, pow(1.0 - nv, 2.2)) * K.y; c *= 1.05; if (K.z > 0.0) al = mix(al, 0.8, K.z);
#else
  if (back) c *= 0.72;
#endif
  o = vec4(film(c), 1.0) * al;
}
#part deep_fs
in vec3 P; in vec3 N; flat in vec4 C; flat in vec4 K;
out vec4 o;
void main() {
  if (K.w > 0.5 && dot(P, CLIP.xyz) > CLIP.w) discard;
  vec3 n = normalize(N);
  n = vec3(dot(n, RIGHT.xyz), dot(n, UP.xyz), dot(n, VIEW.xyz));
  if (n.z < 0.0) n = -n;
  o = vec4(n * 0.5 + 0.5, 1.0);
}
#part low_fs
in vec3 P; in vec3 N; flat in vec4 C; flat in vec4 K;
out vec4 o;
void main() {
  if (K.w > 0.5 && dot(P, CLIP.xyz) > CLIP.w) discard;
  float h = max(0.0, P.z - LOW.x);
  o = vec4(exp(-h / LOW.y), exp(-h / LOW.z), 0.0, 1.0);
}
#part full_vs
out vec2 uv;
void main() { vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2)); uv = p; gl_Position = vec4(p * 2.0 - 1.0, 1.0, 1.0); }
#part dark_fs
in vec2 uv; uniform sampler2D deep; uniform sampler2D normals; out vec4 o;
vec3 place(vec2 q, float z) { float d = away(z); return vec3((q.x / SIZE.z * 2.0 - 1.0) * HALF.x * d, (q.y / SIZE.w * 2.0 - 1.0) * HALF.y * d, -d); }
void main() {
  vec2 at = gl_FragCoord.xy; float z = texelFetch(deep, ivec2(at), 0).r;
  if (z >= 1.0) { o = vec4(1.0); return; }
  vec3 p = place(at, z), n = normalize(texelFetch(normals, ivec2(at), 0).xyz * 2.0 - 1.0); float R = DEPTH.w;
  float reach = min(R / (HALF.y * -p.z) * 0.5, 0.16) * SIZE.w;
  float ph = fract(52.9829189 * fract(dot(at, vec2(0.06711056, 0.00583715)))) * 6.2831853;
  float s = 0.0;
  for (int i = 0; i < 14; i++) {
    float k = (float(i) + 0.5) / 14.0, a = ph + float(i) * 2.3999632;
    vec2 q = at + vec2(cos(a), sin(a)) * reach * k;
    if (q.x < 0.0 || q.y < 0.0 || q.x >= SIZE.z || q.y >= SIZE.w) continue;
    float zz = texelFetch(deep, ivec2(q), 0).r;
    if (zz >= 1.0) continue;
    vec3 d = place(q, zz) - p; float d2 = dot(d, d);
    s += max(0.0, dot(d, n) - R * 0.012) / (d2 + R * R * 0.004) * R * max(0.0, 1.0 - d2 / (R * R)) * mix(0.6, 1.0, k);
  }
  o = vec4(vec3(clamp(1.0 - s * 2.3 / 14.0, 0.0, 1.0)), 1.0);
}
#part blur_fs
in vec2 uv; uniform sampler2D deep; uniform sampler2D pic; uniform vec4 way; out vec4 o;
void main() {
  float z = away(texelFetch(deep, ivec2(gl_FragCoord.xy), 0).r), s = 0.0, w = 0.0;
  for (int i = -3; i <= 3; i++) {
    vec2 q = clamp(gl_FragCoord.xy + way.xy * float(i), vec2(0.0), SIZE.zw - 1.0);
    float d = away(texelFetch(deep, ivec2(q), 0).r);
    float k = exp(-float(i * i) * 0.14) / (1.0 + abs(d - z) / DEPTH.z * 90.0);
    s += texelFetch(pic, ivec2(q), 0).r * k; w += k;
  }
  o = vec4(vec3(s / w), 1.0);
}
#part spread_fs
in vec2 uv; uniform sampler2D pic; uniform vec4 way; out vec4 o;
void main() {
  vec2 s = vec2(0.0); float w = 0.0;
  for (int i = -9; i <= 9; i++) { float k = exp(-float(i * i) / 32.0); s += vec2(textureLod(pic, uv + way.xy * float(i) * 0.45, 0.0).r, textureLod(pic, uv + way.xy * float(i) * 1.7, 0.0).g) * k; w += k; }
  o = vec4(s / w, 0.0, 1.0);
}
#part back_fs
in vec2 uv; out vec4 o;
void main() {
  vec2 p = uv - vec2(0.5, 0.56);
  p.x *= SIZE.x / SIZE.y * 0.62;
  vec3 c = mix(MID.rgb, RIM.rgb, smoothstep(0.02, 0.98, length(p) * 1.18));
  float n = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453);
  o = vec4(c + (n - 0.5) / 255.0, 1.0);
}
#part floor_vs
out vec2 uv;
void main() { vec2 p = vec2(float(gl_VertexID & 1), float(gl_VertexID >> 1)); uv = p; gl_Position = spot(VP * vec4(mix(BOX.xy, BOX.zw, p), LOW.x, 1.0)); }
#part floor_fs
in vec2 uv; uniform sampler2D pic; out vec4 o;
void main() {
  vec2 s = texture(pic, uv).rg;
  vec2 e = smoothstep(vec2(0.0), vec2(0.12), uv) * (1.0 - smoothstep(vec2(0.88), vec2(1.0), uv));
  float a = (1.0 - (1.0 - s.r * 0.55) * (1.0 - s.g * 0.55)) * SHADE.a * LOW.w * e.x * e.y;
  o = vec4(SHADE.rgb * a, a);
}
#part edge_vs
layout(location = 0) in vec3 p0; layout(location = 1) in uint n0;
layout(location = 2) in vec3 p1; layout(location = 3) in uint n1;
layout(location = 4) in vec3 p2; layout(location = 5) in uint n2;
layout(location = 6) in vec3 p3; layout(location = 7) in uint n3;
uniform vec4 it[4]; // its place, then: how much shows, cut or not, which line is marked, whether all are
out vec4 C; out float D; flat out float W; out vec3 P;
vec2 way(vec4 a, vec4 b) { vec2 d = (b.xy / b.w - a.xy / a.w) * SIZE.xy * 0.5; float l = length(d); return l > 1e-4 ? d / max(l, 1e-6) : vec2(0.0); }
vec4 world(vec3 p) { vec4 a = vec4(p, 1.0); return vec4(dot(it[0], a), dot(it[1], a), dot(it[2], a), 1.0); }
void main() {
  const uint SHARP = 0x80000000u, BEYOND = 0x40000000u, NONE = 0x3fffffffu;
  uint id = n1 & NONE;
  C = vec4(0.0); D = 0.0; W = 0.0; P = vec3(0.0);
  if (id == NONE || id != (n2 & NONE) || ((n1 | n2) & BEYOND) != 0u) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); return; }
  float sharp = (n1 & SHARP) != 0u ? 1.0 : 0.0, st = it[3].w > 0.5 || int(it[3].z) == int(id) ? 1.0 : 0.0;
  vec3 before = (n0 & NONE) == id ? p0 : p1, after = (n3 & NONE) == id ? p3 : p2;
  vec4 wa = world(p1), wb = world(p2), A = VP * wa, B = VP * wb;
  vec2 t = way(A, B); if (dot(t, t) < 0.5) t = vec2(1.0, 0.0);
  float w = mix(MORE.y * mix(0.8, 1.0, sharp), MORE.y * 2.3, st), h = w * 0.5 + 1.0;
  float s = (gl_VertexID & 1) == 0 ? -1.0 : 1.0; bool e = gl_VertexID > 1; vec4 Q = e ? B : A;
  vec4 O = VP * world(e ? after : before); vec2 q = e ? way(B, O) : way(O, A), mid = t + q; float c = 0.5 * dot(mid, mid) / max(length(mid), 1e-6);
  vec2 off = dot(q, q) > 0.5 && c > 0.5 ? vec2(-mid.y, mid.x) / max(length(mid) * c, 1e-6) * s * h : vec2(-t.y, t.x) * s * h + t * (e ? 0.4 : -0.4) * w;
  gl_Position = spot(vec4(Q.xy + off / (SIZE.xy * 0.5) * Q.w, Q.z - (0.01 / DEPTH.z + 0.75e-5) * (1.0 + st * 2.0) * Q.w, Q.w));
  C = vec4(mix(INK.rgb, MARK.rgb, st), mix(INK.a * mix(0.34, 1.0, sharp), 1.0, st) * it[3].x); D = s * h; W = w; P = e ? wb.xyz : wa.xyz;
}
#part edge_fs
in vec4 C; in float D; flat in float W; in vec3 P; uniform vec4 it[4]; out vec4 o;
void main() {
  if (it[3].y > 0.5 && dot(P, CLIP.xyz) > CLIP.w) discard;
  float a = C.a * (1.0 - smoothstep(W * 0.5 - 0.55, W * 0.5 + 0.55, abs(D)));
  if (a < 0.004) discard;
  o = vec4(C.rgb * a, a);
}
#part cap_vs
layout(location = 0) in vec3 p; layout(location = 1) in vec3 q;
out vec2 uv; flat out float gap;
void main() { uv = q.xy; gap = q.z; gl_Position = spot(VP * vec4(p, 1.0)); }
#part cap_fs
in vec2 uv; flat in float gap; out vec4 o;
void main() {
  float g = abs(gap) * TURN.w;
  float t = (uv.x * sign(gap) + uv.y) * 0.70710678 / g, d = (0.5 - abs(fract(t) - 0.5)) / max(fwidth(t) * 0.8, 1e-6);
  vec3 c = mix(CAP.rgb, CAP_LINE.rgb, 1.0 - smoothstep(0.2, 1.2, d));
  o = vec4(gap > 100.0 ? MARK.rgb : c, 1.0);
}
#part end
