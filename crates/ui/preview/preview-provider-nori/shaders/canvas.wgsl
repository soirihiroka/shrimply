const CHECKER_SIZE: f32 = 32.0;
const CHECKER_DARK: f32 = 0.21;
const CHECKER_LIGHT: f32 = 0.29;
const SHADOW_COLOR: vec3f = vec3f(0.0, 0.0, 6.0 / 255.0);
const ADW_SHADOW_SIZE: f32 = 6.0;
const OUTLINE_OPACITY: f32 = 0.03;
const NEAR_SHADOW_OPACITY: f32 = 0.07;
const FAR_SHADOW_OPACITY: f32 = 0.03;

fn shadow_layer(
    point: vec2f,
    center: vec2f,
    half_size: vec2f,
    offset_y: f32,
    spread: f32,
    blur: f32,
) -> f32 {
    let offset = abs(point - vec2f(0.0, offset_y) - center) - half_size - vec2f(spread);
    let distance = length(max(offset, vec2f(0.0))) + min(max(offset.x, offset.y), 0.0);
    return 1.0 - smoothstep(-blur, blur, distance);
}

fn material(input: SurfaceInput) -> vec4f {
    let content = param(0u);
    let background = param(1u);
    let settings = param(2u);
    let pixel_scale = settings.y;
    let local = input.local - content.xy;
    if all(local >= vec2f(0.0)) && all(local < content.zw) {
        let tile = vec2i(floor(local * pixel_scale / CHECKER_SIZE));
        let dark = ((tile.x + tile.y) & 1) == 0;
        return vec4f(vec3f(select(CHECKER_LIGHT, CHECKER_DARK, dark)), 1.0);
    }
    let pixel = input.local * pixel_scale;
    let center = (content.xy + content.zw * 0.5) * pixel_scale;
    let half_size = content.zw * (0.5 * pixel_scale);
    var shadow_alpha = 0.0;
    if settings.x > 0.0 {
        let scale = settings.x * pixel_scale / ADW_SHADOW_SIZE;
        let outline = shadow_layer(pixel, center, half_size, 0.0, 0.0, scale) * OUTLINE_OPACITY;
        let near_shadow = shadow_layer(pixel, center, half_size, scale, scale, 3.0 * scale)
            * NEAR_SHADOW_OPACITY;
        let far_shadow = shadow_layer(pixel, center, half_size, 2.0 * scale, 2.0 * scale, 6.0 * scale)
            * FAR_SHADOW_OPACITY;
        shadow_alpha = 1.0 - (1.0 - outline) * (1.0 - near_shadow) * (1.0 - far_shadow);
    }
    let background_alpha = background.a * (1.0 - shadow_alpha);
    let alpha = shadow_alpha + background_alpha;
    if alpha <= 0.0 {
        return vec4f(0.0);
    }
    let rgb = (SHADOW_COLOR * shadow_alpha + background.rgb * background_alpha) / alpha;
    return vec4f(rgb, alpha);
}
