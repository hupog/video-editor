const PEAK: f32 = 1000.0 / 203.0;

fn to_wide(color: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        dot(color, vec3<f32>(0.6274, 0.3293, 0.0433)),
        dot(color, vec3<f32>(0.0691, 0.9195, 0.0114)),
        dot(color, vec3<f32>(0.0164, 0.0880, 0.8956)),
    );
}

fn from_wide(color: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        dot(color, vec3<f32>(1.6605, -0.5876, -0.0728)),
        dot(color, vec3<f32>(-0.1246, 1.1329, -0.0083)),
        dot(color, vec3<f32>(-0.0182, -0.1006, 1.1187)),
    );
}

fn strongest(color: vec3<f32>) -> f32 {
    return max(max(color.r, color.g), color.b);
}

fn visible(color: vec3<f32>) -> vec3<f32> {
    if (HDR && any(color < vec3<f32>(0.0))) {
        return from_wide(max(to_wide(color), vec3<f32>(0.0)));
    }
    return max(color, vec3<f32>(0.0));
}

fn above_white(color: vec3<f32>) -> f32 {
    if (HDR) {
        return max(strongest(color), 1.0);
    }
    return 1.0;
}

fn within_white(color: vec3<f32>) -> vec3<f32> {
    if (HDR) {
        return color / above_white(color);
    }
    return color;
}

fn with_highlights(original: vec3<f32>, changed: vec3<f32>, share: f32) -> vec3<f32> {
    if (!HDR) {
        return changed;
    }
    let known = within_white(original);
    let outside = known - clamp(known, vec3<f32>(0.0), vec3<f32>(1.0));
    return visible((changed + outside * share) * above_white(original));
}
