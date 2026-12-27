@fragment
fn ten_bit_signal(in: Varying) -> @location(0) vec4<u32> {
    let color = encoded(in.uv);
    let y = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    let blue = (color.b - y) / 1.8556;
    let red = (color.r - y) / 1.5748;
    let levels = vec3<f32>(64.0 + 876.0 * y, 512.0 + 896.0 * blue, 512.0 + 896.0 * red);
    return vec4<u32>(vec3<u32>(round(levels)), 1023u);
}

fn wide_light(uv: vec2<f32>) -> vec3<f32> {
    let light = max(to_wide(textureSample(composed, composed_sampler, uv).rgb), vec3<f32>(0.0));
    return light * min(1.0, PEAK / max(strongest(light), 0.0001));
}

fn wide_levels(signal: vec3<f32>) -> vec4<u32> {
    let y = dot(signal, vec3<f32>(0.2627, 0.6780, 0.0593));
    let blue = (signal.b - y) / 1.8814;
    let red = (signal.r - y) / 1.4746;
    let levels = vec3<f32>(64.0 + 876.0 * y, 512.0 + 896.0 * blue, 512.0 + 896.0 * red);
    return vec4<u32>(vec3<u32>(round(levels)), 1023u);
}

@fragment
fn hlg_signal(in: Varying) -> @location(0) vec4<u32> {
    let shown = wide_light(in.uv) / PEAK;
    let luminance = max(dot(shown, vec3<f32>(0.2627, 0.6780, 0.0593)), 0.000001);
    let scene = shown * pow(luminance, -1.0 / 6.0);
    let limited = scene * min(1.0, 1.0 / max(strongest(scene), 0.0001));
    let low = sqrt(3.0 * limited);
    let high = 0.17883277 * log(max(12.0 * limited - 0.28466892, vec3<f32>(0.0001))) + 0.55991073;
    return wide_levels(select(high, low, limited <= vec3<f32>(1.0 / 12.0)));
}

@fragment
fn pq_signal(in: Varying) -> @location(0) vec4<u32> {
    let power = pow(wide_light(in.uv) * (203.0 / 10000.0), vec3<f32>(0.1593017578125));
    let ratio = (0.8359375 + 18.8515625 * power) / (1.0 + 18.6875 * power);
    return wide_levels(pow(ratio, vec3<f32>(78.84375)));
}

@fragment
fn colors(in: Varying) -> @location(0) vec4<u32> {
    return vec4<u32>(vec3<u32>(round(encoded(in.uv) * 255.0)), 255u);
}
