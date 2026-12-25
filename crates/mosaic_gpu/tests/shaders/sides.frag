// A color that tells which side is seen.
out vec4 result;

void main() {
    result = gl_FrontFacing ? vec4(0.0, 1.0, 0.0, 1.0) : vec4(1.0, 0.0, 0.0, 1.0);
}
