struct Params {
    exposure: f32,
    contrast: f32,
    saturation: f32,
    temperature: f32,
    inset: vec4<f32>,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var linear_sampler: sampler;
@group(1) @binding(0) var luma: texture_2d<f32>;
@group(1) @binding(1) var chroma_blue: texture_2d<f32>;
@group(1) @binding(2) var chroma_red: texture_2d<f32>;
@group(1) @binding(3) var title: texture_2d<f32>;

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> Varying {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Varying;
    out.uv = uv;
    out.position = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    return out;
}

fn to_linear(value: vec3<f32>) -> vec3<f32> {
    let low = value / 12.92;
    let high = pow((value + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, value <= vec3<f32>(0.04045));
}

fn video(uv: vec2<f32>) -> vec3<f32> {
    let y = (textureSampleLevel(luma, linear_sampler, uv, 0.0).r - 16.0 / 255.0) * (255.0 / 219.0);
    let u = (textureSampleLevel(chroma_blue, linear_sampler, uv, 0.0).r - 128.0 / 255.0) * (255.0 / 224.0);
    let v = (textureSampleLevel(chroma_red, linear_sampler, uv, 0.0).r - 128.0 / 255.0) * (255.0 / 224.0);
    let rgb = vec3<f32>(y + 1.5748 * v, y - 0.1873 * u - 0.4681 * v, y + 1.8556 * u);
    return to_linear(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)));
}

fn grade(color: vec3<f32>) -> vec3<f32> {
    let exposed = color * exp2(params.exposure);
    let warmed = exposed * vec3<f32>(1.0 + params.temperature, 1.0, 1.0 - params.temperature);
    let contrasted = max((warmed - 0.18) * params.contrast + 0.18, vec3<f32>(0.0));
    let gray = dot(contrasted, vec3<f32>(0.2126, 0.7152, 0.0722));
    return max(mix(vec3<f32>(gray), contrasted, params.saturation), vec3<f32>(0.0));
}

@fragment
fn plain(in: Varying) -> @location(0) vec4<f32> {
    return vec4<f32>(video(in.uv), 1.0);
}

@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
    var color = grade(video(in.uv));
    let inner = (in.uv - params.inset.xy) / params.inset.zw;
    if (all(inner >= vec2<f32>(0.0)) && all(inner <= vec2<f32>(1.0))) {
        color = video(inner);
    }
    let text = textureSampleLevel(title, linear_sampler, in.uv, 0.0);
    return vec4<f32>(mix(color, text.rgb, text.a), 1.0);
}
