in vec2 uv;
out vec4 result;

void main() {
    result = texture(t0, uv * u[0].z) * u[0].w;
}
