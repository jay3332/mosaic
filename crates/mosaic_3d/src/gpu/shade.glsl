// How surfaces reflect light: the same as ../shade.rs, which explains it. Whoever changes one changes the other.
// Everything here is also translated for Metal, where functions can't have parameters that they change.

#define PI 3.14159265
#define SHEET_WIDTH 512
#define SHEET_ROWS 258
#define SUN 0.0
#define POINT 1.0
#define RECTANGLE 2.0

// One layer of microfacets.
struct Layer {
    vec3 normal;
    float nv;
    float roughness;
    float a;
    vec3 f0;
    vec3 whole;
    vec3 more;
    // The matrix for rectangles.
    vec4 bend;
};

// Light in two parts: from the surface itself, and mirrored by it.
struct Shine {
    vec3 diffuse;
    vec3 mirrored;
};

struct Lamp {
    vec4 kind;
    vec4 at;
    vec4 light;
    vec4 to;
    vec4 right;
};

// The surface that is being painted.
vec3 s_at;
vec3 s_normal;
vec3 s_smooth;
vec3 s_view;
vec3 s_color;
float s_roughness;
float s_metal;
float s_reflection;
float s_coat;
float s_coat_roughness;
float s_open;
// And what follows from it.
Layer base;
Layer varnish;
vec3 s_diffuse;
float s_through;

// Whole numbers of 32 bits, in three texels of 16 bits each, stand for four exact numbers.
float number(float a, float b, float c) {
    return uintBitsToFloat(uint(a) | uint(b) << 11u | uint(c) << 22u);
}

vec4 numbers_at(int i) {
    int first = i * 3;
    vec4 a = texelFetch(t3, ivec2(first % SHEET_WIDTH, SHEET_ROWS + first / SHEET_WIDTH), 0);
    first++;
    vec4 b = texelFetch(t3, ivec2(first % SHEET_WIDTH, SHEET_ROWS + first / SHEET_WIDTH), 0);
    first++;
    vec4 c = texelFetch(t3, ivec2(first % SHEET_WIDTH, SHEET_ROWS + first / SHEET_WIDTH), 0);
    return vec4(number(a.x, a.y, a.z), number(a.w, b.x, b.y), number(b.z, b.w, c.x), number(c.y, c.z, c.w));
}

// Looks at the sheet between the middles of its texels.
vec4 sheet(vec2 at) {
    return textureLod(t3, (at + 0.5) / vec2(textureSize(t3, 0)), 0.0);
}

float sign_of(float v) {
    return v < 0.0 ? -1.0 : 1.0;
}

// Where a direction is on the unfolded square.
vec2 unfold(vec3 d) {
    float k = 1.0 / (abs(d.x) + abs(d.y) + abs(d.z));
    vec2 p = d.xz * k;
    if (d.y < 0.0) {
        p = vec2((1.0 - abs(p.y)) * sign_of(p.x), (1.0 - abs(p.x)) * sign_of(p.y));
    }
    return p * 0.5 + 0.5;
}

vec3 look(int level, vec2 uv) {
    int i = min(level, 3);
    float size = float(256 >> i);
    return sheet(vec2(512.0 - 2.0 * size + 2.0 * float(i), float((level - i) * 34)) + uv * size).rgb;
}

vec3 reflected(vec3 d, float roughness) {
    vec2 uv = unfold(d);
    float level = roughness * (7.2 - 2.2 * roughness);
    int i = min(int(level), 4);
    return mix(look(i, uv), look(i + 1, uv), level - float(i));
}

vec3 falling(vec3 normal) {
    return look(5, unfold(normal));
}

float largest(vec3 v) {
    return max(v.x, max(v.y, v.z));
}

// A direction with length 1, or another one if there is none. The largest part first, so that squares neither vanish nor
// become infinite.
vec3 unit(vec3 v, vec3 other) {
    float k = largest(abs(v));
    return k > 0.0 ? normalize(v / k) : other;
}

Layer layer(vec3 normal, float roughness, vec3 f0) {
    Layer l;
    l.normal = normal;
    l.nv = clamp(dot(normal, s_view), 1e-4, 1.0);
    l.roughness = clamp(roughness, 0.045, 1.0);
    l.a = l.roughness * l.roughness;
    l.f0 = f0;
    vec2 at = vec2(1.0 - sqrt(l.nv), l.roughness) * 15.0;
    l.bend = sheet(vec2(258.0, 132.0) + at);
    vec2 share = sheet(vec2(276.0, 132.0) + at).xy;
    vec3 whole = f0 * share.x + share.y * min(largest(f0) * 50.0, 1.0);
    l.more = 1.0 + f0 * (1.0 / (share.x + share.y) - 1.0);
    l.whole = whole * l.more;
    return l;
}

