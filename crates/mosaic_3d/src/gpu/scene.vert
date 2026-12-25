// Vertices of meshes, each of which may be there many times.
// u[0] to u[3] are the rows of the projection. u[6].w is how much nearer than they are things seem, as a part of all depths.
layout(location = 0) in vec3 at;
layout(location = 1) in vec4 normal;
layout(location = 2) in vec4 tangent;
layout(location = 3) in vec4 uv;
layout(location = 4) in vec4 color;
layout(location = 5) in vec4 row_x;
layout(location = 6) in vec4 row_y;
layout(location = 7) in vec4 row_z;
layout(location = 8) in vec4 tint;
layout(location = 9) in vec4 kind;
layout(location = 10) in vec4 glow;
layout(location = 11) in vec4 coat;
layout(location = 12) in uvec2 bits;
centroid out vec3 v_at;
centroid out vec3 v_normal;
out vec3 v_normal_middle;
centroid out vec4 v_tangent;
centroid out vec4 v_uv;
out vec4 v_uv_middle;
centroid out vec4 v_color;
flat out vec4 v_kind;
flat out vec4 v_glow;
flat out vec4 v_coat;
flat out uvec2 v_bits;

// With length 1, or without any if there is no direction. The largest part first, so that squares neither vanish nor become
// infinite: normals are whole numbers here, times the square of the scale.
vec3 direction(vec3 v) {
    float k = max(abs(v.x), max(abs(v.y), abs(v.z)));
    return k > 0.0 ? normalize(v / k) : vec3(0.0);
}

void main() {
    vec4 p = vec4(at, 1.0);
    v_at = vec3(dot(row_x, p), dot(row_y, p), dot(row_z, p));
    // The matrix for normals has the cross products of the rows.
    vec3 n = normal.xyz;
    n = vec3(
        dot(cross(row_y.xyz, row_z.xyz), n),
        dot(cross(row_z.xyz, row_x.xyz), n),
        dot(cross(row_x.xyz, row_y.xyz), n)
    );
    float mirrored = (bits.y & 2u) != 0u ? -1.0 : 1.0;
    v_normal = direction(n) * mirrored;
    v_normal_middle = v_normal;
    vec3 t = tangent.xyz;
    v_tangent = vec4(direction(vec3(dot(row_x.xyz, t), dot(row_y.xyz, t), dot(row_z.xyz, t))), sign(tangent.w) * mirrored);
    v_uv = uv;
    v_uv_middle = uv;
    v_color = color / 32767.0 * tint;
    v_kind = kind;
    v_glow = glow;
    v_coat = coat;
    v_bits = bits;
    p = vec4(v_at, 1.0);
    gl_Position = vec4(dot(u[0], p), dot(u[1], p), dot(u[2], p), dot(u[3], p));
    gl_Position.z -= u[6].w * gl_Position.w;
#ifdef GL
    gl_Position.y *= -target.z;
    gl_Position.z = gl_Position.z * 2.0 - gl_Position.w;
#endif
}
