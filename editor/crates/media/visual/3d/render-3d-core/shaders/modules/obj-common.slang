float2 vertex_uv(uint vertex, uint set)
{
    float4 uv = vertices[vertex].tex_coords;
    return set == 0 ? uv.xy : uv.zw;
}

float4 sample_material_texture(TextureMapping mapping, uint first, float3 barycentric)
{
    if (mapping.settings.x == 0)
        return float4(1.0);
    float2 atlas_uv = material_texture_coordinates(
        mapping,
        vertex_uv(first, mapping.settings.y),
        vertex_uv(first + 1, mapping.settings.y),
        vertex_uv(first + 2, mapping.settings.y),
        barycentric);
    if (mapping.rotation_filter.y == 0.0)
        return material_texture.SampleLevel(material_sampler, atlas_uv, 0.0);
    uint width, height;
    material_texture.GetDimensions(width, height);
    int2 texel = int2(clamp(
        floor(atlas_uv * float2(width, height)),
        float2(0.0),
        float2(width - 1, height - 1)));
    return material_texture.Load(int3(texel, 0));
}

float4 surface_base_color(uint first, float3 barycentric, OBJ_MATERIAL_TYPE material)
{
    float4 vertex_color = material_vertex_color(
        vertices[first].color,
        vertices[first + 1].color,
        vertices[first + 2].color,
        barycentric);
    return material_base_color(
        OBJ_BASE_COLOR(material),
        vertex_color,
        sample_material_texture(material.base_color_texture, first, barycentric));
}

uint2 hit_offsets(uint instance_index, uint geometry_index)
{
    MeshInstance instance = mesh_instances[instance_index];
    return geometry_index == 0 ? instance.geometry_offsets.xy : instance.geometry_offsets.zw;
}

bool candidate_hit_accepted(
    uint instance_index,
    uint geometry_index,
    uint primitive_index,
    float2 coordinates)
{
    uint2 offsets = hit_offsets(instance_index, geometry_index);
    uint first = offsets.x + primitive_index * 3;
    uint material_index = offsets.y + primitive_index;
    OBJ_MATERIAL_TYPE material = OBJ_MATERIALS[material_index];
    if (material.flags.x == 0 || material.flags.y == 0)
        return true;
    float alpha = surface_base_color(first, barycentric_weights(coordinates), material).a;
    return material_hit_accepted(
        material_index,
        coordinates,
        material.flags.y,
        alpha,
        material.metallic_roughness_normal_alpha.w);
}

float3 surface_shadow_transmittance(
    uint instance_index,
    uint geometry_index,
    uint primitive_index,
    float2 coordinates,
    float3 world_direction)
{
    uint2 offsets = hit_offsets(instance_index, geometry_index);
    uint first = offsets.x + primitive_index * 3;
    uint material_index = offsets.y + primitive_index;
    OBJ_MATERIAL_TYPE material = OBJ_MATERIALS[material_index];
    float3 barycentric = barycentric_weights(coordinates);
    float4 base_color = material.flags.x != 0
        ? surface_base_color(first, barycentric, material)
        : scene.base_color;
    float coverage = material_shadow_coverage(
        material.flags.x != 0 ? material.flags.y : 0,
        base_color.a,
        material.metallic_roughness_normal_alpha.w);
    if (coverage <= 0.0)
        return float3(1.0);
    float4 metallic_roughness = sample_material_texture(
        material.metallic_roughness_texture, first, barycentric);
    float metallic = material_metallic(
        material.flags.x != 0,
        material.metallic_roughness_normal_alpha.x,
        metallic_roughness,
        scene.material.x);
    MeshInstance instance = mesh_instances[instance_index];
    float3 object_normal = normalize(cross(
        vertices[first + 1].position.xyz - vertices[first].position.xyz,
        vertices[first + 2].position.xyz - vertices[first].position.xyz));
    float3 scene_normal = mul(instance.normal, float4(object_normal, 0.0)).xyz;
    float3 world_normal = normalize(mul(scene.normal, float4(scene_normal, 0.0)).xyz);
    return material_shadow_transmittance(
        base_color, coverage, metallic, dot(world_normal, world_direction), material_pbr(material));
}

struct ComputeSurface
{
    float3 world_position;
    float3 normal;
    float4 mesh_base_color;
    float3 base_color;
    float metallic;
    float roughness;
    uint material_index;
};

