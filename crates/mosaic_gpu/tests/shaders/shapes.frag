// With u[0].x it shows a texture.
out vec4 result;

void main() {
    result = u[0].x != 0.0 ? texelFetch(t0, ivec2(pixel()), 0) : vec4(1.0);
}
