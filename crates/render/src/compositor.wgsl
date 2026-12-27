struct Layer {
    origin: vec2<f32>,
    axis_x: vec2<f32>,
    axis_y: vec2<f32>,
    uv_origin: vec2<f32>,
    uv_x: vec2<f32>,
    uv_y: vec2<f32>,
    grade: vec4<f32>,
    red_weight: f32,
    blue_weight: f32,
    transfer: f32,
    full_range: f32,
    opacity: f32,
    wide_gamut: f32,
    padding: vec2<f32>,
    tone: vec4<f32>,
    key: vec4<f32>,
    shadow_tint: vec4<f32>,
    midtone_tint: vec4<f32>,
    highlight_tint: vec4<f32>,
    curve: vec4<f32>,
    shape: vec4<f32>,
    mask_place: vec4<f32>,
    mask_look: vec4<f32>,
};

@group(0) @binding(0) var<uniform> layer: Layer;
@group(0) @binding(1) var linear_sampler: sampler;
@group(1) @binding(0) var first: texture_2d<f32>;
@group(1) @binding(1) var second: texture_2d<f32>;
@group(1) @binding(2) var third: texture_2d<f32>;
@group(1) @binding(3) var transparency: texture_2d<f32>;
@group(0) @binding(2) var cube: texture_3d<f32>;

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) shown: vec2<f32>,
};

@vertex
fn quad(@builtin(vertex_index) index: u32) -> Varying {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    var out: Varying;
    out.position = vec4<f32>(layer.origin + layer.axis_x * corner.x + layer.axis_y * corner.y, 0.0, 1.0);
    out.uv = layer.uv_origin + layer.uv_x * corner.x + layer.uv_y * corner.y;
    out.shown = corner;
    return out;
}

