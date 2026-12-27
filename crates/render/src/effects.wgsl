fn local_place(uv: vec2<f32>) -> vec2<f32> {
    let away = uv * work.size.xy - work.place.xy;
    return vec2<f32>(
        away.x * work.turn.x + away.y * work.turn.y,
        away.y * work.turn.x - away.x * work.turn.y,
    );
}

fn canvas_uv(place: vec2<f32>) -> vec2<f32> {
    let turned = vec2<f32>(
        place.x * work.turn.x - place.y * work.turn.y,
        place.x * work.turn.y + place.y * work.turn.x,
    );
    return (turned + work.place.xy) / work.size.xy;
}

fn edge_distance(place: vec2<f32>) -> f32 {
    let away = abs(place) - work.place.zw + work.turn.z;
    return length(max(away, vec2<f32>(0.0))) + min(max(away.x, away.y), 0.0) - work.turn.z;
}

fn gaussian(uv: vec2<f32>) -> vec4<f32> {
    let step = work.first_values.xy;
    let spread = 2.0 * work.first_values.z * work.first_values.z;
    var total = taken(uv);
    var weight = 1.0;
    for (var index = 0; index < 12; index++) {
        let near = f32(index) * 2.0 + 1.0;
        let near_weight = exp(-near * near / spread);
        let far_weight = exp(-(near + 1.0) * (near + 1.0) / spread);
        let pair = near_weight + far_weight;
        if (pair < 0.0005) {
            break;
        }
        let offset = step * (near + far_weight / pair);
        total += (taken(uv + offset) + taken(uv - offset)) * pair;
        weight += 2.0 * pair;
    }
    return total / weight;
}

fn directional(uv: vec2<f32>) -> vec4<f32> {
    var total = vec4<f32>(0.0);
    for (var index = 0; index < 12; index++) {
        total += taken(uv + work.first_values.xy * (f32(index) - 5.5));
    }
    return total / 12.0;
}

fn approaching(uv: vec2<f32>) -> vec4<f32> {
    let center = work.first_values.xy;
    var total = vec4<f32>(0.0);
    for (var index = 0; index < 12; index++) {
        total += taken(center + (uv - center) * exp(-work.first_values.z * f32(index)));
    }
    return total / 12.0;
}

fn sharpened(uv: vec2<f32>) -> vec4<f32> {
    let step = vec2<f32>(max(work.size.z / 1080.0, 1.0)) / work.size.xy;
    let color = taken(uv);
    var around = vec4<f32>(0.0);
    for (var index = 0; index < 9; index++) {
        let offset = vec2<f32>(f32(index % 3 - 1), f32(index / 3 - 1));
        around += taken(uv + offset * step);
    }
    let sharp = color.rgb + (color.rgb - around.rgb / 9.0) * work.first_values.x;
    return vec4<f32>(visible(sharp), color.a);
}

fn bright_parts(uv: vec2<f32>) -> vec4<f32> {
    let color = taken(uv);
    let level = dot(to_signal(plain(color)), LUMINANCE);
    let limit = work.first_values.x;
    return color * smoothstep(limit - 0.1, limit + 0.1, level);
}

fn vignetted(uv: vec2<f32>) -> vec4<f32> {
    let color = taken(uv);
    let away = length(local_place(uv) / max(work.place.zw, vec2<f32>(1.0))) * 0.7071;
    let inner = work.first_values.y;
    let dark = smoothstep(inner - work.first_values.z, inner + work.first_values.z, away);
    return vec4<f32>(color.rgb * (1.0 - work.first_values.x * dark), color.a);
}

fn grain_at(place: vec2<f32>, moment: i32) -> f32 {
    let cell = vec2<i32>(floor(place));
    let inside = fract(place);
    let at = inside * inside * (3.0 - 2.0 * inside);
    let above = mix(
        scrambled(cell.x, cell.y, moment),
        scrambled(cell.x + 1, cell.y, moment),
        at.x,
    );
    let below = mix(
        scrambled(cell.x, cell.y + 1, moment),
        scrambled(cell.x + 1, cell.y + 1, moment),
        at.x,
    );
    return mix(above, below, at.y) * 2.0 - 1.0;
}

