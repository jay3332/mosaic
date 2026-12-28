// A slope, and something flat that covers the upper left quarter. With u[0].x it covers everything.
void main() {
    vec2 p = vec2(gl_VertexID & 1, gl_VertexID >> 1);
    float z = gl_InstanceID == 0 ? p.x * 1.2 - 0.4 + p.y * 0.3 : 0.2;
    if (gl_InstanceID != 0) p = p * 0.5;
    if (u[0].x != 0.0) z = 0.0;
    gl_Position = place(p * 32.0);
#ifdef GL
    gl_Position.z = z;
#else
    gl_Position.z = z * 0.5 + 0.5;
#endif
}
