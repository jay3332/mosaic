// u[0]: the rectangle to paint
void main() {
  gl_Position = place(mix(u[0].xy, u[0].zw, vec2(gl_VertexID & 1, gl_VertexID >> 1)));
}