vec3 facets(Layer l, vec3 light, float nl, float a) {
    vec3 h = normalize(s_view + light);
    float nh = clamp(dot(l.normal, h), 0.0, 1.0);
    float vh = clamp(dot(s_view, h), 0.0, 1.0);
    float a2 = l.a * l.a;
    vec3 c = cross(l.normal, h);
    float k = nh * l.a;
    k = l.a / (dot(c, c) + k * k);
    float less = l.a / a;
    float d = k * k / PI * less * less;
    float v = 0.5 / max(nl * sqrt((l.nv - a2 * l.nv) * l.nv + a2) + l.nv * sqrt((nl - a2 * nl) * nl + a2), 1e-7);
    float edge = 1.0 - vh;
    edge = edge * edge * edge * edge * edge;
    float f90 = min(largest(l.f0) * 50.0, 1.0);
    return (l.f0 + (f90 - l.f0) * edge) * l.more * (d * v);
}

vec3 arc(vec3 a, vec3 b) {
    float x = dot(a, b);
    float y = abs(x);
    float v = 0.8543985 + (0.4965155 + 0.0145206 * y) * y;
    float w = 3.417594 + (4.1616724 + y) * y;
    float r = v / w;
    float k = x > 0.0 ? r : 0.5 * inversesqrt(max(1.0 - x * x, 1e-7)) - r;
    return cross(a, b) * k;
}

float ball(float share, float c) {
    share = min(share, 1.0);
    float s = sqrt(share);
    if (c >= s) {
        return share * c;
    }
    if (c <= -s) {
        return 0.0;
    }
    float t = (c + s) / (2.0 * s);
    float b = sqrt(1.0 - share);
    float k = 1.0 - b;
    float bump = 0.25 - b * (0.465 + k * (-0.88 + k * 1.704));
    float curve = t * t * (1.0 + 16.0 * bump * (1.0 - t) * (1.0 - t));
    float straight = k * k * (0.848 + k * (-1.221 + k * 1.1475));
    return share * s * (curve + (t - curve) * straight);
}

float rectangle(vec3 a, vec3 b, vec3 c, vec3 d) {
    a = normalize(a);
    b = normalize(b);
    c = normalize(c);
    d = normalize(d);
    vec3 sum = arc(a, b) + arc(b, c) + arc(c, d) + arc(d, a);
    float len = length(sum);
    return len < 1e-7 ? 0.0 : ball(len, sum.z / len);
}

vec3 bent(vec3 c, vec4 t) {
    return vec3(t.x * c.x + t.y * c.z, c.y, t.z * c.x + t.w * c.z);
}

void begin_surface() {
    vec3 f0 = mix(vec3(s_reflection), s_color, s_metal);
    base = layer(s_normal, s_roughness, f0);
    s_through = 1.0;
    if (s_coat > 0.0) {
        varnish = layer(s_smooth, s_coat_roughness, vec3(0.04));
        s_through = 1.0 - s_coat * varnish.whole.x;
    }
    s_diffuse = s_color * (1.0 - base.whole) * (1.0 - s_metal);
}

vec3 turned(vec3 d, vec2 turn) {
    return vec3(d.x * turn.y - d.z * turn.x, d.y, d.x * turn.x + d.z * turn.y);
}

vec3 mirror(Layer l, vec2 turn) {
    vec3 r = l.normal * (2.0 * dot(l.normal, s_view)) - s_view;
    return turned(normalize(mix(r, l.normal, l.a * l.a)), turn);
}

float shaded(Layer l) {
    float v = pow(l.nv + s_open, exp2(-16.0 * l.a - 1.0));
    return clamp(v - 1.0 + s_open, 0.0, 1.0);
}

// Light from all around.
Shine around(float strength, vec2 turn) {
    float k = strength * s_through;
    Shine o;
    o.diffuse = s_diffuse * falling(turned(s_normal, turn)) * (s_open * k);
    o.mirrored = base.whole * reflected(mirror(base, turn), base.roughness) * (shaded(base) * k);
    if (s_coat > 0.0) {
        o.mirrored += varnish.whole * reflected(mirror(varnish, turn), varnish.roughness) *
            (s_coat * shaded(varnish) * strength);
    }
    return o;
}

vec3 point(Layer l, vec3 light, float nl, float size) {
    if (size <= 0.0) {
        return facets(l, light, nl, l.a);
    }
    vec3 r = l.normal * (2.0 * dot(l.normal, s_view)) - s_view;
    vec3 aside = r * dot(light, r) - light;
    float far = max(length(aside), 1e-6);
    vec3 nearest = normalize(light + aside * min(size / far, 1.0));
    return facets(l, nearest, nl, min(l.a + size * 0.5, 1.0));
}