fn srgb_to_linear(value: vec3<f32>) -> vec3<f32> {
    let low = value / 12.92;
    let high = pow((value + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, value <= vec3<f32>(0.04045));
}

fn linear_to_srgb(value: vec3<f32>) -> vec3<f32> {
    let low = value * 12.92;
    let high = 1.055 * pow(value, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, value <= vec3<f32>(0.0031308));
}

fn hlg_to_display(value: vec3<f32>) -> vec3<f32> {
    let low = value * value / 3.0;
    let high = (exp((value - 0.55991073) / 0.17883277) + 0.28466892) / 12.0;
    let scene = select(high, low, value <= vec3<f32>(0.5));
    let luminance = max(dot(scene, vec3<f32>(0.2627, 0.6780, 0.0593)), 0.00001);
    return scene * pow(luminance, 0.2) * (1000.0 / 203.0);
}

fn pq_to_display(value: vec3<f32>) -> vec3<f32> {
    let power = pow(value, vec3<f32>(1.0 / 78.84375));
    let ratio = max(power - 0.8359375, vec3<f32>(0.0)) / (18.8515625 - 18.6875 * power);
    return pow(ratio, vec3<f32>(1.0 / 0.1593017578125)) * (10000.0 / 203.0);
}

fn power_of_ten(value: vec3<f32>) -> vec3<f32> {
    return exp2(value * 3.321928094887362);
}

fn from_s_log3(code: vec3<f32>) -> vec3<f32> {
    let high = power_of_ten((code * 1023.0 - 420.0) / 261.5) * 0.19 - 0.01;
    let low = (code * 1023.0 - 95.0) * 0.01125 / (171.2102946929 - 95.0);
    return select(low, high, code >= vec3<f32>(171.2102946929 / 1023.0));
}

fn from_c_log3(code: vec3<f32>) -> vec3<f32> {
    let low = -(power_of_ten((0.12783901 - code) / 0.36726845) - 1.0) / 14.98325;
    let middle = (code - 0.12512219) / 1.9754798;
    let high = (power_of_ten((code - 0.12240537) / 0.36726845) - 1.0) / 14.98325;
    let lower = select(middle, low, code < vec3<f32>(0.097465473));
    return select(lower, high, code > vec3<f32>(0.15277891)) * 0.9;
}

fn from_v_log(code: vec3<f32>) -> vec3<f32> {
    let low = (code - 0.125) / 5.6;
    let high = power_of_ten((code - 0.598206) / 0.241514) - 0.00873;
    return select(high, low, code < vec3<f32>(0.181));
}

fn from_d_log(code: vec3<f32>) -> vec3<f32> {
    let low = (code - 0.0929) / 6.025;
    let high = (power_of_ten(3.89616 * code - 2.27752) - 0.0108) / 0.9892;
    return select(high, low, code <= vec3<f32>(0.14));
}

fn camera_to_display(code: vec3<f32>, camera: f32) -> vec3<f32> {
    var light: vec3<f32>;
    var rows: mat3x3<f32>;
    if (camera < 3.5) {
        light = from_s_log3(code);
        rows = mat3x3<f32>(1.6269, -0.5401, -0.0868, -0.1785, 1.4179, -0.2394, -0.0444, -0.1959, 1.2404);
    } else if (camera < 4.5) {
        light = from_c_log3(code);
        rows = mat3x3<f32>(1.9239, -0.7988, -0.1251, -0.2043, 1.4959, -0.2916, -0.0237, -0.4201, 1.4438);
    } else if (camera < 5.5) {
        light = from_v_log(code);
        rows = mat3x3<f32>(1.8066, -0.6957, -0.1109, -0.1701, 1.306, -0.1359, -0.0252, -0.1545, 1.1797);
    } else {
        light = from_d_log(code);
        rows = mat3x3<f32>(1.6747, -0.5798, -0.0949, -0.0981, 1.334, -0.2359, -0.041, -0.243, 1.284);
    }
    return visible(light * rows);
}

fn roll_off(color: vec3<f32>, knee: f32, top: f32) -> vec3<f32> {
    let peak = strongest(color);
    if (peak <= knee) {
        return color;
    }
    let over = (peak - knee) / (top - knee);
    let mapped = knee + (top - knee) * over / (1.0 + over);
    return color * (mapped / peak);
}

fn wide_to_709(color: vec3<f32>) -> vec3<f32> {
    if (HDR) {
        return from_wide(color);
    }
    return max(from_wide(color), vec3<f32>(0.0));
}

fn graded(color: vec3<f32>) -> vec3<f32> {
    let exposed = color * exp2(layer.grade.x);
    let warmed = exposed * vec3<f32>(1.0 + layer.grade.w, 1.0, 1.0 - layer.grade.w);
    let contrasted = visible((warmed - 0.18) * layer.grade.y + 0.18);
    let level = pow(clamp(dot(contrasted, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0, 1.0), 1.0 / 2.2);
    let lift = layer.tone.x * (1.0 - smoothstep(0.0, 0.55, level)) + layer.tone.y * smoothstep(0.45, 1.0, level);
    let toned = contrasted * exp2(lift);
    let gray = dot(toned, vec3<f32>(0.2126, 0.7152, 0.0722));
    return visible(mix(vec3<f32>(gray), toned, layer.grade.z));
}

fn curve_at(level: f32) -> f32 {
    let position = clamp(level, 0.0, 1.0) * 4.0;
    let step = smoothstep(0.0, 1.0, fract(position));
    if (position < 1.0) {
        return mix(layer.curve.x, layer.curve.y, step);
    }
    if (position < 2.0) {
        return mix(layer.curve.y, layer.curve.z, step);
    }
    if (position < 3.0) {
        return mix(layer.curve.z, layer.curve.w, step);
    }
    if (position < 4.0) {
        return mix(layer.curve.w, layer.shape.x, step);
    }
    return layer.shape.x;
}

fn shaped(color: vec3<f32>) -> vec3<f32> {
    if (layer.shape.y < 0.5) {
        return color;
    }
    var signal = linear_to_srgb(clamp(within_white(color), vec3<f32>(0.0), vec3<f32>(1.0)));
    let level = dot(signal, vec3<f32>(0.2126, 0.7152, 0.0722));
    signal += layer.shadow_tint.rgb * (1.0 - smoothstep(0.0, 0.6, level));
    signal += layer.midtone_tint.rgb * (1.0 - abs(2.0 * level - 1.0));
    signal += layer.highlight_tint.rgb * smoothstep(0.4, 1.0, level);
    signal += vec3<f32>(curve_at(signal.r), curve_at(signal.g), curve_at(signal.b));
    signal = clamp(signal, vec3<f32>(0.0), vec3<f32>(1.0));
    if (layer.shape.z > 0.0) {
        let size = f32(textureDimensions(cube).x);
        let looked = textureSampleLevel(cube, linear_sampler, (signal * (size - 1.0) + 0.5) / size, 0.0).rgb;
        signal = mix(signal, clamp(looked, vec3<f32>(0.0), vec3<f32>(1.0)), layer.shape.z);
    }
    return with_highlights(color, srgb_to_linear(signal), 1.0 - layer.shape.z);
}

fn screen_amount(signal: vec3<f32>) -> f32 {
    let y = dot(signal, vec3<f32>(0.2126, 0.7152, 0.0722));
    let chroma = vec2<f32>((signal.b - y) / 1.8556, (signal.r - y) / 1.5748);
    let green = vec2<f32>(-0.547, -0.837);
    let blue = vec2<f32>(0.996, -0.092);
    let screen = select(green, blue, layer.key.x > 1.5);
    let along = dot(chroma, screen);
    let across = abs(chroma.x * screen.y - chroma.y * screen.x);
    let start = mix(0.2, 0.02, layer.key.y);
    return smoothstep(start, start + 0.08, along - across * 0.9);
}

fn without_spill(signal: vec3<f32>) -> vec3<f32> {
    if (layer.key.x > 1.5) {
        return vec3<f32>(signal.rg, min(signal.b, max(signal.r, signal.g)));
    }
    return vec3<f32>(signal.r, min(signal.g, max(signal.r, signal.b)), signal.b);
}

fn mask_amount(uv: vec2<f32>) -> f32 {
    let kind = layer.mask_look.x;
    if (kind < 0.5) {
        return 1.0;
    }
    let away = abs(uv - layer.mask_place.xy) / (layer.mask_place.zw * 0.5);
    var reach = max(away.x, away.y);
    if (kind > 1.5) {
        reach = length(away);
    }
    let soft = max(layer.mask_look.y, 0.004);
    let inside = 1.0 - smoothstep(1.0 - soft, 1.0 + soft, reach);
    return mix(inside, 1.0 - inside, layer.mask_look.z);
}

fn source_of(shown: vec2<f32>) -> vec2<f32> {
    return layer.uv_origin + layer.uv_x * shown.x + layer.uv_y * shown.y;
}

fn taken(source: texture_2d<f32>, shown: vec2<f32>) -> vec4<f32> {
    if (layer.tone.w <= 0.0) {
        return textureSampleLevel(source, linear_sampler, source_of(shown), 0.0);
    }
    let stored = vec2<f32>(textureDimensions(first));
    let size = select(stored, stored.yx, abs(layer.uv_x.y) > abs(layer.uv_x.x));
    let block = max(layer.tone.w * 0.1 * min(size.x, size.y), 1.0) / size;
    let corner = floor(shown / block) * block;
    var total = vec4<f32>(0.0);
    for (var index = 0; index < 16; index++) {
        let place = (vec2<f32>(f32(index % 4), f32(index / 4)) + 0.5) / 4.0;
        total += textureSampleLevel(source, linear_sampler, source_of(corner + place * block), 0.0);
    }
    return total / 16.0;
}

fn finished(color: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    let edge = smoothstep(0.4, 1.0, distance(uv, vec2<f32>(0.5)) * 1.4142);
    return shaped(graded(color)) * (1.0 - layer.tone.z * edge);
}

@fragment
fn adjusted(in: Varying) -> @location(0) vec4<f32> {
    let below = taken(first, in.shown);
    let color = below.rgb / max(below.a, 0.0001);
    let opacity = layer.opacity * mask_amount(in.uv);
    return vec4<f32>(finished(color, in.uv) * below.a * opacity, opacity);
}

@fragment
fn nested(in: Varying) -> @location(0) vec4<f32> {
    let inner = taken(first, in.shown);
    var color = inner.rgb / max(inner.a, 0.0001);
    var opacity = layer.opacity * inner.a * mask_amount(in.uv);
    if (layer.key.x > 0.5) {
        let signal = linear_to_srgb(clamp(within_white(color), vec3<f32>(0.0), vec3<f32>(1.0)));
        opacity = opacity * (1.0 - screen_amount(signal));
        color = with_highlights(color, srgb_to_linear(without_spill(signal)), 1.0);
    }
    return vec4<f32>(finished(color, in.uv) * opacity, opacity);
}

@fragment
fn video(in: Varying) -> @location(0) vec4<f32> {
    let raw = vec3<f32>(
        taken(first, in.shown).r,
        taken(second, in.shown).r,
        taken(third, in.shown).r,
    );
    let limited = vec3<f32>(
        (raw.x - 16.0 / 255.0) * (255.0 / 219.0),
        (raw.yz - 128.0 / 255.0) * (255.0 / 224.0),
    );
    let full = vec3<f32>(raw.x, raw.yz - 128.0 / 255.0);
    let yuv = mix(limited, full, layer.full_range);
    let kr = layer.red_weight;
    let kb = layer.blue_weight;
    let red = yuv.x + 2.0 * (1.0 - kr) * yuv.z;
    let blue = yuv.x + 2.0 * (1.0 - kb) * yuv.y;
    let green = (yuv.x - kr * red - kb * blue) / (1.0 - kr - kb);
    let recorded = vec3<f32>(red, green, blue);
    var signal = clamp(recorded, vec3<f32>(0.0), vec3<f32>(1.0));
    var opacity = layer.opacity;
    let alpha = textureSample(transparency, linear_sampler, in.uv).r;
    if (layer.key.z > 0.5) {
        opacity = opacity * alpha;
    }
    if (layer.key.x > 0.5) {
        opacity = opacity * (1.0 - screen_amount(signal));
        signal = without_spill(signal);
    }
    var color: vec3<f32>;
    if (layer.transfer > 2.5) {
        let code = mix(recorded * (876.0 / 1023.0) + 64.0 / 1023.0, recorded, layer.full_range);
        color = camera_to_display(code, layer.transfer);
    } else if (layer.transfer > 1.5) {
        color = pq_to_display(signal);
    } else if (layer.transfer > 0.5) {
        color = hlg_to_display(signal);
    } else {
        color = srgb_to_linear(signal);
    }
    if (layer.wide_gamut > 0.5 && layer.transfer < 2.5) {
        color = wide_to_709(color);
    }
    if (HDR && layer.transfer > 2.5) {
        color = roll_off(color, 0.8 * PEAK, PEAK);
    } else if (!HDR && layer.transfer > 0.5) {
        color = roll_off(color, 0.7, 1.0);
    }
    opacity = opacity * mask_amount(in.shown);
    return vec4<f32>(finished(color, in.shown) * opacity, opacity);
}

@fragment
fn pixels(in: Varying) -> @location(0) vec4<f32> {
    let color = textureSample(first, linear_sampler, in.uv);
    let shown = srgb_to_linear(color.rgb / max(color.a, 0.001));
    return vec4<f32>(shown * color.a, color.a) * layer.opacity * mask_amount(in.shown);
}

@vertex
fn screen(@builtin(vertex_index) index: u32) -> Varying {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Varying;
    out.uv = uv;
    out.shown = uv;
    out.position = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    return out;
}

@group(0) @binding(0) var composed: texture_2d<f32>;
@group(0) @binding(1) var composed_sampler: sampler;

fn encoded(uv: vec2<f32>) -> vec3<f32> {
    let color = textureSample(composed, composed_sampler, uv).rgb;
    return linear_to_srgb(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)));
}

@fragment
fn sample(in: Varying) -> @location(0) vec4<f32> {
    return vec4<f32>(encoded(in.uv), 1.0);
}

@fragment
fn luma(in: Varying) -> @location(0) f32 {
    let y = dot(encoded(in.uv), vec3<f32>(0.2126, 0.7152, 0.0722));
    return (16.0 + 219.0 * y) / 255.0;
}

@fragment
fn chroma(in: Varying) -> @location(0) vec2<f32> {
    let color = encoded(in.uv);
    let y = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    let blue = (color.b - y) / 1.8556;
    let red = (color.r - y) / 1.5748;
    return (vec2<f32>(blue, red) * 224.0 + 128.0) / 255.0;
}