fn grainy(uv: vec2<f32>) -> vec4<f32> {
    let color = taken(uv);
    let signal = to_signal(within_white(plain(color)));
    let level = dot(signal, LUMINANCE);
    let noise = grain_at(uv * work.size.xy / work.first_values.y, i32(work.first_values.z));
    let strength = work.first_values.x * (1.0 - 0.6 * abs(2.0 * level - 1.0));
    let noisy = to_linear(clamp(signal + noise * strength, vec3<f32>(0.0), vec3<f32>(1.0)));
    return vec4<f32>(with_highlights(plain(color), noisy, 1.0) * color.a, color.a);
}

fn split_colors(uv: vec2<f32>, before: vec2<f32>, after: vec2<f32>) -> vec4<f32> {
    let red = taken(before);
    let green = taken(uv);
    let blue = taken(after);
    return vec4<f32>(red.r, green.g, blue.b, max(max(red.a, green.a), blue.a));
}

fn aberrated(uv: vec2<f32>) -> vec4<f32> {
    let center = work.place.xy / work.size.xy;
    let away = (uv - center) * work.first_values.x;
    return split_colors(uv, uv - away, uv + away);
}

fn broken(uv: vec2<f32>) -> vec4<f32> {
    let moment = i32(work.first_values.y);
    let amount = work.first_values.x * step(scrambled(moment, 11, 0), 0.8);
    let tear = torn(uv, amount, moment);
    let place = uv + vec2<f32>(tear.x, 0.0);
    return split_colors(place, place - vec2<f32>(tear.y, 0.0), place + vec2<f32>(tear.y, 0.0));
}

fn mirrored(uv: vec2<f32>) -> vec4<f32> {
    let place = local_place(uv);
    let normal = work.first_values.xy;
    let past = dot(place, normal) - work.first_values.z;
    return taken(canvas_uv(place - normal * max(past, 0.0) * 2.0));
}

fn tiled(uv: vec2<f32>) -> vec4<f32> {
    let count = work.first_values.x;
    let whole = max(work.place.zw * 2.0, vec2<f32>(1.0));
    if (edge_distance(local_place(uv)) > 0.0) {
        return vec4<f32>(0.0);
    }
    var total = vec4<f32>(0.0);
    for (var index = 0; index < 16; index++) {
        let offset = (vec2<f32>(f32(index % 4), f32(index / 4)) + 0.5) / 4.0 - 0.5;
        let place = clamp(local_place(uv + offset / work.size.xy) / whole + 0.5, vec2<f32>(0.0), vec2<f32>(0.9999));
        total += taken(canvas_uv((fract((place - 0.5) * count + 0.5) - 0.5) * whole));
    }
    return total / 16.0;
}

fn cut_out(uv: vec2<f32>) -> vec4<f32> {
    if (min(work.place.z, work.place.w) < 0.25) {
        return vec4<f32>(0.0);
    }
    let away = edge_distance(local_place(uv));
    let feather = work.first_values.x;
    var inside = clamp(0.5 - away, 0.0, 1.0);
    if (feather > 1.0) {
        inside = smoothstep(0.0, 1.0, -away / feather);
    }
    return taken(uv) * inside;
}

fn bordered(uv: vec2<f32>) -> vec4<f32> {
    let away = edge_distance(local_place(uv));
    let line = clamp(away + work.first_values.x + 0.5, 0.0, 1.0) * clamp(0.5 - away, 0.0, 1.0);
    return vec4<f32>(work.tint.rgb, 1.0) * line + taken(uv) * (1.0 - line);
}

