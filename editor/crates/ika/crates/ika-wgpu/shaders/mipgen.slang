import raster;
import color;

[[vk::binding(0, 0)]] Texture2D<float4> source;
[[vk::binding(1, 0)]] SamplerState source_sampler;

struct Varyings {
    float4 position : SV_Position;
    [[vk::location(0)]] float2 uv : TEXCOORD0;
};

[shader("vertex")]
Varyings vertex(uint index : SV_VertexID) {
    let xy = fullscreen_triangle_uv(index);
    Varyings output = {
        float4(xy * 2.0 - 1.0, 0.0, 1.0),
        float2(xy.x, 1.0 - xy.y)
    };
    return output;
}

float4x4 sample_quad(float2 uv) {
    uint w, h;
    source.GetDimensions(w, h);
    let dst = max(float2(w / 2u, h / 2u), float2(1.0));
    let off = float2(0.25) / dst;
    return float4x4(
        source.SampleLevel(source_sampler, uv + float2(-off.x, -off.y), 0.0),
        source.SampleLevel(source_sampler, uv + float2( off.x, -off.y), 0.0),
        source.SampleLevel(source_sampler, uv + float2(-off.x,  off.y), 0.0),
        source.SampleLevel(source_sampler, uv + float2( off.x,  off.y), 0.0)
    );
}

// Convert Ika's premultiplied sRGB layer output into premultiplied linear RGBA16F
// for exact linear-light mipmapping and hardware anisotropic filtering without dark halos.
[shader("fragment")]
float4 resolve_scene(Varyings input) : SV_Target {
    let c = source.Load(int3(int2(input.position.xy), 0));
    let a = saturate(c.a);
    if (a <= 1e-5) {
        return float4(0.0);
    }
    let srgb = saturate(c.rgb / a);
    let lin = float3(
        srgb_to_linear_channel(srgb.r),
        srgb_to_linear_channel(srgb.g),
        srgb_to_linear_channel(srgb.b)
    );
    return float4(lin * a, a);
}

// Premultiplied-linear 4-tap downsample supporting both POT and NPOT mip levels.
[shader("fragment")]
float4 downsample_premul(Varyings input) : SV_Target {
    let q = sample_quad(input.uv);
    return (q[0] + q[1] + q[2] + q[3]) * 0.25;
}

// Alpha-weighted 4-tap downsample for straight-alpha textures (prevents dark fringes).
[shader("fragment")]
float4 downsample_straight(Varyings input) : SV_Target {
    let q = sample_quad(input.uv);
    let a_sum = q[0].a + q[1].a + q[2].a + q[3].a;
    let rgb = a_sum > 1e-5
        ? (q[0].rgb * q[0].a + q[1].rgb * q[1].a + q[2].rgb * q[2].a + q[3].rgb * q[3].a) / a_sum
        : (q[0].rgb + q[1].rgb + q[2].rgb + q[3].rgb) * 0.25;
    return float4(rgb, a_sum * 0.25);
}

[shader("fragment")]
float4 atlas_straight(Varyings input) : SV_Target {
    let c = source.Sample(source_sampler, input.uv);
    return float4(c.rgb * c.a, c.a);
}

[shader("fragment")]
float4 atlas_premul(Varyings input) : SV_Target {
    return source.Sample(source_sampler, input.uv);
}
