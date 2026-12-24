struct Fit {
    scale: vec2<f32>,
    encode: f32,
    padding: f32,
};

@group(0) @binding(0) var<uniform> fit: Fit;
@group(0) @binding(1) var picture_sampler: sampler;
@group(0) @binding(2) var picture: texture_2d<f32>;

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> Varying {
    let uv = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    var out: Varying;
    out.uv = uv;
    out.position = vec4<f32>((uv.x * 2.0 - 1.0) * fit.scale.x, (1.0 - uv.y * 2.0) * fit.scale.y, 0.0, 1.0);
    return out;
}

@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
    let color = clamp(textureSample(picture, picture_sampler, in.uv).rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let encoded = select(1.055 * pow(color, vec3<f32>(1.0 / 2.4)) - 0.055, color * 12.92, color <= vec3<f32>(0.0031308));
    return vec4<f32>(mix(color, encoded, fit.encode), 1.0);
}
