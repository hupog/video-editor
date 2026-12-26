@fragment
fn ten_bit_signal(in: Varying) -> @location(0) vec4<u32> {
    let color = encoded(in.uv);
    let y = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    let blue = (color.b - y) / 1.8556;
    let red = (color.r - y) / 1.5748;
    let levels = vec3<f32>(64.0 + 876.0 * y, 512.0 + 896.0 * blue, 512.0 + 896.0 * red);
    return vec4<u32>(vec3<u32>(round(levels)), 1023u);
}

@fragment
fn colors(in: Varying) -> @location(0) vec4<u32> {
    return vec4<u32>(vec3<u32>(round(encoded(in.uv) * 255.0)), 255u);
}
