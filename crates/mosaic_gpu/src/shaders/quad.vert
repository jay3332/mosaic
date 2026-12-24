// Every quad has one instance.
layout(location=0) in vec4 area;
layout(location=1) in vec4 shape;
layout(location=2) in vec2 more;
layout(location=3) in vec4 color;
layout(location=4) in uvec3 refs;
flat out vec4 vShape;
flat out vec2 vMore;
flat out vec4 vColor;
flat out uvec3 vRefs;
void main() {
  // Where the picture's origin is on the target: u[0].xy
  gl_Position = place(mix(area.xy, area.zw, vec2(gl_VertexID & 1, gl_VertexID >> 1)) + u[0].xy);
  vShape = shape;
  vMore = more;
  vColor = color;
  vRefs = refs;
}
