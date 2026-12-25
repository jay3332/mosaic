flat in vec4 vShape;
flat in vec2 vMore;
flat in vec4 vColor;
flat in uvec3 vRefs;
out vec4 result;

vec4 data(int i) {
  return texelFetch(t0, ivec2(i & 1023, i >> 10), 0);
}

// The part of a pixel on the inner side of a line at distance s from its center. n is perpendicular to the line and has
// length 1.
float cover(float s, vec2 n) {
  n = abs(n);
  float a = max(n.x, n.y), b = min(n.x, n.y), d = abs(s);
  if (2. * d <= a - b) return .5 + s / a;
  // Only a corner is on the other side.
  float k = max(.5 * (a + b) - d, 0.);
  float c = k * k / max(2. * a * b, 1e-9);
  return s > 0. ? 1. - c : c;
}

// The same for an arc with a radius of r, which bends away from the line.
float arc(float s, vec2 n, float r) {
  float a = max(abs(n.x), abs(n.y));
  return cover(s - 1. / (24. * max(r, .5) * a * a), n);
}

// How much of what a corner of radius k lacks is farther from the edge than d. Within 7% of the integral.
vec2 beyond(vec2 d, float k) {
  d = 1. - clamp(d / k, 0., 1.);
  return d * d * d;
}

// An upright rectangle with corners of radius k.
float rounded(vec2 p, vec4 r, float k) {
  vec2 a = p - .5, b = p + .5, c = clamp(min(b, r.zw) - max(a, r.xy), 0., 1.);
  if (k < 1.) {
    // A pixel may have several corners, or most of one. Each lacks 1 - pi / 4 of its square.
    k = max(k, .001);
    vec2 n = beyond(a - r.xy, k) - beyond(b - r.xy, k) + beyond(r.zw - b, k) - beyond(r.zw - a, k);
    return max(c.x * c.y - .2146 * k * k * n.x * n.y, 0.);
  }
  vec2 q = max(r.xy - p, p - r.zw) + k;
  if (min(q.x, q.y) > 0.) {
    float l = length(q);
    return min(c.x * c.y, arc(k - l, q / l, k));
  }
  return c.x * c.y;
}

// Any rounded rectangle, seen through any transform.
float general(vec2 p, int i) {
  vec4 m = data(i), r = data(i + 2);
  p -= data(i + 1).xy;
  vec2 q = vec2(dot(m.xz, p), dot(m.yw, p));
  // How much the coordinates change per pixel.
  float x = length(m.xz), y = length(m.yw);
  vec2 nx = m.xz / x, ny = m.yw / y;
  float c = max(cover((q.x - r.x) / x, nx) + cover((r.z - q.x) / x, nx) - 1., 0.)
    * max(cover((q.y - r.y) / y, ny) + cover((r.w - q.y) / y, ny) - 1., 0.);
  vec4 rx = data(i + 3), ry = data(i + 4);
  for (int j = 0; j < 4; j++) {
    vec2 k = vec2(rx[j], ry[j]);
    if (min(k.x, k.y) <= 0.) continue;
    // Away from the box, and from the center of the corner.
    vec2 to = vec2(j == 1 || j == 2 ? 1. : -1., j > 1 ? 1. : -1.);
    vec2 v = (q - vec2(to.x < 0. ? r.x : r.z, to.y < 0. ? r.y : r.w)) * to + k;
    if (min(v.x, v.y) > 0.) {
      vec2 w = v / k;
      float g = length(w);
      vec2 h = w / (k * g) * to;
      vec2 n = m.xz * h.x + m.yw * h.y;
      float l = length(n);
      c = min(c, cover((1. - g) / l, n / l));
    }
  }
  return c;
}

// The parts around the corners of a blurred box, with what is between them drawn out.
float patched(vec2 p, int i) {
  vec4 a = data(i), b = data(i + 1), f = data(i + 2);
  p *= f.x;
  vec2 q = min(p - a.xy, b.zw) + max(p - a.zw + .5, 0.);
  return textureLod(t1, (clamp(q, vec2(-.5), f.yz) + b.xy) / vec2(textureSize(t1, 0)), 0.).r;
}

