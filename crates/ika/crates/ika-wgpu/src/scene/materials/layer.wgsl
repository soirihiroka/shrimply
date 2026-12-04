@group(1) @binding(3) var layer_source: texture_2d<f32>;

fn luminosity(color: vec3f) -> f32 {
    return dot(color, vec3f(0.3, 0.59, 0.11));
}

fn saturation(color: vec3f) -> f32 {
    return max(color.r, max(color.g, color.b)) - min(color.r, min(color.g, color.b));
}

fn with_luminosity(input: vec3f, target: f32) -> vec3f {
    var color = input + (target - luminosity(input));
    let l = luminosity(color);
    let minimum = min(color.r, min(color.g, color.b));
    let maximum = max(color.r, max(color.g, color.b));
    if minimum < 0.0 {
        color = l + (color - l) * l / (l - minimum);
    }
    if maximum > 1.0 {
        color = l + (color - l) * (1.0 - l) / (maximum - l);
    }
    return clamp(color, vec3f(0.0), vec3f(1.0));
}

fn with_saturation(color: vec3f, target: f32) -> vec3f {
    let minimum = min(color.r, min(color.g, color.b));
    let range = max(color.r, max(color.g, color.b)) - minimum;
    if range == 0.0 {
        return vec3f(0.0);
    }
    return (color - minimum) * (target / range);
}

fn burn(source: f32, destination: f32) -> f32 {
    if source <= 0.0 { return 0.0; }
    return 1.0 - min((1.0 - destination) / source, 1.0);
}

fn dodge(source: f32, destination: f32) -> f32 {
    if source >= 1.0 { return 1.0; }
    return min(destination / (1.0 - source), 1.0);
}

fn hard_light(source: f32, destination: f32) -> f32 {
    return select(
        1.0 - 2.0 * (1.0 - source) * (1.0 - destination),
        2.0 * source * destination,
        source <= 0.5,
    );
}

fn vivid_light(source: f32, destination: f32) -> f32 {
    if source <= 0.5 { return burn(source * 2.0, destination); }
    return dodge((source - 0.5) * 2.0, destination);
}

fn channel(source: f32, destination: f32, mode: u32) -> f32 {
    switch mode {
        case Darken: { return min(source, destination); }
        case Multiply: { return source * destination; }
        case ColorBurn: { return burn(source, destination); }
        case LinearBurn: { return max(source + destination - 1.0, 0.0); }
        case Lighten: { return max(source, destination); }
        case Screen: { return source + destination - source * destination; }
        case ColorDodge: { return dodge(source, destination); }
        case Add: { return min(source + destination, 1.0); }
        case Overlay: { return hard_light(destination, source); }
        case SoftLight: {
            if source <= 0.5 {
                return destination - (1.0 - 2.0 * source) * destination * (1.0 - destination);
            }
            let curve = select(
                sqrt(destination),
                ((16.0 * destination - 12.0) * destination + 4.0) * destination,
                destination <= 0.25,
            );
            return destination + (2.0 * source - 1.0) * (curve - destination);
        }
        case HardLight: { return hard_light(source, destination); }
        case VividLight: { return vivid_light(source, destination); }
        case LinearLight: { return clamp(destination + 2.0 * source - 1.0, 0.0, 1.0); }
        case PinLight: {
            return select(
                max(destination, 2.0 * source - 1.0),
                min(destination, source * 2.0),
                source <= 0.5,
            );
        }
        case HardMix: { return select(0.0, 1.0, vivid_light(source, destination) >= 0.5); }
        case Difference: { return abs(destination - source); }
        case Exclusion: { return destination + source - 2.0 * destination * source; }
        case Subtract: { return max(destination - source, 0.0); }
        case Divide: {
            if source <= 0.0 { return 1.0; }
            return min(destination / source, 1.0);
        }
        case Reflect: {
            if source >= 1.0 { return 1.0; }
            return min(destination * destination / (1.0 - source), 1.0);
        }
        default: { return source; }
    }
}

fn blend_rgb(source: vec3f, destination: vec3f, mode: u32) -> vec3f {
    switch mode {
        case DarkerColor: {
            return select(destination, source, luminosity(source) < luminosity(destination));
        }
        case LighterColor: {
            return select(destination, source, luminosity(source) > luminosity(destination));
        }
        case Hue: {
            return with_luminosity(with_saturation(source, saturation(destination)), luminosity(destination));
        }
        case Saturation: {
            return with_luminosity(with_saturation(destination, saturation(source)), luminosity(destination));
        }
        case Color: { return with_luminosity(source, luminosity(destination)); }
        case Luminosity: { return with_luminosity(destination, luminosity(source)); }
        default: {
            return vec3f(channel(source.r, destination.r, mode),
                channel(source.g, destination.g, mode), channel(source.b, destination.b, mode));
        }
    }
}

fn straight(color: vec4f) -> vec4f {
    if color.a == 0.0 { return vec4f(0.0); }
    return vec4f(color.rgb / color.a, color.a);
}

fn blend_layer(source: vec4f, destination: vec4f, mode: u32) -> vec4f {
    let blended = blend_rgb(straight(source).rgb, straight(destination).rgb, mode);
    let rgb = (1.0 - destination.a) * source.rgb
        + (1.0 - source.a) * destination.rgb
        + source.a * destination.a * blended;
    return vec4f(rgb, source.a + destination.a * (1.0 - source.a));
}

fn shift_hsv(rgb: vec3f, adjustment: vec3f) -> vec3f {
    let maximum = max(rgb.r, max(rgb.g, rgb.b));
    let minimum = min(rgb.r, min(rgb.g, rgb.b));
    let delta = maximum - minimum;
    let threshold = 0.000001;
    var hue = 0.0;
    if delta > threshold {
        if maximum == rgb.r {
            hue = (rgb.g - rgb.b) / delta;
        } else if maximum == rgb.g {
            hue = (rgb.b - rgb.r) / delta + 2.0;
        } else {
            hue = (rgb.r - rgb.g) / delta + 4.0;
        }
    }
    hue = fract(hue / 6.0 + adjustment.x);
    let source_saturation = delta / max(maximum, threshold);
    let saturation = clamp(source_saturation * adjustment.y, 0.0, 1.0);
    let value = clamp(maximum * adjustment.z, 0.0, 1.0);
    let shape = clamp(
        abs(fract(hue + vec3f(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0) - 1.0,
        vec3f(0.0), vec3f(1.0),
    );
    return value * mix(vec3f(1.0), shape, saturation);
}

fn material(input: SurfaceInput) -> vec4f {
    let settings = param(0u);
    let effect = u32(settings.x);
    let opacity = settings.y;
    let source = textureSampleLevel(layer_source, image_sampler, input.uv, 0.0);
    switch effect {
        case 1u: {
            return straight(blend_layer(source * opacity, backdrop(input.pixel), u32(settings.z)));
        }
        case 2u: {
            let color = straight(source);
            return vec4f(shift_hsv(color.rgb, param(1u).xyz), color.a * opacity);
        }
        case 3u: {
            return straight(outline_layer(input.uv, settings.z, settings.w, param(1u)) * opacity);
        }
        default: { return straight(source * opacity); }
    }
}
