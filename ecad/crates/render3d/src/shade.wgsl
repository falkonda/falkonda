// Light, and the surfaces it falls on.

@group(0) @binding(1) var shadows: texture_depth_2d_array;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;

fn seen_by(i: u32, p: vec3<f32>) -> f32 {
    let at = (frame.lights[i].place * vec4(p, 1.0)).xyz;
    if any(abs(at.xy) > vec2(1.0)) || at.z > 1.0 {
        return 1.0;
    }
    let uv = vec2(at.x * 0.5 + 0.5, 0.5 - at.y * 0.5);
    return textureSampleCompareLevel(shadows, shadow_sampler, uv, i, at.z);
}

// What shines from far away: a bright ceiling and floor, a dark horizon and two soft boxes.
fn surroundings(way: vec3<f32>, rough: f32) -> vec3<f32> {
    let up = vec3(way.xy, abs(way.z));
    let soft = 0.06 + rough * 0.9;
    let sky = mix(0.10, 0.62, smoothstep(-0.05 - soft, 0.75 + soft, up.z));
    // A room is not the same all around: walls and windows. Only what is smooth shows it.
    let around = sin(way.x * 5.0 + 1.0) * cos(way.y * 4.0 - 0.6);
    let walls = 1.0 + 0.45 * around * (1.0 - smoothstep(0.1, 0.5, rough));
    let key = dot(up, normalize(vec3(-0.45, 0.55, 0.75)));
    let fill = dot(up, normalize(vec3(0.75, -0.25, 0.55)));
    let wide = 0.10 + rough * 0.6;
    let boxes = 2.1 / (1.0 + rough * 5.0) * smoothstep(1.0 - wide - 0.10, 1.0 - 0.06, key)
        + 1.0 / (1.0 + rough * 4.0) * smoothstep(1.0 - wide, 1.0 - 0.05, fill);
    return vec3(sky * walls) * vec3(0.96, 0.99, 1.05) + vec3(1.0, 0.98, 0.94) * boxes;
}

struct Surface {
    color: vec3<f32>,
    metal: f32,
    rough: f32,
}

// The light of the lamps on the board. It is weak, so that what is far from them stays as it is.
fn lamplight(p: vec3<f32>, n: vec3<f32>, r: vec3<f32>, s: Surface) -> vec3<f32> {
    var sum = vec3(0.0);
    for (var i = 0u; i < 32u; i++) {
        let lamp = frame.lamps[i];
        if lamp.at.w == 0.0 {
            break;
        }
        let way = lamp.at.xyz - p;
        // Nothing gets through the board.
        if (p.z + frame.half * lamp.color.w) * lamp.color.w < 0.0 {
            continue;
        }
        let far = dot(way, way);
        let l = way / sqrt(far);
        let falls = max(dot(n, l), 0.0);
        let shines = pow(max(dot(r, l), 0.0), mix(24.0, 3.0, s.rough)) * mix(0.5, 0.05, s.rough);
        sum += lamp.color.rgb / (far + 3.0) * (falls * (s.color * (1.0 - s.metal) + 0.012) + shines * mix(vec3(0.35), s.color, s.metal));
    }
    return sum;
}

// Light that comes to the eye from a point.
fn shade(p: vec3<f32>, flat_normal: vec3<f32>, n: vec3<f32>, s: Surface) -> vec3<f32> {
    let v = normalize(frame.eye - p);
    let r = reflect(-v, n);
    let start = p + flat_normal * frame.grain * 1.5;
    var light = 0.0;
    var open = 0.02;
    var all = 0.02;
    for (var i = 0u; i < 16u; i++) {
        let l = frame.lights[i].towards;
        let falls = dot(n, l);
        let shines = pow(max(dot(r, l), 0.0), 3.0);
        if dot(flat_normal, l) <= 0.0 {
            continue;
        }
        let seen = seen_by(i, start);
        light += frame.lights[i].power * max(falls, 0.0) * seen;
        open += shines * seen;
        all += shines;
    }
    let toward = clamp(dot(n, v), 0.0, 1.0);
    let base = mix(vec3(0.04), s.color, s.metal);
    // How much a rough surface reflects in all, after Karis.
    let c0 = vec4(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4(1.0, 0.0425, 1.04, -0.04);
    let k = s.rough * c0 + c1;
    let a = min(k.x * k.x, exp2(-9.28 * toward)) * k.x + k.y;
    let part = vec2(-1.04, 1.04) * a + k.zw;
    // The room is there to show metal. On everything else so much of it would look like fog.
    let mirror = surroundings(r, s.rough) * (base * part.x + part.y) * mix(0.25, 1.0, open / all)
        * mix(0.5, 1.0, s.metal);
    return s.color * (1.0 - s.metal) * (light * 0.92 + 0.07) + mirror + lamplight(p, n, r, s);
}

// To the colours of a screen. Bright light loses its colour slowly instead of being cut off.
fn develop(light: vec3<f32>) -> vec3<f32> {
    let x = light * 1.12;
    let y = select(x, 0.76 + 0.24 * (1.0 - exp(-(x - 0.76) / 0.24)), x > vec3(0.76));
    let low = y * 12.92;
    let high = 1.055 * pow(max(y, vec3(0.0)), vec3(1.0 / 2.4)) - 0.055;
    return select(high, low, y < vec3(0.0031308));
}

fn background(at: vec2<f32>) -> vec3<f32> {
    let uv = at / frame.size;
    let away = length((uv - vec2(0.5, 0.42)) * vec2(1.0, 0.85)) * 1.25;
    // A little noise, against bands.
    let noise = fract(52.9829189 * fract(dot(floor(at), vec2(0.06711056, 0.00583715)))) - 0.5;
    return mix(frame.high.rgb, frame.low.rgb, smoothstep(0.0, 1.0, away)) + noise / 255.0;
}

// A colour that stands for a number. Light and shadow still show the shape, but only so much that the
// colour can be read.
fn tell(light: vec3<f32>, color: vec3<f32>, part: f32) -> vec3<f32> {
    let bright = dot(light, vec3(0.2126, 0.7152, 0.0722)) / max(dot(color, vec3(0.2126, 0.7152, 0.0722)), 1e-3);
    return mix(light, color * clamp(0.55 + 0.34 * bright, 0.4, 0.95), part);
}
