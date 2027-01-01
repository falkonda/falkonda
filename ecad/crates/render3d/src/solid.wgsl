// Parts, and the walls of the board.

struct Solid {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    // Roughness, and how much of a metal it is.
    @location(3) finish: vec2<f32>,
    // How strongly it is lit up as chosen or pointed at.
    @location(4) @interpolate(flat) glow: f32,
    @location(5) @interpolate(flat) tint: vec4<f32>,
}

@vertex
fn vertex(
    @location(0) at: vec3<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) x: vec4<f32>,
    @location(4) y: vec4<f32>,
    @location(5) z: vec4<f32>,
    // Opacity and glow.
    @location(6) look: vec2<f32>,
    @location(7) tint: vec4<f32>,
) -> Solid {
    let p = vec4(at, 1.0);
    let world = vec3(dot(x, p), dot(y, p), dot(z, p));
    var out: Solid;
    out.at = world;
    out.clip = frame.clip * vec4(world, 1.0);
    // Stays at right angles to the surface, also if that is stretched.
    let n = normal.xyz;
    out.normal = vec3(
        dot(cross(y.xyz, z.xyz), n),
        dot(cross(z.xyz, x.xyz), n),
        dot(cross(x.xyz, y.xyz), n),
    );
    out.color = vec4(pow(color.rgb, vec3(2.2)), color.a * look.x);
    out.finish = vec2(abs(normal.w), select(0.0, 1.0, normal.w < 0.0));
    out.glow = look.y;
    out.tint = tint;
    return out;
}

// Noise between 0 and 1 that is the same at the same place, one number for each direction.
fn chance(p: vec3<f32>) -> vec3<f32> {
    var q = fract(p * vec3(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.xxy + q.yxx) * q.zyx);
}

fn cloud(p: vec3<f32>) -> vec3<f32> {
    let cell = floor(p);
    let t = smoothstep(vec3(0.0), vec3(1.0), p - cell);
    let near = mix(
        mix(chance(cell), chance(cell + vec3(1.0, 0.0, 0.0)), t.x),
        mix(chance(cell + vec3(0.0, 1.0, 0.0)), chance(cell + vec3(1.0, 1.0, 0.0)), t.x), t.y);
    let far = mix(
        mix(chance(cell + vec3(0.0, 0.0, 1.0)), chance(cell + vec3(1.0, 0.0, 1.0)), t.x),
        mix(chance(cell + vec3(0.0, 1.0, 1.0)), chance(cell + vec3(1.0, 1.0, 1.0)), t.x), t.y);
    return mix(near, far, t.z);
}

// How rough things are up close: moulded plastic has grains, tin on metal has fine crystals. Grains
// that are smaller than a pixel are left out, or they would flicker.
fn grains(at: vec3<f32>, rough: f32, metal: f32) -> vec3<f32> {
    let pixel = max(length(fwidth(at)), 1e-6);
    var sum = vec3(0.0);
    for (var i = 0u; i < 3u; i++) {
        let size = 0.09 / f32(1u << i);
        let seen = clamp(1.6 - 2.4 * pixel / size, 0.0, 1.0);
        sum += (cloud(at / size + 300.0) - 0.5) * seen * (0.6 + 0.2 * f32(i));
    }
    return sum * mix(smoothstep(0.55, 0.85, rough), 0.20 * smoothstep(0.33, 0.45, rough), metal);
}

// Smooth sheet metal is never quite flat, and has fine lines from the rolls it went through.
fn rolled(at: vec3<f32>, rough: f32) -> vec3<f32> {
    let pixel = max(length(fwidth(at)), 1e-6);
    let wave = cloud(at * vec3(0.55, 0.9, 0.9) + 70.0) - 0.5;
    let lines = (cloud(at * vec3(2.0, 28.0, 28.0) + 150.0) - 0.5) * clamp(1.6 - 2.4 * pixel * 28.0, 0.0, 1.0);
    return (wave * 0.05 + lines * 0.06) * (1.0 - smoothstep(0.28, 0.36, rough));
}

@fragment
fn fragment(in: Solid) -> @location(0) vec4<f32> {
    let v = normalize(frame.eye - in.at);
    var flat_normal = normalize(cross(dpdx(in.at), dpdy(in.at)));
    flat_normal *= sign(dot(flat_normal, v) + 1e-9);
    var n = normalize(in.normal);
    // Files do not always say right which side is outside.
    n *= sign(dot(n, flat_normal) + 1e-9);
    let grain = grains(in.at, in.finish.x, in.finish.y);
    n = normalize(n + rolled(in.at, in.finish.x) * in.finish.y);
    n = normalize(n + grain * 0.42);
    let own = mix(in.color.rgb * (1.0 + 0.22 * grain.x), in.tint.rgb, in.tint.a);
    let s = Surface(own, in.finish.y * (1.0 - in.tint.a), mix(in.finish.x, 0.7, in.tint.a));
    var light = tell(shade(in.at, flat_normal, n, s), in.tint.rgb, in.tint.a);
    let rim = pow(1.0 - clamp(dot(n, v), 0.0, 1.0), 2.0);
    light = mix(light, frame.accent.rgb, in.glow * (0.32 + 0.6 * rim));
    // Clear things still reflect.
    let bright = max(light.r, max(light.g, light.b)) - max(in.color.r, max(in.color.g, in.color.b));
    let a = clamp(in.color.a + (1.0 - in.color.a) * clamp(bright * 0.6 + rim * 0.35, 0.0, 0.8), 0.0, 1.0);
    return vec4(develop(light) * a, a);
}

// Boxes in place of parts without a model.
@fragment
fn room_fragment(in: Solid) -> @location(0) vec4<f32> {
    let v = normalize(frame.eye - in.at);
    let n = normalize(in.normal);
    let color = mix(mix(in.color.rgb, in.tint.rgb, in.tint.a), frame.accent.rgb, in.glow);
    let a = mix(mix(in.color.a, 0.75, in.tint.a), 1.0, 0.5 * pow(1.0 - abs(dot(n, v)), 3.0));
    return vec4(develop(color * (0.55 + 0.45 * abs(n.z))) * a, a);
}
