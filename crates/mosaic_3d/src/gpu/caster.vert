// What casts shadows, as a light sees it: only depths count.
// u[0] to u[3] are the rows of the projection, and u[4] is the tile: middle and half size, in what covers the texture.
layout(location = 0) in vec3 at;
layout(location = 1) in vec4 uv;
layout(location = 2) in vec4 color;
layout(location = 3) in vec4 row_x;
layout(location = 4) in vec4 row_y;
layout(location = 5) in vec4 row_z;
layout(location = 6) in vec4 hole;
centroid out vec4 v_uv;
centroid out float v_opacity;
flat out vec4 v_hole;

void main() {
    vec4 p = vec4(at, 1.0);
    p = vec4(dot(row_x, p), dot(row_y, p), dot(row_z, p), 1.0);
    v_uv = uv;
    v_opacity = color.w / 32767.0 * hole.x;
    v_hole = hole;
    p = vec4(dot(u[0], p), dot(u[1], p), dot(u[2], p), dot(u[3], p));
    p.xy = p.xy * u[4].zw + u[4].xy * p.w;
    gl_Position = p;
#ifdef GL
    gl_Position.y *= -target.z;
    gl_Position.z = gl_Position.z * 2.0 - gl_Position.w;
#endif
}
