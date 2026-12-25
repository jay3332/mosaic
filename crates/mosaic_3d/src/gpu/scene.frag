// The color of a pixel: the same as ../surface.rs. Whoever changes one changes the other.
// u[4] is the direction in which the viewer looks, and 0 if rays are parallel. u[5] is the light from all around: its
// strength, sine and cosine of its turn, and the exposure. u[6] is the number of samples of shadows, the number of lamps, 1 if
// there is light from all around, and what scene.vert says. u[7] to u[12] say where three textures lie, in two rows each, and
// use the second places if the fourth number of the first row is 1.
// SOLID is for what covers everything behind it. SHADOW is for what shows only shadows. FADING is for surfaces that are
// painted twice, because they belong to something that isn't there completely: first only their distances, with less than 0
// samples of shadows, and then those that are nearest.
//
// Values come from a place inside the triangle, which at its edges isn't the middle of the pixel. So those whose changes from
// pixel to pixel are needed come from the middles too.
centroid in vec3 v_at;
centroid in vec3 v_normal;
in vec3 v_normal_middle;
centroid in vec4 v_tangent;
centroid in vec4 v_uv;
in vec4 v_uv_middle;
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

// Where a texture is looked at, for vertices with these places.
vec2 place_in(vec4 x, vec4 y, vec4 uv) {
    vec3 p = vec3(x.w != 0.0 ? uv.zw : uv.xy, 1.0);
    return vec2(dot(x.xyz, p), dot(y.xyz, p));
}

vec4 sampled(sampler2D t, vec4 x, vec4 y) {
    vec2 middle = place_in(x, y, v_uv_middle) * vec2(textureSize(t, 0));
    vec2 right = dFdx(middle);
    vec2 down = dFdy(middle);
    float halved = log2(max(max(dot(right, right), dot(down, down)), 1e-12)) * 0.5;
    return textureLod(t, place_in(x, y, v_uv), halved);
}

void main() {
    vec4 color = v_color;
    vec4 texel = vec4(1.0);
    if (has(COLOR)) {
        texel = sampled(t0, u[7], u[8]);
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
#ifdef FADING
    if (u[6].x < 0.0) {
        result = vec4(0.0);
        return;
    }
#endif
    float opacity = has(WHOLE) || has(CUT) ? 1.0 : clamp(color.a, 0.0, 1.0);
    vec4 glow = vec4(1.0);
    if (has(GLOW)) {
        glow = sampled(t2, u[11], u[12]);
        glow.rgb = linear(glow.rgb);
    }
    vec3 light = v_glow.rgb * glow.rgb;
    vec4 relief = vec4(0.0);
    if (has(RELIEF)) {
        relief = sampled(t1, u[9], u[10]);
    }
    s_view = u[4].w != 0.0 ? normalize(-v_at) : -u[4].xyz;
    // The surface itself, towards the viewer.
    vec3 flat_normal = unit(cross(dFdx(v_at), dFdy(v_at)), s_view);
    if (dot(flat_normal, s_view) < 0.0) {
        flat_normal = -flat_normal;
    }
    float outward = !has(BOTH) || gl_FrontFacing != has(MIRRORED) ? 1.0 : -1.0;
    vec3 smooth_normal = unit(v_normal, flat_normal * outward);
    vec3 middle_normal = unit(v_normal_middle, flat_normal * outward);
    vec3 change_x = dFdx(middle_normal);
    vec3 change_y = dFdy(middle_normal);
    if (has(PLAIN)) {
        Shine s;
        s.diffuse = color.rgb;
        s.mirrored = vec3(0.0);
        result = pixel_of(s, light, opacity, true, has(GLASS));
    } else {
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
#ifdef SHADOW
        // White paper.
        s_normal = s_smooth;
        s_color = vec3(1.0);
        s_roughness = 1.0;
        s_metal = 0.0;
        s_reflection = 0.0;
        s_coat = 0.0;
        s_open = 1.0;
#endif
        begin_surface();
        Shine sum;
        sum.diffuse = vec3(0.0);
        sum.mirrored = vec3(0.0);
        if (u[6].z != 0.0) {
            sum = around(u[5].x, u[5].yz);
        }
        // Without shadows.
        vec3 whole = sum.diffuse;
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
                whole += own.diffuse;
                sum.diffuse += own.diffuse * k;
                sum.mirrored += own.mirrored * k;
            }
        }
#ifdef SHADOW
        const vec3 BRIGHT = vec3(0.2126, 0.7152, 0.0722);
        float all = dot(whole, BRIGHT);
        float dark = all > 0.0 ? 1.0 - to_srgb(dot(sum.diffuse, BRIGHT) / all) : 0.0;
        result = vec4(0.0, 0.0, 0.0, dark * opacity);
#else
        sum.diffuse *= u[5].w;
        sum.mirrored *= u[5].w;
        result = pixel_of(sum, light * u[5].w, opacity, false, has(GLASS));
#endif
    }
    if (has(ADD)) {
        result.a = 0.0;
    }
    if (has(GLASS)) {
        vec3 rest = screen(min(color.rgb, 1.0), true) * ((1.0 - result.a) * (has(PLAIN) ? 1.0 : 1.0 - s_metal));
#ifdef TINT
        rest = 1.0 - (1.0 - rest) * v_coat.w;
#endif
        float most = largest(rest);
#ifdef TINT
        // What is behind gets only the color, because the opacity below says how much of it is left.
        result = vec4(most > 0.0 ? rest / most : vec3(1.0), 0.0);
#else
        result.a = 1.0 - most;
#endif
    }
#if !defined(TINT) && !defined(SOLID)
    // How much of it is there.
    result *= v_coat.w;
#endif
}