float shape(vec2 p) {
  int kind = int(vRefs.x & 15u), i = int(vMore.x);
  if (kind == 1) return rounded(p, vShape, vMore.x);
  if (kind == 2) {
    vec2 w = vec2(-vMore.y, vMore.y);
    return max(rounded(p, vShape, vMore.x) - rounded(p, vShape - w.xxyy, max(vMore.x - vMore.y, 0.)), 0.);
  }
  if (kind == 3) return general(p, i);
  if (kind == 4) return max(general(p, i) - general(p, i + 5), 0.);
  if (kind == 5) return texelFetch(t1, ivec2(floor(p + vShape.xy)), 0).r;
  if (kind == 6) return patched(p, i);
  if (kind == 7) return 1. - patched(p, i);
  return 1.;
}

float clipped(vec2 p) {
  float c = 1.;
  // Canvas makes sure that there are fewer. Without a limit, a driver that has lost its data might never finish.
  for (int i = int(vRefs.z), n = 0; i != 0 && n < 16; n++) {
    vec4 h = data(i), r = data(i + 1);
    float k = h.x < 1. ? rounded(p, r, h.z)
      : h.x < 2. ? general(p, int(h.z))
      : texelFetch(t4, ivec2(floor(p + r.xy)), 0).r;
    c *= h.w > 0. ? 1. - k : k;
    i = int(h.y);
  }
  return c;
}

vec2 through(vec2 p, int i) {
  vec4 m = data(i), f = data(i + 1);
  p -= f.zw;
  return vec2(dot(m.xz, p), dot(m.yw, p)) + f.xy;
}

vec4 gradient(vec2 p, int i) {
  vec4 h = data(i);
  vec2 q = through(p, i + 1);
  float t = h.x < 1. ? q.x : length(q);
  if (h.x > 1.) t = t > 0. ? fract(atan(q.y, q.x) / 6.283185307 + h.z) : fract(h.z);
  // The last segment that starts before.
  int low = 0, high = int(h.y);
  while (high - low > 1) {
    int k = (low + high) / 2;
    if (data(i + 3 + 3 * k).x <= t) low = k; else high = k;
  }
  i += 3 + 3 * low;
  return clamp(data(i + 1) + data(i + 2) * (t - data(i).x), 0., 1.);
}

void main() {
  vec2 p = pixel() - u[0].xy;
  int kind = int(vRefs.x >> 4u & 3u), i = int(vRefs.y);
  vec4 color = vColor;
  if (kind == 1) color *= gradient(p, i);
  if (kind > 1) {
    vec4 r = data(i + 2);
    vec2 q = clamp(through(p, i), r.xy, r.zw);
#ifndef BEHIND
    if (kind == 2) color *= textureLod(t2, q / vec2(textureSize(t2, 0)), 0.);
    else
#endif
    color *= textureLod(t3, q / vec2(textureSize(t3, 0)), 0.);
  }
  float c = shape(p);
  if (c > 0.) c *= clipped(p);
#ifdef BEHIND
  // Together with what is behind it, a copy of which is in t2.
  int mode = int(vRefs.x >> 8u);
  vec4 d = texelFetch(t2, ivec2(floor(p + data(i + 3).xy)), 0), s = color * c;
  if (mode == 0) {
    // It takes the place of what is there, even where it isn't opaque, but only as much as it can be seen.
    result = s + d * (1. - c * vColor.a);
    return;
  }
  vec3 both = s.rgb + d.rgb, x = s.rgb * d.a, y = d.rgb * s.a, m = s.rgb * d.rgb;
  vec3 rgb = mode == 1 ? both - x - y + m
    : mode == 3 ? both - x - y + mix(s.a * d.a - 2. * (d.a - d.rgb) * (s.a - s.rgb), 2. * m, lessThanEqual(2. * d.rgb, d.aaa))
    : mode == 4 ? both - max(x, y)
    : mode == 5 ? both - min(x, y)
    : both - 2. * min(x, y);
  float a = s.a + d.a * (1. - s.a);
  result = vec4(clamp(rgb, 0., a), a);
#else
  result = color * c;
#endif
}
