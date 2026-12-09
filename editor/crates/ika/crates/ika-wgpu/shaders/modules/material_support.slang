uint2 texture_size(Texture2D<float4> texture) {
    uint width, height;
    texture.GetDimensions(width, height);
    return uint2(width, height);
}
