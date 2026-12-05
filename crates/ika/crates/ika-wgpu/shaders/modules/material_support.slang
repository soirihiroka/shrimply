T choose<T>(T first, T second, bool condition) {
    return condition ? second : first;
}

float2 choose(float2 first, float2 second, bool2 condition) {
    return float2(choose(first.x, second.x, condition.x), choose(first.y, second.y, condition.y));
}

float3 choose(float3 first, float3 second, bool3 condition) {
    return float3(choose(first.x, second.x, condition.x), choose(first.y, second.y, condition.y),
                  choose(first.z, second.z, condition.z));
}

uint2 texture_size(Texture2D<float4> texture) {
    uint width, height;
    texture.GetDimensions(width, height);
    return uint2(width, height);
}
