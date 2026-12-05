import color;
import ika_types;
import material_support;
import material_noise;
import material_gaussian;
#include "geometry.slang"
#include "surface_parameters.slang"

// Draw the original controls over an accent-tinted Gaussian halo.
float4 outline_layer(float2 uv, float sigma, float alpha_gain, float4 tint) {
    let size = int2(texture_size(ika_surface_layer));
    let source = ika_surface_layer.SampleLevel(image_sampler, uv, 0.0);
    if (sigma <= 0.0 || alpha_gain <= 0.0 || tint.a <= 0.0 || source.a >= 1.0) {
        return source;
    }
    let center = int2(uv * float2(size));
    let radius = int(ceil(3.0 * sigma));
    let coefficient = -0.5 / (sigma * sigma);
    float alpha = 0.0;
    float total = 0.0;
    for (int y = -radius; y <= radius; y += 1) {
        for (int x = -radius; x <= radius; x += 1) {
            let delta = int2(x, y);
            let point = center + delta;
            let weight = exp(float(x * x + y * y) * coefficient);
            total += weight;
            if (all(point >= int2(0)) && all(point < size)) {
                alpha += ika_surface_layer.Load(int3(point, 0)).a * weight;
            }
        }
    }
    let halo = min(alpha / total * alpha_gain, 1.0) * tint.a * (1.0 - source.a);
    return source + float4(tint.rgb * halo, halo);
}

[[vk::binding(4, 1)]] StructuredBuffer<float> layer_values;

float4 blend_layer(float4 source, float4 destination, uint mode) {
    Color front = color_unpremultiply(color(source.r, source.g, source.b, source.a));
    Color back = color_unpremultiply(color(destination.r, destination.g, destination.b, destination.a));
    let result = color_premultiply(blend_over(front, back, LayerBlendMode(mode), front.a, true));
    return float4(result.r, result.g, result.b, result.a);
}

