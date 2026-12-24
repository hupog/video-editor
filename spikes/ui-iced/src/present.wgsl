struct Fit {
    scale: vec2<f32>,
    padding: vec2<f32>,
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
    return textureSample(picture, picture_sampler, in.uv);
}
