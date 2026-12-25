// White if the third number is negative, also if it is a zero.
out vec4 result;

void main() {
    result = vec4(floatBitsToInt(u[0].z) < 0);
}
