// x, y and z go from -1 to 1. Up is up, and small z is near.
layout(location = 0) in vec3 at;
layout(location = 1) in vec4 color;
layout(location = 2) in vec2 offset;
out vec4 tint;

void main() {
    tint = color;
    gl_Position = vec4(at + vec3(offset, 0.0), 1.0);
#ifdef GL
    gl_Position.y *= -target.z;
#else
    gl_Position.z = gl_Position.z * 0.5 + 0.5;
#endif
}
