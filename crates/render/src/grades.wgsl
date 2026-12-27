struct Grade {
    basic: vec4<f32>,
    more: vec4<f32>,
    shadow_tint: vec4<f32>,
    midtone_tint: vec4<f32>,
    highlight_tint: vec4<f32>,
    tone: vec4<f32>,
    tone_ranges: vec4<f32>,
    tone_soft: vec4<f32>,
    mask_place: vec4<f32>,
    mask_look: vec4<f32>,
    place: vec4<f32>,
    turn: vec4<f32>,
    size: vec4<f32>,
};

@group(0) @binding(0) var<uniform> grade: Grade;

fn on_curve(level: f32, row: f32) -> vec4<f32> {
    let place = (clamp(level, 0.0, 1.0) * 255.0 + 0.5) / 256.0;
    return textureSampleLevel(soft, smooth_sampler, vec2<f32>(place, (row + 0.5) / 2.0), 0.0);
}

fn hue_saturation_span(color: vec3<f32>) -> vec3<f32> {
    let most = max(max(color.r, color.g), color.b);
    let span = most - min(min(color.r, color.g), color.b);
    if (span < 0.00001) {
        return vec3<f32>(0.0);
    }
    var sixth: f32;
    if (most <= color.r) {
        sixth = (color.g - color.b) / span;
    } else if (most <= color.g) {
        sixth = (color.b - color.r) / span + 2.0;
    } else {
        sixth = (color.r - color.g) / span + 4.0;
    }
    return vec3<f32>(fract(sixth / 6.0 + 1.0), span / most, span);
}

fn turned_hue(color: vec3<f32>, hue: f32, span: f32) -> vec3<f32> {
    let low = min(min(color.r, color.g), color.b);
    let pure = clamp(abs(fract(hue + vec3<f32>(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0) - 1.0, vec3<f32>(0.0), vec3<f32>(1.0));
    return low + pure * span;
}

fn recolored(color: vec3<f32>) -> vec3<f32> {
    var signal = to_signal(within_white(color));
    let level = dot(signal, LUMINANCE);
    signal += grade.shadow_tint.rgb * (1.0 - smoothstep(0.0, 0.6, level));
    signal += grade.midtone_tint.rgb * (1.0 - abs(2.0 * level - 1.0));
    signal += grade.highlight_tint.rgb * smoothstep(0.4, 1.0, level);
    signal = clamp(signal, vec3<f32>(0.0), vec3<f32>(1.0));
    var strength = grade.basic.z;
    if (grade.shadow_tint.w > 0.5) {
        signal = vec3<f32>(
            on_curve(signal.r, 0.0).r,
            on_curve(signal.g, 0.0).g,
            on_curve(signal.b, 0.0).b,
        );
        let before = dot(signal, LUMINANCE);
        signal = clamp(signal + on_curve(before, 0.0).a - before, vec3<f32>(0.0), vec3<f32>(1.0));
        let known = hue_saturation_span(signal);
        let by_hue = on_curve(known.x, 1.0).rgb * smoothstep(0.01, 0.1, known.z);
        if (abs(by_hue.r) > 0.0001) {
            let turned = turned_hue(signal, known.x + by_hue.r * 0.25, known.z);
            signal = turned + dot(signal, LUMINANCE) - dot(turned, LUMINANCE);
        }
        signal *= exp2(by_hue.b);
        strength *= (1.0 + by_hue.g) * (1.0 + on_curve(known.y, 1.0).a);
    }
    let gray = dot(signal, LUMINANCE);
    signal = mix(vec3<f32>(gray), signal, strength);
    let changed = to_linear(clamp(signal, vec3<f32>(0.0), vec3<f32>(1.0)));
    return with_highlights(color, changed, clamp(strength, 0.0, 1.0));
}

fn regraded(color: vec3<f32>) -> vec3<f32> {
    let warmth = grade.basic.w;
    let balanced = color * exp2(grade.basic.x) * vec3<f32>(1.0 + warmth, 1.0 - grade.more.x, 1.0 - warmth);
    let contrasted = visible((balanced - 0.18) * grade.basic.y + 0.18);
    let level = pow(clamp(dot(contrasted, LUMINANCE), 0.0, 1.0), 1.0 / 2.2);
    let lift = grade.more.y * (1.0 - smoothstep(0.0, 0.55, level)) + grade.more.z * smoothstep(0.45, 1.0, level);
    let toned = contrasted * exp2(lift);
    if (grade.midtone_tint.w < 0.5) {
        return toned;
    }
    return recolored(toned);
}

fn within(value: f32, low: f32, high: f32, edge: f32) -> f32 {
    return smoothstep(low - edge, low, value) * (1.0 - smoothstep(high, high + edge, value));
}

fn chosen_tone(color: vec3<f32>) -> f32 {
    if (grade.tone.x < 0.5) {
        return 1.0;
    }
    let signal = to_signal(within_white(color));
    let known = hue_saturation_span(signal);
    let ranges = grade.tone_ranges;
    var amount = within(known.y, ranges.x, ranges.y, grade.tone_soft.y);
    amount *= within(dot(signal, LUMINANCE), ranges.z, ranges.w, grade.tone_soft.y);
    let half_width = grade.tone.z * 0.5;
    if (half_width < 0.499) {
        let away = abs(fract(known.x - grade.tone.y + 0.5) - 0.5);
        amount *= 1.0 - smoothstep(half_width, half_width + grade.tone_soft.x, away);
        amount *= smoothstep(0.0, 0.03, known.z);
    }
    return mix(amount, 1.0 - amount, grade.tone.w);
}

fn inside_mask(uv: vec2<f32>) -> f32 {
    let kind = grade.mask_look.x;
    if (kind < 0.5) {
        return 1.0;
    }
    let away = uv * grade.size.xy - grade.place.xy;
    let local = vec2<f32>(
        away.x * grade.turn.x + away.y * grade.turn.y,
        away.y * grade.turn.x - away.x * grade.turn.y,
    );
    let shown = local / max(grade.place.zw * 2.0, vec2<f32>(0.001)) + 0.5;
    let reaches = abs(shown - grade.mask_place.xy) / (grade.mask_place.zw * 0.5);
    var reach = max(reaches.x, reaches.y);
    if (kind > 1.5) {
        reach = length(reaches);
    }
    let edge = max(grade.mask_look.y, 0.004);
    let inside = 1.0 - smoothstep(1.0 - edge, 1.0 + edge, reach);
    return mix(inside, 1.0 - inside, grade.mask_look.z);
}

@fragment
fn graded(in: Varying) -> @location(0) vec4<f32> {
    let input = taken(in.uv);
    let color = plain(input);
    let amount = chosen_tone(color) * inside_mask(in.uv);
    if (grade.highlight_tint.w > 0.5) {
        return vec4<f32>(mix(vec3<f32>(0.12), color, amount) * input.a, input.a);
    }
    return vec4<f32>(mix(color, regraded(color), amount * grade.more.w) * input.a, input.a);
}