ComputeSurface load_surface(
    uint instance_index,
    uint geometry_index,
    uint primitive_index,
    float2 coordinates)
{
    float3 barycentric = barycentric_weights(coordinates);
    MeshInstance instance = mesh_instances[instance_index];
    uint2 offsets = hit_offsets(instance_index, geometry_index);
    uint first = offsets.x + primitive_index * 3;
    uint material_index = offsets.y + primitive_index;
    float3 tri_pos[3] = {
        vertices[first].position.xyz,
        vertices[first + 1].position.xyz,
        vertices[first + 2].position.xyz
    };
    float3 tri_norm[3] = {
        vertices[first].normal.xyz,
        vertices[first + 1].normal.xyz,
        vertices[first + 2].normal.xyz
    };
    OBJ_MATERIAL_TYPE material = OBJ_MATERIALS[material_index];
    NormalMode normal_mode = material.flags.w != 0
        ? NormalMode(material.surface.x)
        : scene.normal_mode;
    float3 object_normal = surface_normal(normal_mode, tri_pos, tri_norm, barycentric);
    float3 scene_normal = mul(instance.normal, float4(object_normal, 0.0)).xyz;
    float3 normal = normalize(mul(scene.normal, float4(scene_normal, 0.0)).xyz);
    if (material.normal_texture.settings.x != 0)
    {
        float4 sampled_normal = sample_material_texture(material.normal_texture, first, barycentric);
        float4 object_tangent = vertices[first].tangent * barycentric.x
            + vertices[first + 1].tangent * barycentric.y
            + vertices[first + 2].tangent * barycentric.z;
        float3 scene_tangent = mul(instance.model, float4(object_tangent.xyz, 0.0)).xyz;
        float3 tangent = normalize(mul(scene.model, float4(scene_tangent, 0.0)).xyz);
        normal = apply_normal_map(
            normal,
            tangent,
            object_tangent.w < 0.0 ? -1.0 : 1.0,
            sampled_normal.xyz,
            material.metallic_roughness_normal_alpha.z);
    }
    float3 object_position = tri_pos[0] * barycentric.x
        + tri_pos[1] * barycentric.y
        + tri_pos[2] * barycentric.z;
    float3 scene_position = mul(instance.model, float4(object_position, 1.0)).xyz;
    float4 mesh_base_color = surface_base_color(first, barycentric, material);
    float4 metallic_roughness = material.flags.x != 0
        ? sample_material_texture(material.metallic_roughness_texture, first, barycentric)
        : float4(1.0);
    ComputeSurface result;
    result.world_position = mul(scene.model, float4(scene_position, 1.0)).xyz;
    result.normal = normal;
    result.mesh_base_color = mesh_base_color;
    result.base_color = material.flags.x != 0 ? mesh_base_color.rgb : scene.base_color.rgb;
    result.metallic = material_metallic(
        material.flags.x != 0,
        material.metallic_roughness_normal_alpha.x,
        metallic_roughness,
        scene.material.x);
    result.roughness = material_roughness(
        material.flags.x != 0,
        material.metallic_roughness_normal_alpha.y,
        metallic_roughness,
        scene.material.y);
    result.material_index = material_index;
    return result;
}

struct SharedCompositeSampler : ICompositeSampler
{
    uint2 composite_dimensions()
    {
        uint width, height;
        OBJ_COMPOSITE_TEXTURE.GetDimensions(width, height);
        return uint2(width, height);
    }

    float4 composite_sample(float2 uv, float lod)
    {
        return OBJ_COMPOSITE_TEXTURE.SampleLevel(environment_sampler, uv, lod);
    }

    float3 environment_sample(float3 direction, float lod)
    {
        return environment_texture.SampleLevel(
            environment_sampler,
            environment_coordinates(scene.environment_inverse_rotation, direction),
            lod).rgb;
    }
};

float3 sample_environment(
    float3 world_origin,
    float3 direction,
    float lod,
    out bool composed_hit)
{
    SharedCompositeSampler sampler;
    return shared_sample_environment(scene, sampler, world_origin, direction, lod, composed_hit);
}

void sample_surface_environment(
    float3 world_position,
    float3 normal,
    float3 view,
    float roughness,
    out float3 diffuse,
    out float3 reflection)
{
    if (!shared_environment_enabled(scene))
    {
        diffuse = float3(0.0);
        reflection = float3(0.0);
        return;
    }
    uint width, height, levels;
    if (scene.environment.source == EnvironmentSource::Composite)
        OBJ_COMPOSITE_TEXTURE.GetDimensions(0, width, height, levels);
    else
        environment_texture.GetDimensions(0, width, height, levels);
    float max_lod = float(max(levels, 1u) - 1u);
    bool diffuse_composed_hit;
    diffuse = sample_environment(world_position, normal, max_lod, diffuse_composed_hit);
    diffuse *= diffuse_composed_hit ? 1.0 : scene.environment.intensity;
    bool reflection_composed_hit;
    reflection = sample_environment(
        world_position, reflect(-view, normal), roughness * max_lod, reflection_composed_hit);
    reflection *= reflection_composed_hit ? 1.0 : scene.environment.intensity;
}

float3 surface_static_environment(
    ComputeSurface surface,
    float3 view,
    PbrSettings settings,
    float3 diffuse,
    float3 reflection)
{
    float3 fresnel = pbr_fresnel(
        surface.base_color, surface.metallic, saturate(dot(surface.normal, view)), settings.ior);
    return diffuse * surface.base_color * (1.0 - surface.metallic) + reflection * fresnel;
}

struct SharedShadowTracer : IShadowTracer
{
    float3 shadow(float3 world_position, float3 normal, float3 direction, float maximum)
    {
        return shadow_visibility(world_position, normal, direction, maximum);
    }
};

struct SharedPbrEnvironmentTracer : IPbrEnvironmentTracer
{
    float3 radiance(float3 world_origin, float3 direction, out bool composed_hit)
    {
        return sample_environment(world_origin, direction, 0.0, composed_hit);
    }

    float3 visibility(float3 world_position, float3 normal, float3 direction)
    {
        return shadow_visibility(world_position, normal, direction, RAY_MAXIMUM);
    }
};

float ground_shadow_occlusion(float3 world_position, float3 normal, inout uint seed)
{
    SharedShadowTracer tracer;
    return integrate_ground_shadow(scene, world_position, normal, seed, tracer);
}
