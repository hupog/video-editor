fn is_inside(uv: vec2<f32>) -> f32 {
    return f32(all(uv >= vec2<f32>(0.0)) && all(uv <= vec2<f32>(1.0)));
}

fn leaving(uv: vec2<f32>) -> vec4<f32> {
    return taken(uv) * is_inside(uv);
}

fn arriving(uv: vec2<f32>) -> vec4<f32> {
    return softened(uv) * is_inside(uv);
}

fn repeated(uv: vec2<f32>) -> vec2<f32> {
    let place = uv - 2.0 * floor(uv * 0.5);
    return min(place, 2.0 - place);
}

fn either(uv: vec2<f32>, is_new: bool) -> vec4<f32> {
    let place = repeated(uv);
    if (is_new) {
        return softened(place);
    }
    return taken(place);
}

fn halfway(uv: vec2<f32>, progress: f32) -> f32 {
    return smoothstep(0.42, 0.58, progress);
}

fn zooming(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let share = halfway(uv, progress);
    let blur = sin(progress * 3.14159265) * 0.25;
    var old = vec4<f32>(0.0);
    var fresh = vec4<f32>(0.0);
    for (var index = 0; index < 12; index++) {
        let smear = exp(blur * (f32(index) / 12.0 - 0.5));
        let away = (uv - 0.5) * smear;
        old += either(0.5 + away / (1.0 + 1.5 * progress * progress), false);
        fresh += either(0.5 + away * (1.0 + 1.5 * (1.0 - progress) * (1.0 - progress)), true);
    }
    return mix(old, fresh, share) / 12.0;
}

fn turned(uv: vec2<f32>, angle: f32) -> vec2<f32> {
    let away = (uv - 0.5) * work.size.xy;
    let place = vec2<f32>(
        away.x * cos(angle) - away.y * sin(angle),
        away.x * sin(angle) + away.y * cos(angle),
    );
    return place / work.size.xy + 0.5;
}

fn spinning(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let share = halfway(uv, progress);
    let blur = sin(progress * 3.14159265) * 0.35;
    let rest = 1.0 - progress;
    var old = vec4<f32>(0.0);
    var fresh = vec4<f32>(0.0);
    for (var index = 0; index < 16; index++) {
        let smear = blur * (f32(index) / 15.0 - 0.5);
        old += either(turned(uv, smear - 3.14159265 * progress * progress), false);
        fresh += either(turned(uv, smear + 3.14159265 * rest * rest), true);
    }
    return mix(old, fresh, share) / 16.0;
}

fn panning(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let share = halfway(uv, progress);
    let travel = progress * progress * (3.0 - 2.0 * progress) * 3.0;
    let blur = sin(progress * 3.14159265) * 0.4;
    var old = vec4<f32>(0.0);
    var fresh = vec4<f32>(0.0);
    for (var index = 0; index < 24; index++) {
        let smear = blur * (f32(index) / 23.0 - 0.5);
        old += either(uv + vec2<f32>(travel + smear, 0.0), false);
        fresh += either(uv + vec2<f32>(travel - 3.0 + smear, 0.0), true);
    }
    return mix(old, fresh, share) / 24.0;
}

fn breaking(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let moment = i32(floor(progress * 9.0));
    let tear = torn(uv, sin(progress * 3.14159265), moment);
    let block = scrambled(i32(floor(uv.y * 13.0)), i32(floor(uv.x * 5.0)), moment);
    let is_new = block < smoothstep(0.1, 0.9, progress);
    let place = uv + vec2<f32>(tear.x, 0.0);
    let split = vec2<f32>(tear.y, 0.0);
    let red = either(place - split, is_new);
    let green = either(place, is_new);
    let blue = either(place + split, is_new);
    return vec4<f32>(red.r, green.g, blue.b, max(max(red.a, green.a), blue.a));
}

fn defocused(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let radius = sin(progress * 3.14159265) * 0.04 * work.size.z;
    var old = vec4<f32>(0.0);
    var fresh = vec4<f32>(0.0);
    for (var index = 0; index < 40; index++) {
        let angle = f32(index) * 2.39996323;
        let away = sqrt((f32(index) + 0.5) / 40.0) * radius;
        let place = uv + vec2<f32>(cos(angle), sin(angle)) * away / work.size.xy;
        old += taken(place);
        fresh += softened(place);
    }
    return mix(old, fresh, progress) / 40.0;
}

@fragment
fn between(in: Varying) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let progress = work.first_values.y;
    let toward = work.first_values.zw;
    let old = taken(uv);
    let fresh = softened(uv);
    switch i32(work.first_values.x) {
        case 1: {
            return old * max(1.0 - 2.0 * progress, 0.0) + fresh * max(2.0 * progress - 1.0, 0.0);
        }
        case 2: {
            return leaving(uv - toward * progress) + arriving(uv + toward * (1.0 - progress));
        }
        case 3: {
            let place = uv + toward * (1.0 - progress);
            return mix(old, softened(place), is_inside(place));
        }
        case 4: {
            let along = dot(uv - 0.5, toward) + 0.5;
            let line = progress * 1.04 - 0.02;
            return mix(old, fresh, 1.0 - smoothstep(line - 0.02, line + 0.02, along));
        }
        case 5: {
            let away = length((uv - 0.5) * work.size.xy) / (0.5 * length(work.size.xy));
            let edge = progress * 1.04 - 0.02;
            return mix(old, fresh, 1.0 - smoothstep(edge - 0.02, edge + 0.02, away));
        }
        case 6: { return zooming(uv, progress); }
        case 7: { return spinning(uv, progress); }
        case 8: { return panning(uv, progress); }
        case 9: { return breaking(uv, progress); }
        case 10: {
            let color = mix(old, fresh, smoothstep(0.4, 0.6, progress));
            let light = pow(sin(progress * 3.14159265), 2.0);
            return vec4<f32>(mix(color.rgb, vec3<f32>(color.a), light), color.a);
        }
        case 11: { return defocused(uv, progress); }
        case 12: {
            let level = dot(to_signal(plain(fresh)), LUMINANCE);
            return mix(old, fresh, clamp(progress * 3.0 - (1.0 - level) * 2.0, 0.0, 1.0));
        }
        default: { return mix(old, fresh, progress); }
    }
}
