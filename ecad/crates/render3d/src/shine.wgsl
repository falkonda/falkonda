// Lamps that are lit, and the pictures of displays.

@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;

struct Shown {
    @builtin(position) clip: vec4<f32>,
    @location(0) on: vec2<f32>,
    @location(1) color: vec4<f32>,
}

@vertex
fn vertex(@location(0) at: vec3<f32>, @location(1) on: vec2<f32>, @location(2) color: vec4<f32>, @location(3) halo: f32) -> Shown {
    var out: Shown;
    out.clip = frame.clip * vec4(at, 1.0);
    if halo > 0.0 {
        // It always looks at the eye, and stands before what is beside the lamp. None shines through the board.
        let v = normalize(frame.eye - at);
        let right = normalize(cross(select(vec3(0.0, 0.0, 1.0), vec3(0.0, 1.0, 0.0), abs(v.z) > 0.99), v));
        let corner = right * (on.x * 2.0 - 1.0) + cross(v, right) * (1.0 - on.y * 2.0);
        let near = at + (corner + v) * halo;
        out.clip = select(vec4(0.0, 0.0, 0.0, 1.0), frame.clip * vec4(near, 1.0), at.z * frame.side > 0.0);
    }
    out.on = on;
    out.color = color;
    return out;
}

@fragment
fn fragment(in: Shown) -> @location(0) vec4<f32> {
    return textureSampleLevel(picture, picture_sampler, in.on, 0.0) * in.color;
}
