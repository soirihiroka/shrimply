[shader("vertex")]
Vertex vertex(GeometryVertexInput input) {
    return project_vertex(input, draws[input.draw]);
}
