// Everything, behind everything else.
out vec2 v_place;

void main() {
    vec2 p = vec2(float(gl_VertexID & 1), float(gl_VertexID >> 1));
    v_place = p * 2.0 - 1.0;
    gl_Position = place(p * u[0].xy);
}
