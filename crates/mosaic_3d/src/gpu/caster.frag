// Leaves out holes, and some of what covers only partly, or isn't there completely: the same as `casts` in ../paint.rs. u[5]
// and u[6] say where the texture with opacity lies.
centroid in vec4 v_uv;
centroid in float v_opacity;
flat in vec4 v_hole;
out vec4 result;

void main() {
#ifdef HOLES
    float opacity = v_opacity;
    if (v_hole.z != 0.0) {
        vec3 p = vec3(u[5].w != 0.0 ? v_uv.zw : v_uv.xy, 1.0);
        opacity *= textureLod(t0, vec2(dot(u[5].xyz, p), dot(u[6].xyz, p)), 1.0).a;
    }
    if (v_hole.y >= 0.0) {
        if (opacity < v_hole.y) {
            discard;
        }
        opacity = 1.0;
    }
    uvec2 p = uvec2(pixel());
    uvec2 q = uvec2(p.x ^ p.y, p.y);
    uint level = (q.x & 1u) << 3u | (q.y & 1u) << 2u | (q.x >> 1u & 1u) << 1u | (q.y >> 1u & 1u);
    if (opacity * v_hole.w <= (float(level) + 0.5) / 16.0) {
        discard;
    }
#endif
    result = vec4(0.0);
}
