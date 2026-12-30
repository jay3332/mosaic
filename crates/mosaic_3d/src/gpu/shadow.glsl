// How much of a light reaches a place: the same as ../shadow.rs, which explains it. Whoever changes one changes the other.
// u[6] has the number of samples.

// The shadow that is looked at, and the surface in it.
vec4 h_tile;
vec2 h_at;
float h_depth;
vec2 h_slope;
float h_slack;

// The depth of what is there, minus that of the surface.
float behind(vec2 p) {
    p = clamp(floor(p), 0.0, h_tile.z - 1.0);
    float there = texelFetch(t4, ivec2(h_tile.xy + p), 0).x;
    return there - (h_depth + dot(h_slope, p + 0.5 - h_at));
}

// An edge as sharp as the texture allows without steps.
float sharp() {
    vec2 p = h_at - 1.5;
    vec2 first = floor(p);
    vec2 f = p - first;
    float sum = 0.0;
    for (int j = 0; j < 4; j++) {
        float wy = j == 0 ? 1.0 - f.y : j == 3 ? f.y : 1.0;
        for (int i = 0; i < 4; i++) {
            float wx = i == 0 ? 1.0 - f.x : i == 3 ? f.x : 1.0;
            if (behind(first + vec2(float(i), float(j)) + 0.5) >= -h_slack) {
                sum += wx * wy;
            }
        }
    }
    return sum / 9.0;
}

vec2 next_place(vec2 t) {
    return vec2(t.x * -0.7373689 - t.y * 0.6754903, t.x * 0.6754903 + t.y * -0.7373689);
}

float soft(float wide, float limit, float noise) {
    int n = int(u[6].x);
    if (n == 0 || wide <= 0.0) {
        return sharp();
    }
    vec2 turn = vec2(cos(noise * 2.0 * PI), sin(noise * 2.0 * PI));
    float search = max(min(wide * h_depth, limit), 1.0);
    float sum = 0.0;
    float count = 0.0;
    int half_n = max((n + 1) / 2, 8);
    vec2 t = turn;
    for (int i = 0; i < half_n; i++) {
        float d = behind(h_at + t * (sqrt((float(i) + 0.5) / float(half_n)) * search));
        if (d < -h_slack) {
            sum -= d;
            count += 1.0;
        }
        t = next_place(t);
    }
    if (count == 0.0) {
        return 1.0;
    }
    float radius = min(wide * sum / count, limit);
    if (radius <= 2.0) {
        return sharp();
    }
    float lit = 0.0;
    t = turn;
    for (int i = 0; i < n; i++) {
        if (behind(h_at + t * (sqrt((float(i) + 0.5) / float(n)) * radius)) >= -h_slack) {
            lit += 1.0;
        }
        t = next_place(t);
    }
    return lit / float(n);
}

// Looks at the shadow whose numbers begin at `i`.
float in_shadow(int i, vec3 at, vec3 flat_normal, float softness, float noise) {
    h_tile = numbers_at(i + 4);
    if (h_tile.z == 0.0) {
        return 1.0;
    }
    vec4 right = numbers_at(i);
    vec4 up = numbers_at(i + 1);
    vec4 ahead = numbers_at(i + 2);
    // How much one unit takes, `a`, `b`, and how far off distances can be, which is negative if rays spread.
    vec4 s = numbers_at(i + 3);
    float half_size = h_tile.z * 0.5;
    vec3 p = vec3(dot(right.xyz, at) + right.w, dot(up.xyz, at) + up.w, dot(ahead.xyz, at) + ahead.w);
    vec3 n = vec3(dot(right.xyz, flat_normal), dot(up.xyz, flat_normal), dot(ahead.xyz, flat_normal));
    vec2 place = p.xy;
    float m = p.z;
    float off = s.w;
    vec2 change;
    if (s.w < 0.0) {
        if (p.z <= 0.0) {
            return 1.0;
        }
        m = 1.0 / p.z;
        float c = dot(n, p);
        c = c < 0.0 ? min(c, p.z * -0.01) : max(c, p.z * 0.01);
        place *= m;
        change = n.xy / c;
        off = -off * m * m;
    } else {
        change = -n.xy / (n.z < 0.0 ? min(n.z, -0.01) : max(n.z, 0.01));
    }
    float texel = 1.0 / (s.x * half_size);
    h_at = vec2(place.x * s.x + 1.0, 1.0 - place.y * s.x) * half_size;
    h_depth = s.y + s.z * m;
    h_slope = vec2(change.x, -change.y) * (s.z * texel);
    h_slack = 1.5e-5 + ((abs(change.x) + abs(change.y)) * (texel * 0.02) + off) * abs(s.z);
    return soft(s.x * softness / abs(s.z) * half_size, h_tile.w * half_size, noise);
}

// The share of a lamp's light that reaches a place. The numbers of shadows come after those of all lamps.
float reaching(Lamp lamp, vec3 at, vec3 flat_normal, float noise) {
    if (lamp.kind.y < 0.0) {
        return 1.0;
    }
    int first = (int(u[6].y) + int(lamp.kind.y)) * 5;
    int count = int(lamp.kind.z);
    if (lamp.kind.x == SUN) {
        for (int i = 0; i < count; i++) {
            int own = first + i * 5;
            vec4 s = numbers_at(own + 3);
            vec4 right = numbers_at(own);
            vec4 up = numbers_at(own + 1);
            vec4 ahead = numbers_at(own + 2);
            vec2 p = abs(vec2(dot(right.xyz, at) + right.w, dot(up.xyz, at) + up.w)) * s.x;
            float depth = s.y + s.z * (dot(ahead.xyz, at) + ahead.w);
            if (max(p.x, p.y) <= 1.0 - numbers_at(own + 4).w && depth <= 1.0) {
                return in_shadow(own, at, flat_normal, lamp.kind.w, noise);
            }
        }
        return 1.0;
    }
    if (count == 6) {
        vec3 d = at - lamp.at.xyz;
        vec3 a = abs(d);
        int face;
        if (a.x >= a.y && a.x >= a.z) {
            face = d.x < 0.0 ? 1 : 0;
        } else if (a.y >= a.z) {
            face = d.y < 0.0 ? 3 : 2;
        } else {
            face = d.z < 0.0 ? 5 : 4;
        }
        first += face * 5;
    }
    return in_shadow(first, at, flat_normal, lamp.kind.w, noise);
}
