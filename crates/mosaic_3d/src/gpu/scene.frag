// The color of a pixel: the same as ../surface.rs. Whoever changes one changes the other.
// u[4] is the direction in which the viewer looks, and 0 if rays are parallel. u[5] is the light from all around: its
// strength, sine and cosine of its turn, and the exposure. u[6] is the number of samples of shadows, the number of lamps, and
// 1 if there is light from all around. u[7] to u[12] say where three textures lie, in two rows each, and use the second
// places if the fourth number of the first row is 1.
centroid in vec3 v_at;
centroid in vec3 v_normal;
centroid in vec4 v_tangent;
centroid in vec4 v_uv;
centroid in vec4 v_color;
flat in vec4 v_kind;
flat in vec4 v_glow;
flat in vec4 v_coat;
flat in uvec2 v_bits;
out vec4 result;

// Bits of `v_bits.y`. The second one says that the mesh is mirrored.
#define PLAIN 1u
#define MIRRORED 2u
#define COLOR 4u
#define RELIEF 8u
#define GLOW 16u
#define OPEN 32u
#define WHOLE 64u
#define CUT 128u
#define ADD 256u
#define BOTH 512u
#define GLASS 1024u

bool has(uint bit) {
    return (v_bits.y & bit) != 0u;
}

vec2 place_in(vec4 x, vec4 y) {
    vec3 p = vec3(x.w != 0.0 ? v_uv.zw : v_uv.xy, 1.0);
    return vec2(dot(x.xyz, p), dot(y.xyz, p));
}

void main() {
    vec4 color = v_color;
    vec4 texel = vec4(1.0);
    if (has(COLOR)) {
        texel = texture(t0, place_in(u[7], u[8]));
        color.rgb *= linear(texel.rgb);
        if (!has(OPEN)) {
            color.a *= texel.a;
        }
    }
#ifdef HOLES
    if (has(CUT) && color.a < v_coat.z) {
        discard;
    }
#endif
    float opacity = has(WHOLE) || has(CUT) ? 1.0 : clamp(color.a, 0.0, 1.0);
    vec4 glow = vec4(1.0);
    if (has(GLOW)) {
        glow = texture(t2, place_in(u[11], u[12]));
        glow.rgb = linear(glow.rgb);
    }
    vec3 light = v_glow.rgb * glow.rgb;
    vec4 relief = vec4(0.0);
    if (has(RELIEF)) {
        relief = texture(t1, place_in(u[9], u[10]));
    }
    vec3 across = dFdx(v_at);
    vec3 down = dFdy(v_at);
    vec3 smooth_normal = normalize(v_normal);
    vec3 change_x = dFdx(smooth_normal);
    vec3 change_y = dFdy(smooth_normal);
    if (has(PLAIN)) {
        Shine s;
        s.diffuse = color.rgb;
        s.mirrored = vec3(0.0);
        result = pixel_of(s, light, opacity, true);
    } else {
        s_view = u[4].w != 0.0 ? normalize(-v_at) : -u[4].xyz;
        // The surface itself, towards the viewer.
        vec3 flat_normal = unit(cross(across, down), smooth_normal);
        if (dot(flat_normal, s_view) < 0.0) {
            flat_normal = -flat_normal;
        }
        float outward = !has(BOTH) || gl_FrontFacing != has(MIRRORED) ? 1.0 : -1.0;
        float blur = min((dot(change_x, change_x) + dot(change_y, change_y)) * 0.5, 0.2);
        s_at = v_at;
        s_smooth = smooth_normal * outward;
        s_normal = s_smooth;
        s_color = color.rgb;
        s_roughness = v_kind.x;
        s_metal = v_kind.y;
        s_reflection = v_kind.z;
        s_coat = v_coat.x;
        s_coat_roughness = v_coat.y;
        if (has(RELIEF)) {
            vec2 bump = (relief.xy * 255.0 - 128.0) / 127.0;
            float height = sqrt(max(1.0 - dot(bump, bump), 0.0));
            bump *= v_kind.w;
            vec3 up = cross(smooth_normal, v_tangent.xyz) * v_tangent.w;
            s_normal = unit((v_tangent.xyz * bump.x + up * bump.y + smooth_normal * height) * outward, s_smooth);
            s_roughness *= relief.z;
            s_metal *= relief.w;
        }
        s_metal = clamp(s_metal, 0.0, 1.0);
        vec2 rough = clamp(vec2(s_roughness, s_coat_roughness), 0.0, 1.0);
        rough *= rough;
        rough = sqrt(sqrt(min(rough * rough + blur, 1.0)));
        s_roughness = rough.x;
        s_coat_roughness = rough.y;
        float open = has(GLOW) ? glow.a : has(OPEN) ? texel.a : 1.0;
        s_open = 1.0 + (open - 1.0) * v_glow.w;
        begin_surface();
        Shine sum;
        sum.diffuse = vec3(0.0);
        sum.mirrored = vec3(0.0);
        if (u[6].z != 0.0) {
            sum = around(u[5].x, u[5].yz);
        }
        vec2 p = floor(pixel());
        float noise = fract(52.982918 * fract(0.06711056 * p.x + 0.00583715 * p.y));
        int count = int(u[6].y);
        for (int i = 0; i < count; i++) {
            if ((v_bits.x >> uint(i) & 1u) == 0u) {
                continue;
            }
            Lamp lamp;
            lamp.kind = numbers_at(i * 5);
            lamp.at = numbers_at(i * 5 + 1);
            lamp.light = numbers_at(i * 5 + 2);
            lamp.to = numbers_at(i * 5 + 3);
            lamp.right = numbers_at(i * 5 + 4);
            Shine own = lamp_light(lamp);
            if (largest(own.diffuse + own.mirrored) > 0.0) {
                float k = reaching(lamp, v_at, flat_normal, noise);
                sum.diffuse += own.diffuse * k;
                sum.mirrored += own.mirrored * k;
            }
        }
        sum.diffuse *= u[5].w;
        sum.mirrored *= u[5].w;
        result = pixel_of(sum, light * u[5].w, opacity, false);
    }
    if (has(ADD)) {
        result = vec4(result.rgb * opacity, 0.0);
    }
    if (has(GLASS)) {
#ifdef TINT
        vec3 rest = screen(min(color.rgb, 1.0), true) * ((1.0 - result.a) * (has(PLAIN) ? 1.0 : 1.0 - s_metal));
        result = vec4(rest, 1.0 - largest(rest));
#else
        result.a = 0.0;
#endif
    }
}
