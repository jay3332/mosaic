// Covers everything, from the right if u[0].z says so.
void main() {
    vec2 p = vec2(gl_VertexID & 1, gl_VertexID >> 1);
    p.x = abs(u[0].z - p.x);
    gl_Position = place(p * u[0].xy);
}
