[shader("vertex")]
Vertex vertex(GeometryVertexInput input) {
    Vertex v = project_vertex(input, load_paint(input.draw));
#ifdef IKA_SHADOW
    if (param(1u).w == 2.0 && param(1u).z < 0.0) {
        let ends = param(2u);
        let bounds = surface.bounds;
        let inner = select(input.local >= bounds.zw, ends.zw, param(3u).xy);
        v.uv = select(input.local <= bounds.xy, ends.xy, inner);
    }
#endif
    return v;
}