// The corners of a rectangle as a surface sees them, as an average over its lobe if the table bends them.
float seen(vec3 n, vec3 at, vec3 right, vec3 up, vec4 t) {
    vec3 x = unit(s_view - n * dot(s_view, n), unit(cross(n, vec3(0.0, 1.0, 0.0)), vec3(1.0, 0.0, 0.0)));
    vec3 y = cross(n, x);
    vec3 a = at - right - up;
    vec3 b = at + right - up;
    vec3 c = at + right + up;
    vec3 d = at - right + up;
    return rectangle(
        bent(vec3(dot(a, x), dot(a, y), dot(a, n)), t),
        bent(vec3(dot(b, x), dot(b, y), dot(b, n)), t),
        bent(vec3(dot(c, x), dot(c, y), dot(c, n)), t),
        bent(vec3(dot(d, x), dot(d, y), dot(d, n)), t)
    );
}

// The light of a lamp, without shadows.
Shine lamp_light(Lamp lamp) {
    Shine o;
    o.diffuse = vec3(0.0);
    o.mirrored = vec3(0.0);
    vec3 at = lamp.at.xyz - s_at;
    float far = dot(at, at) * lamp.at.w;
    float window = clamp(1.0 - far * far, 0.0, 1.0);
    if (lamp.kind.x == RECTANGLE) {
        vec3 to = lamp.to.xyz;
        if (dot(at, to) >= 0.0) {
            return o;
        }
        vec3 right = lamp.right.xyz;
        vec3 up = cross(normalize(right), to) * lamp.right.w;
        vec3 light = lamp.light.rgb * window;
        o.diffuse = s_diffuse * light * (seen(s_normal, at, right, up, vec4(1.0, 0.0, 0.0, 1.0)) * s_through);
        o.mirrored = base.whole * light * (seen(s_normal, at, right, up, base.bend) * s_through);
        if (s_coat > 0.0) {
            o.mirrored += varnish.whole * light * (seen(s_smooth, at, right, up, varnish.bend) * s_coat);
        }
        return o;
    }
    vec3 light = lamp.light.rgb;
    vec3 l = lamp.at.xyz;
    float size = lamp.kind.w;
    if (lamp.kind.x == POINT) {
        float d2 = max(dot(at, at), 1e-8);
        l = at * inversesqrt(d2);
        float cone = clamp(dot(l, -lamp.to.xyz) * lamp.light.w + lamp.to.w, 0.0, 1.0);
        light *= window * cone * cone / (lamp.right.x != 0.0 ? 1.0 : max(d2, size * size));
        size *= inversesqrt(d2);
    }
    if (largest(light) <= 0.0) {
        return o;
    }
    float nl = dot(s_normal, l);
    float smooth_nl = dot(s_smooth, l);
    if (nl > 0.0 && smooth_nl > 0.0) {
        float edge = min(8.0 * smooth_nl / nl, 1.0);
        vec3 own = light * (nl * edge * s_through);
        o.diffuse = s_diffuse * own / PI;
        o.mirrored = point(base, l, nl, size) * own;
    }
    if (s_coat > 0.0 && smooth_nl > 0.0) {
        o.mirrored += point(varnish, l, smooth_nl, size) * light * (smooth_nl * s_coat);
    }
    return o;
}

vec3 tone(vec3 c) {
    float x = min(c.x, min(c.y, c.z));
    c -= x < 0.08 ? x - 6.25 * x * x : 0.04;
    float peak = largest(c);
    if (peak < 0.76) {
        return c;
    }
    float d = 1.0 - 0.76;
    float new_peak = 1.0 - d * d / (peak + d - 0.76);
    float g = 1.0 / (0.15 * (peak - new_peak) + 1.0);
    return mix(vec3(new_peak), c * (new_peak / peak), g);
}

float to_srgb(float v) {
    v = clamp(v, 0.0, 1.0);
    return v <= 0.0031308 ? v * 12.92 : 1.055 * pow(v, 1.0 / 2.4) - 0.055;
}

float to_linear(float v) {
    return v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4);
}

vec3 linear(vec3 v) {
    return vec3(to_linear(v.x), to_linear(v.y), to_linear(v.z));
}

vec3 screen(vec3 c, bool plain) {
    if (!plain) {
        c = tone(max(c, 0.0));
    }
    return vec3(to_srgb(c.x), to_srgb(c.y), to_srgb(c.z));
}

vec4 pixel_of(Shine light, vec3 glow, float opacity, bool plain, bool glass) {
    vec3 whole = screen(light.diffuse + glow + light.mirrored, plain);
    if (!glass || opacity >= 1.0) {
        return vec4(whole * opacity, opacity);
    }
    vec3 c = whole * opacity + screen(light.mirrored, plain) * (1.0 - opacity);
    return vec4(c, max(opacity, largest(c)));
}
