struct Pass {
    mode: vec4<f32>,
    first_values: vec4<f32>,
    second_values: vec4<f32>,
    tint: vec4<f32>,
    other_tint: vec4<f32>,
    place: vec4<f32>,
    turn: vec4<f32>,
    size: vec4<f32>,
};

@group(0) @binding(0) var<uniform> work: Pass;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(1) @binding(0) var source: texture_2d<f32>;
@group(1) @binding(1) var soft: texture_2d<f32>;

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn screen(@builtin(vertex_index) index: u32) -> Varying {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Varying;
    out.uv = uv;
    out.position = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    return out;
}

const LUMINANCE: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

fn to_linear(value: vec3<f32>) -> vec3<f32> {
    let low = value / 12.92;
    let high = pow((value + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, value <= vec3<f32>(0.04045));
}

fn to_signal(value: vec3<f32>) -> vec3<f32> {
    let color = clamp(value, vec3<f32>(0.0), vec3<f32>(1.0));
    let low = color * 12.92;
    let high = 1.055 * pow(color, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, color <= vec3<f32>(0.0031308));
}

fn to_open_signal(value: vec3<f32>) -> vec3<f32> {
    let color = abs(value);
    let high = 1.055 * pow(color, vec3<f32>(1.0 / 2.4)) - 0.055;
    return sign(value) * select(high, color * 12.92, color <= vec3<f32>(0.0031308));
}

fn plain(color: vec4<f32>) -> vec3<f32> {
    return color.rgb / max(color.a, 0.0001);
}

fn taken(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(source, smooth_sampler, uv, 0.0);
}

fn softened(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(soft, smooth_sampler, uv, 0.0);
}

fn scrambled(x: i32, y: i32, z: i32) -> f32 {
    var value = bitcast<u32>(x) * 1664525u + bitcast<u32>(y) * 22695477u + bitcast<u32>(z) * 1103515245u + 1013904223u;
    value = (value ^ (value >> 16u)) * 2246822519u;
    value = (value ^ (value >> 13u)) * 3266489917u;
    value = value ^ (value >> 16u);
    return f32(value & 0xffffffu) / 16777216.0;
}

fn torn(uv: vec2<f32>, amount: f32, moment: i32) -> vec2<f32> {
    let wide = i32(floor(uv.y * 9.0 + scrambled(moment, 5, 1)));
    let thin = i32(floor(uv.y * 47.0));
    var shift = 0.0;
    if (scrambled(wide, moment, 2) < 0.2 + 0.4 * amount) {
        shift += (scrambled(wide, moment, 3) - 0.5) * 0.3;
    }
    if (scrambled(thin, moment, 4) < 0.25 * amount) {
        shift += (scrambled(thin, moment, 5) - 0.5) * 0.16;
    }
    let split = (0.3 + scrambled(moment, 7, 6)) * 0.018;
    return vec2<f32>(shift, split) * amount;
}

@fragment
fn placed(in: Varying) -> @location(0) vec4<f32> {
    return taken(in.uv) * work.first_values.y;
}

fn soft_light(below: f32, above: f32) -> f32 {
    if (above <= 0.5) {
        return below - (1.0 - 2.0 * above) * below * (1.0 - below);
    }
    var lifted = sqrt(below);
    if (below <= 0.25) {
        lifted = ((16.0 * below - 12.0) * below + 4.0) * below;
    }
    return below + (2.0 * above - 1.0) * (lifted - below);
}

fn mixed(below: vec3<f32>, above: vec3<f32>) -> vec3<f32> {
    switch i32(work.first_values.x) {
        case 1: { return below * above; }
        case 2: { return below + above - below * above; }
        case 3: {
            let dark = 2.0 * below * above;
            let light = 1.0 - 2.0 * (1.0 - below) * (1.0 - above);
            return select(light, dark, below <= vec3<f32>(0.5));
        }
        case 4: {
            return vec3<f32>(
                soft_light(below.r, above.r),
                soft_light(below.g, above.g),
                soft_light(below.b, above.b),
            );
        }
        case 5: { return min(below + above, vec3<f32>(1.0)); }
        case 6: { return min(below, above); }
        case 7: { return max(below, above); }
        case 8: { return abs(below - above); }
        default: { return above; }
    }
}

fn mixed_light(below: vec3<f32>, above: vec3<f32>) -> vec3<f32> {
    if (!HDR) {
        return to_linear(mixed(to_signal(below), to_signal(above)));
    }
    let low = to_open_signal(below);
    let high = to_open_signal(above);
    let low_white = clamp(low, vec3<f32>(0.0), vec3<f32>(1.0));
    let high_white = clamp(high, vec3<f32>(0.0), vec3<f32>(1.0));
    var both: vec3<f32>;
    switch i32(work.first_values.x) {
        case 1: { both = low * high; }
        case 2: { both = low + high - low_white * high_white; }
        case 3, 4: { both = mixed(low_white, high_white) + low - low_white; }
        case 5: { both = low + high; }
        default: { both = mixed(low, high); }
    }
    return visible(sign(both) * to_linear(abs(both)));
}

@fragment
fn blended(in: Varying) -> @location(0) vec4<f32> {
    let above = taken(in.uv) * work.first_values.y;
    let below = softened(in.uv);
    let both = mixed_light(plain(below), plain(above));
    let color = above.rgb * (1.0 - below.a) + below.rgb * (1.0 - above.a) + both * above.a * below.a;
    return vec4<f32>(color, above.a + below.a * (1.0 - above.a));
}
