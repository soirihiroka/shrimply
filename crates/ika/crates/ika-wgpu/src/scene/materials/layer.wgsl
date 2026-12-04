@group(1) @binding(3) var layer_source: texture_2d<f32>;
@group(1) @binding(4) var<storage, read> layer_values: array<f32>;

fn luminosity(color: vec3f) -> f32 {
    return dot(color, vec3f(0.3, 0.59, 0.11));
}

fn saturation(color: vec3f) -> f32 {
    return max(color.r, max(color.g, color.b)) - min(color.r, min(color.g, color.b));
}

fn with_luminosity(input: vec3f, requested: f32) -> vec3f {
    var color = input + (requested - luminosity(input));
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

fn with_saturation(color: vec3f, requested: f32) -> vec3f {
    let minimum = min(color.r, min(color.g, color.b));
    let range = max(color.r, max(color.g, color.b)) - minimum;
    if range == 0.0 {
        return vec3f(0.0);
    }
    return (color - minimum) * (requested / range);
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

fn blur_layer(uv: vec2f, sigma: f32, axis: vec2f, linear: bool) -> vec4f {
    if sigma <= 0.0 {
        return textureSampleLevel(layer_source, image_sampler, uv, 0.0);
    }
    let dimension = vec2f(textureDimensions(layer_source));
    let direction = axis / dimension;
    let radius = ceil(3.0 * sigma);
    // Wide shadows sample proportionally farther apart while retaining a
    // bounded pair of passes. Ordinary radii sample every covered pixel.
    let step = max(radius / 24.0, 1.0);
    let taps = i32(ceil(radius / step));
    var total = vec4f(0.0);
    var weight_sum = 0.0;
    for (var i = -taps; i <= taps; i++) {
        let offset = f32(i) * step;
        let normalized = offset / sigma;
        let weight = exp(-0.5 * normalized * normalized);
        let sample_uv = uv + direction * offset;
        weight_sum += weight;
        if all(sample_uv >= vec2f(0.0)) && all(sample_uv < vec2f(1.0)) {
            var premul = textureSampleLevel(layer_source, image_sampler, sample_uv, 0.0);
            if linear {
                let color = straight(premul);
                premul = vec4f(svg_linear(clamp(color.rgb, vec3f(0.), vec3f(1.))) * color.a, color.a);
            }
            total += premul * weight;
        }
    }
    let premul = total / weight_sum;
    if linear {
        let color = straight(premul);
        return vec4f(svg_srgb(clamp(color.rgb, vec3f(0.), vec3f(1.))) * color.a, color.a);
    }
    return premul;
}

fn svg_linear(rgb: vec3f) -> vec3f {
    return select(
        pow((rgb + 0.055) / 1.055, vec3f(2.4)),
        rgb / 12.92,
        rgb <= vec3f(0.04045),
    );
}

fn svg_srgb(rgb: vec3f) -> vec3f {
    return select(
        1.055 * pow(rgb, vec3f(1.0 / 2.4)) - 0.055,
        rgb * 12.92,
        rgb <= vec3f(0.0031308),
    );
}

fn for_compositing(pixel: vec4f, linear: bool) -> vec4f {
    if !linear {
        return pixel;
    }
    let color = straight(pixel);
    return vec4f(svg_linear(clamp(color.rgb, vec3f(0.), vec3f(1.))) * color.a, color.a);
}

fn from_compositing(pixel: vec4f, linear: bool) -> vec4f {
    let color = straight(pixel);
    return vec4f(select(color.rgb, svg_srgb(clamp(color.rgb, vec3f(0.), vec3f(1.))), linear), color.a);
}

fn compose(source: vec4f, destination: vec4f, mode: u32) -> vec4f {
    switch mode {
        case 1u: { return source * destination.a; }
        case 2u: { return source * (1.0 - destination.a); }
        case 3u: { return source * destination.a + destination * (1.0 - source.a); }
        case 4u: { return source * (1.0 - destination.a) + destination * (1.0 - source.a); }
        case 5u: {
            let k = param(1u);
            let pixel = clamp(k.x * source * destination + k.y * source + k.z * destination + k.w, vec4f(0.), vec4f(1.));
            return vec4f(min(pixel.rgb, vec3f(pixel.a)), pixel.a);
        }
        default: { return source + destination * (1.0 - source.a); }
    }
}

fn morphology(uv: vec2f, step: vec2f, radius: i32, erode: bool) -> vec4f {
    let size = vec2i(textureDimensions(layer_source));
    let center = vec2i(uv * vec2f(size));
    var result = select(vec4f(0.0), vec4f(1.0), erode);
    for (var i = -radius; i <= radius; i++) {
        let pixel = center + vec2i(round(step * f32(i)));
        var sample = vec4f(0.0);
        if all(pixel >= vec2i(0)) && all(pixel < size) {
            sample = textureLoad(layer_source, pixel, 0);
        }
        result = select(max(result, sample), min(result, sample), erode);
    }
    return result;
}

fn layer_noise_gradient(point: vec2i, channel: u32) -> vec2f {
    let cell = bitcast<vec2u>(point);
    var bits = cell.x * 0x9e3779b9u ^ cell.y * 0x85ebca6bu ^ channel * 0xc2b2ae35u;
    bits = (bits ^ (bits >> 16u)) * 0x7feb352du;
    bits = (bits ^ (bits >> 15u)) * 0x846ca68bu;
    let theta = f32((bits ^ (bits >> 16u)) >> 8u) * (6.28318530718 / 16777216.0);
    return vec2f(cos(theta), sin(theta));
}

fn layer_noise(point: vec2f, channel: u32) -> f32 {
    let cell = vec2i(floor(point));
    let local = fract(point);
    let blend_amount = local * local * (3.0 - 2.0 * local);
    let a = dot(layer_noise_gradient(cell, channel), local);
    let b = dot(layer_noise_gradient(cell + vec2i(1, 0), channel), local - vec2f(1.0, 0.0));
    let c = dot(layer_noise_gradient(cell + vec2i(0, 1), channel), local - vec2f(0.0, 1.0));
    let d = dot(layer_noise_gradient(cell + vec2i(1), channel), local - vec2f(1.0));
    return mix(mix(a, b, blend_amount.x), mix(c, d, blend_amount.x), blend_amount.y);
}

fn sample_layer(uv: vec2f) -> vec4f {
    if any(uv < vec2f(0.0)) || any(uv >= vec2f(1.0)) {
        return vec4f(0.0);
    }
    return textureSampleLevel(layer_source, image_sampler, uv, 0.0);
}

fn displace_layer(uv: vec2f, amplitude: vec2f, frequency: vec2f, origin: vec2f) -> vec4f {
    let size = vec2f(textureDimensions(layer_source));
    let point = (uv * size + origin) * frequency;
    let noise = vec2f(abs(layer_noise(point, 7u)), abs(layer_noise(point, 8u)))
        + 0.5 * vec2f(abs(layer_noise(point * 2.0, 7u)), abs(layer_noise(point * 2.0, 8u)));
    let sample_uv = uv + (noise - 0.5) * amplitude / size;
    return sample_layer(sample_uv);
}

fn transfer_component(value: f32, function: vec4f) -> f32 {
    switch u32(function.x) {
        case 1u: { return function.y * value + function.z; }
        case 2u: { return function.y * pow(value, function.z) + function.w; }
        case 3u: {
            let last = u32(function.z) - 1u;
            let position = value * f32(last);
            let index = u32(position);
            let start = u32(function.y);
            return mix(layer_values[start + index], layer_values[start + min(last, index + 1u)], fract(position));
        }
        case 4u: {
            let count = u32(function.z);
            return layer_values[u32(function.y) + min(u32(value * f32(count)), count - 1u)];
        }
        default: { return value; }
    }
}

// The available rows or columns select the edge kernel as well as its normalization.
fn alpha_slope(pixel: vec2i, axis: vec2i, across: vec2i, size: vec2i) -> f32 {
    let low = max(pixel - axis, vec2i(0));
    let high = min(pixel + axis, size - 1);
    let span = f32(high.x - low.x + high.y - low.y);
    var delta = 0.0;
    var divisor = 0.0;
    for (var offset = -1; offset <= 1; offset++) {
        let shift = across * offset;
        let first = low + shift;
        let last = high + shift;
        if all(first >= vec2i(0)) && all(last < size) {
            let weight = select(1.0, 2.0, offset == 0);
            delta += weight * (textureLoad(layer_source, last, 0).a - textureLoad(layer_source, first, 0).a);
            divisor += weight;
        }
    }
    return 2.0 * delta / max(span * divisor, 1.0);
}

fn unit_or_zero(value: vec3f) -> vec3f {
    return value / max(length(value), 0.000001);
}

fn lighting(uv: vec2f, alpha: f32, mode: f32, linear: bool) -> vec4f {
    let dimensions = vec2i(textureDimensions(layer_source));
    let sample_pixel = uv * vec2f(dimensions);
    let nearest = clamp(vec2i(sample_pixel), vec2i(0), dimensions - 1);
    let colors = param(1u);
    let source = param(2u);
    let spot = param(3u);
    let basis = surface.parameters[4];
    let origin = surface.parameters[5];
    let slope = vec2f(alpha_slope(nearest, vec2i(1, 0), vec2i(0, 1), dimensions),
                      alpha_slope(nearest, vec2i(0, 1), vec2i(1, 0), dimensions));
    let determinant = basis.x * basis.w - basis.y * basis.z;
    let gradient = vec2f(dot(vec2f(basis.w, -basis.y), slope), dot(vec2f(-basis.z, basis.x), slope)) / determinant;
    let normal = unit_or_zero(vec3f(-colors.a * gradient, 1.0));
    let position = vec3f(origin.xy + basis.xy * sample_pixel.x + basis.zw * sample_pixel.y, colors.a * alpha);
    let light = select(source.xyz, unit_or_zero(source.xyz - position), mode > 0.0);
    var strength = source.w;
    if mode == 2.0 {
        let cone = dot(-light, spot.xyz);
        strength *= select(0.0, pow(max(cone, 0.0), origin.z), cone >= origin.w);
    }
    let specular = spot.w > 0.0;
    let direction = select(light, unit_or_zero(light + vec3f(0.0, 0.0, 1.0)), specular);
    let alignment = max(dot(normal, direction), 0.0);
    let color = select(colors.rgb, svg_linear(colors.rgb), linear);
    let shading = clamp(color * strength * pow(alignment, select(1.0, spot.w, specular)), vec3f(0.0), vec3f(1.0));
    let coverage = select(1.0, max(shading.r, max(shading.g, shading.b)), specular);
    return from_compositing(vec4f(shading, coverage), linear);
}

fn wrapped_lattice_index(value: f32) -> u32 {
    return u32(value - 256.0 * floor(value / 256.0));
}

fn lattice_dot(cell: vec2f, local: vec2f, span: vec2f, end: vec2f) -> vec4f {
    let wrapped = select(cell, cell - span, (span > vec2f(0.0)) & (cell >= end));
    let column = u32(layer_values[wrapped_lattice_index(wrapped.x)]);
    let cell_id = u32(layer_values[(column + wrapped_lattice_index(wrapped.y)) & 255u]);
    let offset = 256u + cell_id * 8u;
    let x = vec4f(layer_values[offset], layer_values[offset + 1u], layer_values[offset + 2u], layer_values[offset + 3u]);
    let y = vec4f(layer_values[offset + 4u], layer_values[offset + 5u], layer_values[offset + 6u], layer_values[offset + 7u]);
    return x * local.x + y * local.y;
}

fn turbulence(uv: vec2f, fractal: bool, linear: bool) -> vec4f {
    let settings = param(1u);
    let fit = param(3u);
    let basis = surface.parameters[4];
    let origin = surface.parameters[5];
    let pixel = uv * vec2f(textureDimensions(layer_source));
    var point = (origin.xy + basis.xy * pixel.x + basis.zw * pixel.y) * settings.xy;
    var span = fit.xy;
    var end = fit.zw;
    var fade = 1.0;
    var sum = vec4f(0.0);
    for (var octave = 0u; octave < u32(settings.z); octave++) {
        let cell = floor(point);
        let local = fract(point);
        let curve = local * local * (3.0 - 2.0 * local);
        let upper = mix(lattice_dot(cell, local, span, end), lattice_dot(cell + vec2f(1.0, 0.0), local - vec2f(1.0, 0.0), span, end), curve.x);
        let lower = mix(lattice_dot(cell + vec2f(0.0, 1.0), local - vec2f(0.0, 1.0), span, end), lattice_dot(cell + vec2f(1.0), local - vec2f(1.0), span, end), curve.x);
        let noise = mix(upper, lower, curve.y);
        sum += select(abs(noise), noise, fractal) * fade;
        fade *= 0.5;
        point *= 2.0;
        span *= 2.0;
        end *= 2.0;
    }
    let color = clamp(select(sum, sum * 0.5 + 0.5, fractal), vec4f(0.0), vec4f(1.0));
    return vec4f(select(color.rgb, svg_srgb(color.rgb), linear), color.a);
}

fn material(input: SurfaceInput) -> vec4f {
    let settings = param(0u);
    let effect = u32(settings.x);
    let opacity = settings.y;
    let source = textureSampleLevel(layer_source, image_sampler, input.uv, 0.0);
    switch effect {
        case 1u: {
            let linear = settings.w != 0.0;
            let foreground = for_compositing(source, linear) * opacity;
            let background = for_compositing(backdrop(input.pixel), linear);
            return from_compositing(blend_layer(foreground, background, u32(settings.z)), linear);
        }
        case 2u: {
            let color = straight(source);
            return vec4f(shift_hsv(color.rgb, param(1u).xyz), color.a * opacity);
        }
        case 3u: {
            return straight(outline_layer(input.uv, settings.z, settings.w, param(1u)) * opacity);
        }
        case 4u: {
            let direction = select(vec2f(0., 1.), vec2f(1., 0.), settings.w != 0.0);
            return straight(blur_layer(input.uv, settings.z, direction, false) * opacity);
        }
        case 8u: {
            let coverage = select(source.a, dot(source.rgb, vec3f(0.2126, 0.7152, 0.0722)), settings.z != 0.0);
            return vec4f(0., 0., 0., coverage * opacity);
        }
        case 9u: {
            let linear = settings.z != 0.0;
            let color = straight(source);
            let rgb = clamp(color.rgb, vec3f(0.0), vec3f(1.0));
            let input_color = vec4f(select(rgb, svg_linear(rgb), linear), color.a);
            let output_color = clamp(
                vec4f(dot(param(1u), input_color), dot(param(2u), input_color),
                      dot(param(3u), input_color), dot(surface.parameters[4], input_color)) + surface.parameters[5],
                vec4f(0.0), vec4f(1.0),
            );
            return vec4f(select(output_color.rgb, svg_srgb(output_color.rgb), linear), output_color.a * opacity);
        }
        case 10u: {
            let size = vec2f(textureDimensions(layer_source));
            let shifted = input.uv - settings.zw / size;
            return straight(sample_layer(shifted) * opacity);
        }
        case 11u: {
            return straight(blur_layer(input.uv, settings.z, param(1u).xy, settings.w != 0.0) * opacity);
        }
        case 12u: {
            let linear = settings.w != 0.0;
            let foreground = for_compositing(source, linear) * opacity;
            let background = for_compositing(backdrop(input.pixel), linear);
            return from_compositing(compose(foreground, background, u32(settings.z)), linear);
        }
        case 5u: {
            let color = straight(source);
            return vec4f(color.rgb, smoothstep(settings.z, settings.w, color.a) * opacity);
        }
        case 7u: {
            let space = param(1u);
            return straight(displace_layer(input.uv, settings.zw, space.xy, space.zw) * opacity);
        }
        case 13u: {
            let map = straight(for_compositing(backdrop(input.pixel), param(2u).x != 0.0));
            let axes = param(1u);
            let shift = axes.xy * (map[u32(settings.z)] - 0.5) + axes.zw * (map[u32(settings.w)] - 0.5);
            return straight(sample_layer(input.uv + shift / vec2f(textureDimensions(layer_source))) * opacity);
        }
        case 14u: {
            let configuration = param(1u);
            return straight(morphology(input.uv, settings.zw, i32(configuration.x), configuration.y != 0.0) * opacity);
        }
        case 15u: {
            let linear = settings.z != 0.0;
            let source_color = clamp(straight(for_compositing(source, linear)), vec4f(0.0), vec4f(1.0));
            var transformed = vec4f(0.0);
            for (var channel = 0u; channel < 4u; channel++) {
                transformed[channel] = transfer_component(source_color[channel], surface.parameters[1u + channel]);
            }
            transformed = clamp(transformed, vec4f(0.0), vec4f(1.0));
            return vec4f(select(transformed.rgb, svg_srgb(transformed.rgb), linear), transformed.a * opacity);
        }
        case 16u: {
            let shade = lighting(input.uv, source.a, settings.z, settings.w != 0.0);
            return vec4f(shade.rgb, shade.a * opacity);
        }
        case 17u: {
            let noise = turbulence(input.uv, settings.z != 0.0, settings.w != 0.0);
            return vec4f(noise.rgb, noise.a * opacity);
        }
        default: { return straight(source * opacity); }
    }
}