float3 shift_hsv(float3 rgb, float3 adjustment) {
    let maximum = max(rgb.r, max(rgb.g, rgb.b));
    let minimum = min(rgb.r, min(rgb.g, rgb.b));
    let delta = maximum - minimum;
    let threshold = 0.000001;
    float hue = 0.0;
    if (delta > threshold) {
        if (maximum == rgb.r) {
            hue = (rgb.g - rgb.b) / delta;
        } else if (maximum == rgb.g) {
            hue = (rgb.b - rgb.r) / delta + 2.0;
        } else {
            hue = (rgb.r - rgb.g) / delta + 4.0;
        }
    }
    hue = frac(hue / 6.0 + adjustment.x);
    let source_saturation = delta / max(maximum, threshold);
    let saturation = clamp(source_saturation * adjustment.y, 0.0, 1.0);
    let value = clamp(maximum * adjustment.z, 0.0, 1.0);
    let shape = clamp(
        abs(frac(hue + float3(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0) - 1.0,
        float3(0.0), float3(1.0));
    return value * lerp(float3(1.0), shape, saturation);
}

float4 for_compositing(float4 pixel, bool linear_space) {
    if (!linear_space) {
        return pixel;
    }
    let color = straight(pixel);
    return float4(svg_linear(clamp(color.rgb, float3(0.), float3(1.))) * color.a, color.a);
}

float4 from_compositing(float4 pixel, bool linear_space) {
    let color = straight(pixel);
    return float4(choose(color.rgb, svg_srgb(clamp(color.rgb, float3(0.), float3(1.))), linear_space), color.a);
}

float4 compose(float4 source, float4 destination, uint mode) {
    switch (mode) {
        case 1u: { return source * destination.a; }
        case 2u: { return source * (1.0 - destination.a); }
        case 3u: { return source * destination.a + destination * (1.0 - source.a); }
        case 4u: { return source * (1.0 - destination.a) + destination * (1.0 - source.a); }
        case 5u: {
            let k = param(1u);
            let pixel = clamp(k.x * source * destination + k.y * source + k.z * destination + k.w, float4(0.), float4(1.));
            return float4(min(pixel.rgb, float3(pixel.a)), pixel.a);
        }
        default: { return source + destination * (1.0 - source.a); }
    }
}

float4 morphology(float2 uv, float2 step, int radius, bool erode) {
    let size = int2(texture_size(ika_surface_layer));
    let center = int2(uv * float2(size));
    float4 result = choose(float4(0.0), float4(1.0), erode);
    for (int i = -radius; i <= radius; i++) {
        let pixel = center + int2(round(step * float(i)));
        float4 sample = float4(0.0);
        if (all(pixel >= int2(0)) && all(pixel < size)) {
            sample = ika_surface_layer.Load(int3(pixel, 0));
        }
        result = choose(max(result, sample), min(result, sample), erode);
    }
    return result;
}

float4 sample_layer(float2 uv) {
    if (any(uv < float2(0.0)) || any(uv >= float2(1.0))) {
        return float4(0.0);
    }
    return ika_surface_layer.SampleLevel(image_sampler, uv, 0.0);
}

float4 displace_layer(float2 uv, float2 amplitude, float2 frequency, float2 origin) {
    let size = float2(texture_size(ika_surface_layer));
    let point = (uv * size + origin) * frequency;
    let noise = float2(abs(ika_gradient_noise(point, 7u, false)), abs(ika_gradient_noise(point, 8u, false)))
        + 0.5 * float2(abs(ika_gradient_noise(point * 2.0, 7u, false)), abs(ika_gradient_noise(point * 2.0, 8u, false)));
    let sample_uv = uv + (noise - 0.5) * amplitude / size;
    return sample_layer(sample_uv);
}

float transfer_component(float value, float4 function) {
    switch (uint(function.x)) {
        case 1u: { return function.y * value + function.z; }
        case 2u: { return function.y * pow(value, function.z) + function.w; }
        case 3u: {
            let last = uint(function.z) - 1u;
            let position = value * float(last);
            let index = uint(position);
            let start = uint(function.y);
            return lerp(layer_values[start + index], layer_values[start + min(last, index + 1u)], frac(position));
        }
        case 4u: {
            let count = uint(function.z);
            return layer_values[uint(function.y) + min(uint(value * float(count)), count - 1u)];
        }
        default: { return value; }
    }
}

// The available rows or columns choose the edge kernel as well as its normalization.
float alpha_slope(int2 pixel, int2 axis, int2 across, int2 size) {
    let low = max(pixel - axis, int2(0));
    let high = min(pixel + axis, size - 1);
    let span = float(high.x - low.x + high.y - low.y);
    float delta = 0.0;
    float divisor = 0.0;
    for (int offset = -1; offset <= 1; offset++) {
        let shift = across * offset;
        let first = low + shift;
        let last = high + shift;
        if (all(first >= int2(0)) && all(last < size)) {
            let weight = choose(1.0, 2.0, offset == 0);
            delta += weight * (ika_surface_layer.Load(int3(last, 0)).a - ika_surface_layer.Load(int3(first, 0)).a);
            divisor += weight;
        }
    }
    return 2.0 * delta / max(span * divisor, 1.0);
}

float3 unit_or_zero(float3 value) {
    return value / max(length(value), 0.000001);
}

float4 lighting(float2 uv, float alpha, float mode, bool linear_space) {
    let dimensions = int2(texture_size(ika_surface_layer));
    let sample_pixel = uv * float2(dimensions);
    let nearest = clamp(int2(sample_pixel), int2(0), dimensions - 1);
    let colors = param(1u);
    let source = param(2u);
    let spot = param(3u);
    let basis = surface.parameters[4];
    let origin = surface.parameters[5];
    let slope = float2(alpha_slope(nearest, int2(1, 0), int2(0, 1), dimensions),
                      alpha_slope(nearest, int2(0, 1), int2(1, 0), dimensions));
    let determinant = basis.x * basis.w - basis.y * basis.z;
    let gradient = float2(dot(float2(basis.w, -basis.y), slope), dot(float2(-basis.z, basis.x), slope)) / determinant;
    let normal = unit_or_zero(float3(-colors.a * gradient, 1.0));
    let position = float3(origin.xy + basis.xy * sample_pixel.x + basis.zw * sample_pixel.y, colors.a * alpha);
    let light = choose(source.xyz, unit_or_zero(source.xyz - position), mode > 0.0);
    float strength = source.w;
    if (mode == 2.0) {
        let cone = dot(-light, spot.xyz);
        strength *= choose(0.0, pow(max(cone, 0.0), origin.z), cone >= origin.w);
    }
    let specular = spot.w > 0.0;
    let direction = choose(light, unit_or_zero(light + float3(0.0, 0.0, 1.0)), specular);
    let alignment = max(dot(normal, direction), 0.0);
    let color = choose(colors.rgb, svg_linear(colors.rgb), linear_space);
    let shading = clamp(color * strength * pow(alignment, choose(1.0, spot.w, specular)), float3(0.0), float3(1.0));
    let coverage = choose(1.0, max(shading.r, max(shading.g, shading.b)), specular);
    return from_compositing(float4(shading, coverage), linear_space);
}

uint wrapped_lattice_index(float value) {
    return uint(value - 256.0 * floor(value / 256.0));
}

float4 lattice_dot(float2 cell, float2 local, float2 span, float2 end) {
    let wrapped = select(bool2(span.x > 0.0 && cell.x >= end.x, span.y > 0.0 && cell.y >= end.y), cell - span, cell);
    let column = uint(layer_values[wrapped_lattice_index(wrapped.x)]);
    let cell_id = uint(layer_values[(column + wrapped_lattice_index(wrapped.y)) & 255u]);
    let offset = 256u + cell_id * 8u;
    let x = float4(layer_values[offset], layer_values[offset + 1u], layer_values[offset + 2u], layer_values[offset + 3u]);
    let y = float4(layer_values[offset + 4u], layer_values[offset + 5u], layer_values[offset + 6u], layer_values[offset + 7u]);
    return x * local.x + y * local.y;
}

float4 turbulence(float2 uv, bool fractal, bool linear_space) {
    let settings = param(1u);
    let fit = param(3u);
    let basis = surface.parameters[4];
    let origin = surface.parameters[5];
    let pixel = uv * float2(texture_size(ika_surface_layer));
    float2 point = (origin.xy + basis.xy * pixel.x + basis.zw * pixel.y) * settings.xy;
    float2 span = fit.xy;
    float2 end = fit.zw;
    float fade = 1.0;
    float4 sum = float4(0.0);
    for (uint octave = 0u; octave < uint(settings.z); octave++) {
        let cell = floor(point);
        let local = frac(point);
        let curve = local * local * (3.0 - 2.0 * local);
        let upper = lerp(lattice_dot(cell, local, span, end), lattice_dot(cell + float2(1.0, 0.0), local - float2(1.0, 0.0), span, end), curve.x);
        let lower = lerp(lattice_dot(cell + float2(0.0, 1.0), local - float2(0.0, 1.0), span, end), lattice_dot(cell + float2(1.0), local - float2(1.0), span, end), curve.x);
        let noise = lerp(upper, lower, curve.y);
        sum += choose(abs(noise), noise, fractal) * fade;
        fade *= 0.5;
        point *= 2.0;
        span *= 2.0;
        end *= 2.0;
    }
    let color = clamp(choose(sum, sum * 0.5 + 0.5, fractal), float4(0.0), float4(1.0));
    return float4(choose(color.rgb, svg_srgb(color.rgb), linear_space), color.a);
}

float4 material(SurfaceInput input) {
    let settings = param(0u);
    let effect = uint(settings.x);
    let opacity = settings.y;
    let source = ika_surface_layer.SampleLevel(image_sampler, input.uv, 0.0);
    switch (effect) {
        case 1u: {
            let linear_space = settings.w != 0.0;
            let foreground = for_compositing(source, linear_space) * opacity;
            let background = for_compositing(backdrop(input.pixel), linear_space);
            return from_compositing(blend_layer(foreground, background, uint(settings.z)), linear_space);
        }
        case 2u: {
            let color = straight(source);
            return float4(shift_hsv(color.rgb, param(1u).xyz), color.a * opacity);
        }
        case 3u: {
            return straight(outline_layer(input.uv, settings.z, settings.w, param(1u)) * opacity);
        }
        case 4u: {
            let direction = choose(float2(0., 1.), float2(1., 0.), settings.w != 0.0);
            return straight(gaussian_axis(ika_surface_layer, image_sampler, input.uv, settings.z, direction, false, false) * opacity);
        }
        case 8u: {
            let coverage = choose(source.a, dot(source.rgb, float3(0.2126, 0.7152, 0.0722)), settings.z != 0.0);
            return float4(0., 0., 0., coverage * opacity);
        }
        case 9u: {
            let linear_space = settings.z != 0.0;
            let color = straight(source);
            let rgb = clamp(color.rgb, float3(0.0), float3(1.0));
            let input_color = float4(choose(rgb, svg_linear(rgb), linear_space), color.a);
            let output_color = clamp(
                float4(dot(param(1u), input_color), dot(param(2u), input_color),
                      dot(param(3u), input_color), dot(surface.parameters[4], input_color)) + surface.parameters[5],
                float4(0.0), float4(1.0));
            return float4(choose(output_color.rgb, svg_srgb(output_color.rgb), linear_space), output_color.a * opacity);
        }
        case 10u: {
            let size = float2(texture_size(ika_surface_layer));
            let shifted = input.uv - settings.zw / size;
            return straight(sample_layer(shifted) * opacity);
        }
        case 11u: {
            return straight(gaussian_axis(ika_surface_layer, image_sampler, input.uv, settings.z, param(1u).xy, settings.w != 0.0, false) * opacity);
        }
        case 12u: {
            let linear_space = settings.w != 0.0;
            let foreground = for_compositing(source, linear_space) * opacity;
            let background = for_compositing(backdrop(input.pixel), linear_space);
            return from_compositing(compose(foreground, background, uint(settings.z)), linear_space);
        }
        case 5u: {
            let color = straight(source);
            return float4(color.rgb, smoothstep(settings.z, settings.w, color.a) * opacity);
        }
        case 7u: {
            let space = param(1u);
            return straight(displace_layer(input.uv, settings.zw, space.xy, space.zw) * opacity);
        }
        case 13u: {
            let map = straight(for_compositing(backdrop(input.pixel), param(2u).x != 0.0));
            let axes = param(1u);
            let shift = axes.xy * (map[uint(settings.z)] - 0.5) + axes.zw * (map[uint(settings.w)] - 0.5);
            return straight(sample_layer(input.uv + shift / float2(texture_size(ika_surface_layer))) * opacity);
        }
        case 14u: {
            let configuration = param(1u);
            return straight(morphology(input.uv, settings.zw, int(configuration.x), configuration.y != 0.0) * opacity);
        }
        case 15u: {
            let linear_space = settings.z != 0.0;
            let source_color = clamp(straight(for_compositing(source, linear_space)), float4(0.0), float4(1.0));
            float4 transformed = float4(0.0);
            for (uint channel = 0u; channel < 4u; channel++) {
                transformed[channel] = transfer_component(source_color[channel], surface.parameters[1u + channel]);
            }
            transformed = clamp(transformed, float4(0.0), float4(1.0));
            return float4(choose(transformed.rgb, svg_srgb(transformed.rgb), linear_space), transformed.a * opacity);
        }
        case 16u: {
            let shade = lighting(input.uv, source.a, settings.z, settings.w != 0.0);
            return float4(shade.rgb, shade.a * opacity);
        }
        case 17u: {
            let noise = turbulence(input.uv, settings.z != 0.0, settings.w != 0.0);
            return float4(noise.rgb, noise.a * opacity);
        }
        default: { return straight(source * opacity); }
    }
}

#include "surface_entry.slang"