fn shadowed(uv: vec2<f32>) -> vec4<f32> {
    let color = taken(uv);
    let shade = softened(uv - work.first_values.xy).a * work.first_values.z * (1.0 - color.a);
    return color + vec4<f32>(work.tint.rgb, 1.0) * shade;
}

fn outlined(uv: vec2<f32>) -> vec4<f32> {
    let color = taken(uv);
    let near = (softened(uv).a - work.first_values.x) * work.first_values.y + 0.5;
    return color + vec4<f32>(work.tint.rgb, 1.0) * clamp(near, 0.0, 1.0) * (1.0 - color.a);
}

fn moved(uv: vec2<f32>) -> vec4<f32> {
    let center = work.size.xy * 0.5;
    let away = (uv * work.size.xy - center - work.first_values.xy) / work.first_values.w;
    let turn = work.first_values.z;
    let place = vec2<f32>(
        away.x * cos(turn) + away.y * sin(turn),
        away.y * cos(turn) - away.x * sin(turn),
    );
    return taken((place + center) / work.size.xy);
}

fn leaking(uv: vec2<f32>) -> vec4<f32> {
    let color = taken(uv);
    let time = work.first_values.y;
    let place = uv * work.size.xy / work.size.z;
    let edge = work.size.xy / work.size.z;
    let first = vec2<f32>(edge.x * (0.5 + 0.62 * sin(time)), edge.y * (0.3 + 0.25 * cos(time * 0.7)));
    let second = vec2<f32>(edge.x * (0.5 - 0.6 * sin(time * 0.8 + 1.1)), edge.y * (0.75 + 0.2 * sin(time * 0.6)));
    let glow = exp(-pow(distance(place, first) / 0.5, 2.0)) * work.tint.rgb
        + exp(-pow(distance(place, second) / 0.42, 2.0)) * mix(work.tint.rgb, work.tint.brg, 0.25) * 0.8;
    let light = glow * work.first_values.x;
    return vec4<f32>(color.rgb + light * color.a, color.a);
}

fn toned(uv: vec2<f32>) -> vec4<f32> {
    let color = taken(uv);
    let level = dot(to_signal(within_white(plain(color))), LUMINANCE);
    let painted = to_linear(mix(to_signal(work.tint.rgb), to_signal(work.other_tint.rgb), level)) * above_white(plain(color));
    return vec4<f32>(mix(color.rgb, painted * color.a, work.first_values.x), color.a);
}

fn filled(uv: vec2<f32>) -> vec4<f32> {
    let color = taken(uv);
    let away = (uv - 0.5) * work.size.xy / work.first_values.x;
    let behind = plain(softened(canvas_uv(away))) * work.first_values.y;
    return color + vec4<f32>(behind, 1.0) * (1.0 - color.a);
}

@fragment
fn effect(in: Varying) -> @location(0) vec4<f32> {
    let uv = in.uv;
    switch i32(work.mode.x) {
        case 1: { return gaussian(uv); }
        case 2: { return directional(uv); }
        case 3: { return approaching(uv); }
        case 4: { return sharpened(uv); }
        case 5: { return bright_parts(uv); }
        case 6: {
            let color = taken(uv);
            return vec4<f32>(color.rgb + softened(uv).rgb * work.first_values.x, color.a);
        }
        case 7: { return vignetted(uv); }
        case 8: { return grainy(uv); }
        case 9: { return aberrated(uv); }
        case 10: { return broken(uv); }
        case 11: { return mirrored(uv); }
        case 12: { return tiled(uv); }
        case 13: { return cut_out(uv); }
        case 14: { return bordered(uv); }
        case 15: { return shadowed(uv); }
        case 16: { return moved(uv); }
        case 17: { return leaking(uv); }
        case 18: {
            let color = taken(uv);
            return vec4<f32>(mix(color.rgb, work.tint.rgb * color.a, work.first_values.x), color.a);
        }
        case 19: { return toned(uv); }
        case 20: { return filled(uv); }
        case 21: { return outlined(uv); }
        default: { return taken(uv); }
    }
}
