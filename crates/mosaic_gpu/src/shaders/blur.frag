// u[1]: scale and offset from pixels of the target to those of the source
// u[2]: the part of the source that is used, which doesn't always end between pixels if it is mirrored
// u[3]: whether that is mirrored beyond its edges; how many pairs of columns to average, if any; the axis to blur
// u[4]: number of weights, and the first weight
// u[5]...: distances from the center and weights, two each
out vec4 result;

vec4 at(vec2 p) {
  vec4 r = u[2];
  float w = 1.;
  if (u[3].x > 0.) {
    // Only along the axis. The centers of the outermost pixels may be beyond the other two edges as well, where the other pass mirrors them, and
    // what is in them would count too little if both did.
    vec2 size = r.zw - r.xy;
    p = mix(p, r.xy + size - abs(mod(p - r.xy, 2. * size) - size), u[3].zw);
  } else {
    // Between the outermost pixels and nothing.
    vec2 k = clamp(min(p - r.xy, r.zw - p) + .5, 0., 1.);
    w = k.x * k.y;
  }
  return w * textureLod(t3, clamp(p, floor(r.xy) + .5, ceil(r.zw) - .5) / vec2(textureSize(t3, 0)), 0.);
}

void main() {
  vec2 p = pixel() * u[1].xy + u[1].zw;
  result = vec4(0);
  int n = int(u[3].y);
  if (n > 0) {
    float h = float(n);
    if (u[3].x > 0. && any(lessThan(min(p - u[2].xy, u[2].zw - p), vec2(h)))) {
      // The average of what is inside.
      float all = 0.;
      for (int i = 0; i < 4 * n * n; i++) {
        vec2 q = p + vec2(i % (2 * n), i / (2 * n)) - h + .5;
        vec2 k = clamp(min(q - u[2].xy, u[2].zw - q) + .5, 0., 1.);
        result += k.x * k.y * textureLod(t3, q / vec2(textureSize(t3, 0)), 0.);
        all += k.x * k.y;
      }
      result /= max(all, 1e-3);
      return;
    }
    for (int i = 0; i < n * n; i++)
      result += at(p + vec2(2 * (i % n) - n + 1, 2 * (i / n) - n + 1));
    result /= float(n * n);
    return;
  }
  vec2 axis = u[3].zw;
  // Reading between two pixels doesn't give the sum of both where the picture is mirrored between them.
  bool apart = u[3].x > 0. && any(notEqual(fract(u[2]), vec4(0))) &&
    dot(min(p - u[2].xy, u[2].zw - p), axis) < 2. * u[4].x + 1.;
  result = at(p) * u[4].y;
  for (int i = 0; i < int(u[4].x); i++) {
    vec4 v = u[5 + i / 2];
    vec2 w = i % 2 == 0 ? v.xy : v.zw;
    if (apart) {
      vec2 first = floor(w.x) * axis, second = first + axis;
      result += mix(at(p + first) + at(p - first), at(p + second) + at(p - second), fract(w.x)) * w.y;
    } else {
      result += (at(p + w.x * axis) + at(p - w.x * axis)) * w.y;
    }
  }
}
