// Made by `programs.rs` from `programs.mos`, for browsers.
//! Places.pixel 40 0 200 0
void main() {
  gl_Position = place(mix(u[0].xy, u[0].zw, vec2(gl_VertexID & 1, gl_VertexID >> 1)));
}
//! pixels
struct S0_Point {
  float x_0;
  float y_1;
};
struct S1_Size {
  float width_0;
  float height_1;
};
struct mo_Run {
  uint stop;
  uint rounds;
  int blue_i0;
  int alpha_i1;
};
mo_Run run;
void mo_stop(uint code) {
  if (run.stop == 0u) { run.stop = code; }
}
int mo_clamp(int x, int least, int most) {
  if (x < least) { return least; }
  if (x > most) { return most; }
  return x;
}
bool mo_is_nan(float x) {
  return (floatBitsToUint(x) & 2147483647u) > 2139095040u;
}
int mo_whole(float x, uint site) {
  if (mo_is_nan(x) || ((x < -2147483648.0) || (x >= 2147483648.0))) {
    mo_stop(site + 4u);
    return 0;
  }
  return int(x);
}
float mo_rounded(float x) {
  float t = trunc(x);
  float rest = x - t;
  if (rest >= 0.5) { return t + 1.0; }
  if (rest <= -0.5) { return t - 1.0; }
  return t;
}
uint mo_from_channels(int r, int g, int b, int a) {
  uint high = (uint(mo_clamp(r, 0, 255)) << 24u) | (uint(mo_clamp(g, 0, 255)) << 16u);
  return high | ((uint(mo_clamp(b, 0, 255)) << 8u) | uint(mo_clamp(a, 0, 255)));
}
S0_Point make_S0_Point(float x_0, float y_1) {
  S0_Point r;
  r.x_0 = x_0;
  r.y_1 = y_1;
  return r;
}
S1_Size make_S1_Size(float width_0, float height_1) {
  S1_Size r;
  r.width_0 = width_0;
  r.height_1 = height_1;
  return r;
}
uint f0_Places_pixel(S0_Point at_l0, S1_Size size_l1) {
  int t1 = mo_whole(mo_rounded(((at_l0.x_0 / size_l1.width_0) * 255.0)), 0u);
  int t2 = mo_whole(mo_rounded(((at_l0.y_1 / size_l1.height_1) * 255.0)), 8u);
  return mo_from_channels(t1, t2, run.blue_i0, run.alpha_i1);
}
out vec4 mo_color;
void main() {
  vec2 at = pixel();
  run.stop = 0u;
  run.blue_i0 = int(((uint(u[4].x) << 16u) | uint(u[3].w)));
  run.alpha_i1 = int(((uint(u[4].z) << 16u) | uint(u[4].y)));
  int step = int(u[3].x);
  uint color = 0u;
  for (int i = 0; i < (step * step); i++) {
  run.rounds = 0u;
  float px = (floor(at.x) * float(step)) + float(i % step) + 0.5;
  float py = (floor(at.y) * float(step)) + float(i / step) + 0.5;
  float x = clamp((px * u[1].x) + (py * u[1].z) + u[2].x, 0.0, u[2].z);
  float y = clamp((px * u[1].y) + (py * u[1].w) + u[2].y, 0.0, u[2].w);
  if ((px <= u[3].y) && (py <= u[3].z)) {
  color = f0_Places_pixel(make_S0_Point(x, y), make_S1_Size(u[2].z, u[2].w));
  }
  if (run.stop != 0u) { break; }
  }
  if (run.stop != 0u) { color = 4278255615u; }
  float alpha = float(color & 255u) / 255.0;
  float share = alpha;
  if (step > 1) {
  color = run.stop;
  alpha = float(color & 255u) / 255.0;
  share = 1.0;
  }
  float red = (float((color >> 24u) & 255u) / 255.0) * share;
  float green = (float((color >> 16u) & 255u) / 255.0) * share;
  float blue = (float((color >> 8u) & 255u) / 255.0) * share;
  mo_color = vec4(red, green, blue, alpha);
}
//! stops
void main() {
  gl_Position = place(mix(u[0].xy, u[0].zw, vec2(gl_VertexID & 1, gl_VertexID >> 1)));
}
//! pixels
struct S0_Point {
  float x_0;
  float y_1;
};
struct S1_Size {
  float width_0;
  float height_1;
};
struct mo_Run {
  uint stop;
  uint rounds;
};
mo_Run run;
void mo_stop(uint code) {
  if (run.stop == 0u) { run.stop = code; }
}
uint mo_size(int x) {
  if (x < 0) { return 0u - uint(x); }
  return uint(x);
}
uint mo_quotient(uint a, uint b) {
  if ((a < 65536u) && (b < 65536u)) { return ((a + (b << 16u)) / b) - 65536u; }
  if (a < 4294967168u) { return a / b; }
  uint q = ((a >> 1u) / b) * 2u;
  if ((a - (q * b)) >= b) { q = q + 1u; }
  return q;
}
int mo_div_int(int a, int b, uint site) {
  uint y = mo_size(b);
  if (y == 0u) {
    mo_stop(site + 2u);
    y = 1u;
  }
  uint q = mo_quotient(mo_size(a), y);
  if ((a < 0) != (b < 0)) { return int(0u - q); }
  if (q > 2147483647u) { mo_stop(site + 1u); }
  return int(q);
}
bool mo_is_nan(float x) {
  return (floatBitsToUint(x) & 2147483647u) > 2139095040u;
}
bool mo_compared(bool x, float a, float b) {
  #ifdef GL_NV_shader_thread_group
  return uint(x) != 0u;
  #else
  return (!isnan(a) && !isnan(b)) && x;
  #endif
}
bool mo_less(float a, float b) {
  return mo_compared(a < b, a, b);
}
int mo_whole(float x, uint site) {
  if (mo_is_nan(x) || ((x < -2147483648.0) || (x >= 2147483648.0))) {
    mo_stop(site + 4u);
    return 0;
  }
  return int(x);
}
S0_Point make_S0_Point(float x_0, float y_1) {
  S0_Point r;
  r.x_0 = x_0;
  r.y_1 = y_1;
  return r;
}
S1_Size make_S1_Size(float width_0, float height_1) {
  S1_Size r;
  r.width_0 = width_0;
  r.height_1 = height_1;
  return r;
}
uint f0_stops(S0_Point at_l0, S1_Size size_l1) {
  if (mo_less(at_l0.x_0, (size_l1.width_0 / 2.0))) {
    return 545308927u;
  }
  if (mo_less(at_l0.y_1, (size_l1.height_1 / 2.0))) {
    mo_stop(0u + 6u);
    return 0u;
  }
  int t1 = mo_whole(floor((at_l0.x_0 / 1000.0)), 8u);
  int t2 = mo_div_int(7, t1, 16u);
  uint t3;
  if (t2 > 0) {
    t3 = 4294967295u;
  } else {
    t3 = 255u;
  }
  return t3;
}
out vec4 mo_color;
void main() {
  vec2 at = pixel();
  run.stop = 0u;
  int step = int(u[3].x);
  uint color = 0u;
  for (int i = 0; i < (step * step); i++) {
  run.rounds = 0u;
  float px = (floor(at.x) * float(step)) + float(i % step) + 0.5;
  float py = (floor(at.y) * float(step)) + float(i / step) + 0.5;
  float x = clamp((px * u[1].x) + (py * u[1].z) + u[2].x, 0.0, u[2].z);
  float y = clamp((px * u[1].y) + (py * u[1].w) + u[2].y, 0.0, u[2].w);
  if ((px <= u[3].y) && (py <= u[3].z)) {
  color = f0_stops(make_S0_Point(x, y), make_S1_Size(u[2].z, u[2].w));
  }
  if (run.stop != 0u) { break; }
  }
  if (run.stop != 0u) { color = 4278255615u; }
  float alpha = float(color & 255u) / 255.0;
  float share = alpha;
  if (step > 1) {
  color = run.stop;
  alpha = float(color & 255u) / 255.0;
  share = 1.0;
  }
  float red = (float((color >> 24u) & 255u) / 255.0) * share;
  float green = (float((color >> 16u) & 255u) / 255.0) * share;
  float blue = (float((color >> 8u) & 255u) / 255.0) * share;
  mo_color = vec4(red, green, blue, alpha);
}
//! mirror
void main() {
  gl_Position = place(mix(u[0].xy, u[0].zw, vec2(gl_VertexID & 1, gl_VertexID >> 1)));
}
//! pixels
struct S0_Point {
  float x_0;
  float y_1;
};
struct S1_Size {
  float width_0;
  float height_1;
};
struct mo_Run {
  uint stop;
  uint rounds;
};
mo_Run run;
uint mo_straight(vec4 c) {
  float alpha = floor((c.w * 255.0) + 0.5);
  if (alpha <= 0.0) { return 0u; }
  vec4 v = floor((min(c / c.w, vec4(1.0)) * 255.0) + 0.5);
  return (uint(v.x) << 24u) | (uint(v.y) << 16u) | (uint(v.z) << 8u) | uint(alpha);
}
vec4 mo_texel(ivec2 p) { return texelFetch(t0, p, 0); }
uint mo_behind(float x, float y) {
  vec2 q = vec2(floor(clamp((x * u[3].w) + (y * u[4].y) + u[4].w - 0.5, u[5].y, u[5].w) * 256.0 + 0.5) / 256.0, floor(clamp((x * u[4].x) + (y * u[4].z) + u[5].x - 0.5, u[5].z, u[6].x) * 256.0 + 0.5) / 256.0);
  vec2 part = q - floor(q);
  ivec2 a = ivec2(floor(q));
  ivec2 b = min(a + 1, ivec2(vec2(u[5].w, u[6].x)));
  vec4 above = mix(mo_texel(a), mo_texel(ivec2(b.x, a.y)), part.x);
  vec4 below = mix(mo_texel(ivec2(a.x, b.y)), mo_texel(b), part.x);
  return mo_straight(mix(above, below, part.y));
}
int mo_clamp(int x, int least, int most) {
  if (x < least) { return least; }
  if (x > most) { return most; }
  return x;
}
bool mo_compared(bool x, float a, float b) {
  #ifdef GL_NV_shader_thread_group
  return uint(x) != 0u;
  #else
  return (!isnan(a) && !isnan(b)) && x;
  #endif
}
bool mo_less(float a, float b) {
  return mo_compared(a < b, a, b);
}
uint mo_from_channels(int r, int g, int b, int a) {
  uint high = (uint(mo_clamp(r, 0, 255)) << 24u) | (uint(mo_clamp(g, 0, 255)) << 16u);
  return high | ((uint(mo_clamp(b, 0, 255)) << 8u) | uint(mo_clamp(a, 0, 255)));
}
S0_Point make_S0_Point(float x_0, float y_1) {
  S0_Point r;
  r.x_0 = x_0;
  r.y_1 = y_1;
  return r;
}
S1_Size make_S1_Size(float width_0, float height_1) {
  S1_Size r;
  r.width_0 = width_0;
  r.height_1 = height_1;
  return r;
}
uint f0_mirror(S0_Point at_l0, S1_Size size_l1, uint behind_l2) {
  if (mo_less(at_l0.x_0, 10.0)) {
    return 0u;
  }
  uint t1 = mo_behind(make_S0_Point(at_l0.x_0, (size_l1.height_1 - at_l0.y_1)).x_0, make_S0_Point(at_l0.x_0, (size_l1.height_1 - at_l0.y_1)).y_1);
  uint color_l3 = t1;
  return mo_from_channels(int((color_l3 >> 16u) & 255u), int((color_l3 >> 8u) & 255u), int((color_l3 >> 24u) & 255u), int((color_l3 >> 0u) & 255u));
}
out vec4 mo_color;
void main() {
  vec2 at = pixel();
  run.stop = 0u;
  int step = int(u[3].x);
  uint color = 0u;
  for (int i = 0; i < (step * step); i++) {
  run.rounds = 0u;
  float px = (floor(at.x) * float(step)) + float(i % step) + 0.5;
  float py = (floor(at.y) * float(step)) + float(i / step) + 0.5;
  float x = clamp((px * u[1].x) + (py * u[1].z) + u[2].x, 0.0, u[2].z);
  float y = clamp((px * u[1].y) + (py * u[1].w) + u[2].y, 0.0, u[2].w);
  if ((px <= u[3].y) && (py <= u[3].z)) {
  color = f0_mirror(make_S0_Point(x, y), make_S1_Size(u[2].z, u[2].w), 0u);
  }
  if (run.stop != 0u) { break; }
  }
  if (run.stop != 0u) { color = 4278255615u; }
  float alpha = float(color & 255u) / 255.0;
  float share = alpha;
  if (step > 1) {
  color = run.stop;
  alpha = float(color & 255u) / 255.0;
  share = 1.0;
  }
  float red = (float((color >> 24u) & 255u) / 255.0) * share;
  float green = (float((color >> 16u) & 255u) / 255.0) * share;
  float blue = (float((color >> 8u) & 255u) / 255.0) * share;
  mo_color = vec4(red, green, blue, alpha);
}
//! larger
void main() {
  gl_Position = place(mix(u[0].xy, u[0].zw, vec2(gl_VertexID & 1, gl_VertexID >> 1)));
}
//! pixels
struct S0_Point {
  float x_0;
  float y_1;
};
struct S1_Size {
  float width_0;
  float height_1;
};
struct mo_Run {
  uint stop;
  uint rounds;
};
mo_Run run;
uint mo_straight(vec4 c) {
  float alpha = floor((c.w * 255.0) + 0.5);
  if (alpha <= 0.0) { return 0u; }
  vec4 v = floor((min(c / c.w, vec4(1.0)) * 255.0) + 0.5);
  return (uint(v.x) << 24u) | (uint(v.y) << 16u) | (uint(v.z) << 8u) | uint(alpha);
}
vec4 mo_texel(ivec2 p) { return texelFetch(t0, p, 0); }
uint mo_behind(float x, float y) {
  vec2 q = vec2(floor(clamp((x * u[3].w) + (y * u[4].y) + u[4].w - 0.5, u[5].y, u[5].w) * 256.0 + 0.5) / 256.0, floor(clamp((x * u[4].x) + (y * u[4].z) + u[5].x - 0.5, u[5].z, u[6].x) * 256.0 + 0.5) / 256.0);
  vec2 part = q - floor(q);
  ivec2 a = ivec2(floor(q));
  ivec2 b = min(a + 1, ivec2(vec2(u[5].w, u[6].x)));
  vec4 above = mix(mo_texel(a), mo_texel(ivec2(b.x, a.y)), part.x);
  vec4 below = mix(mo_texel(ivec2(a.x, b.y)), mo_texel(b), part.x);
  return mo_straight(mix(above, below, part.y));
}

S0_Point make_S0_Point(float x_0, float y_1) {
  S0_Point r;
  r.x_0 = x_0;
  r.y_1 = y_1;
  return r;
}
S1_Size make_S1_Size(float width_0, float height_1) {
  S1_Size r;
  r.width_0 = width_0;
  r.height_1 = height_1;
  return r;
}
uint f0_larger(S0_Point at_l0, S1_Size size_l1, uint behind_l2) {
  uint t1 = mo_behind(make_S0_Point((at_l0.x_0 / 3.0), (at_l0.y_1 / 3.0)).x_0, make_S0_Point((at_l0.x_0 / 3.0), (at_l0.y_1 / 3.0)).y_1);
  return t1;
}
out vec4 mo_color;
void main() {
  vec2 at = pixel();
  run.stop = 0u;
  int step = int(u[3].x);
  uint color = 0u;
  for (int i = 0; i < (step * step); i++) {
  run.rounds = 0u;
  float px = (floor(at.x) * float(step)) + float(i % step) + 0.5;
  float py = (floor(at.y) * float(step)) + float(i / step) + 0.5;
  float x = clamp((px * u[1].x) + (py * u[1].z) + u[2].x, 0.0, u[2].z);
  float y = clamp((px * u[1].y) + (py * u[1].w) + u[2].y, 0.0, u[2].w);
  if ((px <= u[3].y) && (py <= u[3].z)) {
  color = f0_larger(make_S0_Point(x, y), make_S1_Size(u[2].z, u[2].w), 0u);
  }
  if (run.stop != 0u) { break; }
  }
  if (run.stop != 0u) { color = 4278255615u; }
  float alpha = float(color & 255u) / 255.0;
  float share = alpha;
  if (step > 1) {
  color = run.stop;
  alpha = float(color & 255u) / 255.0;
  share = 1.0;
  }
  float red = (float((color >> 24u) & 255u) / 255.0) * share;
  float green = (float((color >> 16u) & 255u) / 255.0) * share;
  float blue = (float((color >> 8u) & 255u) / 255.0) * share;
  mo_color = vec4(red, green, blue, alpha);
}
//! Pictured.pixel
void main() {
  gl_Position = place(mix(u[0].xy, u[0].zw, vec2(gl_VertexID & 1, gl_VertexID >> 1)));
}
//! pixels
struct S0_Point {
  float x_0;
  float y_1;
};
struct S1_Size {
  float width_0;
  float height_1;
};
struct mo_Run {
  uint stop;
  uint rounds;
  uint heights_i0;
  uint colors_i1;
};
mo_Run run;
uint mo_straight(vec4 c) {
  float alpha = floor((c.w * 255.0) + 0.5);
  if (alpha <= 0.0) { return 0u; }
  vec4 v = floor((min(c / c.w, vec4(1.0)) * 255.0) + 0.5);
  return (uint(v.x) << 24u) | (uint(v.y) << 16u) | (uint(v.z) << 8u) | uint(alpha);
}
vec2 mo_size_of(uint n) {
  if (n == 0u) { return vec2(u[3].w, u[4].x); }
  if (n == 1u) { return vec2(u[4].y, u[4].z); }
  return vec2(0.0);
}
vec4 mo_load(uint n, ivec2 p) {
  if (n == 0u) { return texelFetch(t1, p, 0); }
  if (n == 1u) { return texelFetch(t2, p, 0); }
  return vec4(0.0);
}
float mo_number(uint n, ivec2 p) { return mo_load(n, ivec2(p.x >> 2, p.y))[p.x & 3]; }
vec3 mo_around(float v, float size, bool is_smooth) {
  if (is_smooth == false) {
    float one = floor(clamp(v * size, 0.0, size - 1.0));
    return vec3(one, one, 0.0);
  }
  float q = floor((clamp((v * size) - 0.5, 0.0, size - 1.0) * 256.0) + 0.5) / 256.0;
  float first = floor(q);
  return vec3(first, min(first + 1.0, size - 1.0), q - first);
}
float mo_height(uint n, vec2 size, float x, float y, bool is_smooth) {
  vec3 across = mo_around(x, size.x, is_smooth);
  vec3 down = mo_around(y, size.y, is_smooth);
  float a = mo_number(n, ivec2(vec2(across.x, down.x)));
  float b = mo_number(n, ivec2(vec2(across.y, down.x)));
  float c = mo_number(n, ivec2(vec2(across.x, down.y)));
  float d = mo_number(n, ivec2(vec2(across.y, down.y)));
  float above = a + ((b - a) * across.z);
  float below = c + ((d - c) * across.z);
  return above + ((below - above) * down.z);
}
uint mo_picture(uint n, float x, float y, bool is_smooth) {
  vec2 size = mo_size_of(n);
  if (size.x <= 0.0) { return 0u; }
  if (size.y < 0.0) {
    float v = mo_height(n, vec2(size.x, -size.y), x, y, is_smooth);
    float light = 0.0;
    if (v > 0.0) { light = min(v, 1.0); }
    uint gray = uint(floor((light * 255.0) + 0.5));
    return (gray << 24u) | (gray << 16u) | (gray << 8u) | 255u;
  }
  vec3 across = mo_around(x, size.x, is_smooth);
  vec3 down = mo_around(y, size.y, is_smooth);
  vec4 a = mo_load(n, ivec2(vec2(across.x, down.x)));
  vec4 b = mo_load(n, ivec2(vec2(across.y, down.x)));
  vec4 c = mo_load(n, ivec2(vec2(across.x, down.y)));
  vec4 d = mo_load(n, ivec2(vec2(across.y, down.y)));
  return mo_straight(mix(mix(a, b, across.z), mix(c, d, across.z), down.z));
}
float mo_value(uint n, float x, float y, bool is_smooth) {
  vec2 size = mo_size_of(n);
  if (size.x <= 0.0) { return 0.0; }
  if (size.y < 0.0) { return mo_height(n, vec2(size.x, -size.y), x, y, is_smooth); }
  return float(mo_picture(n, x, y, is_smooth) >> 24u) / 255.0;
}
bool mo_compared(bool x, float a, float b) {
  #ifdef GL_NV_shader_thread_group
  return uint(x) != 0u;
  #else
  return (!isnan(a) && !isnan(b)) && x;
  #endif
}
bool mo_less(float a, float b) {
  return mo_compared(a < b, a, b);
}
S0_Point make_S0_Point(float x_0, float y_1) {
  S0_Point r;
  r.x_0 = x_0;
  r.y_1 = y_1;
  return r;
}
S1_Size make_S1_Size(float width_0, float height_1) {
  S1_Size r;
  r.width_0 = width_0;
  r.height_1 = height_1;
  return r;
}
uint f0_Pictured_pixel(S0_Point at_l0, S1_Size size_l1) {
  float x_l2 = (((at_l0.x_0 / size_l1.width_0) * 1.17) - 0.11);
  float y_l3 = (((at_l0.y_1 / size_l1.height_1) * 1.17) - 0.11);
  bool is_smooth_l4 = mo_less(at_l0.x_0, (size_l1.width_0 / 2.0));
  if (mo_less(at_l0.y_1, 20.0)) {
    uint t1 = mo_picture(run.heights_i0, x_l2, (y_l3 * 3.0), is_smooth_l4);
    return t1;
  }
  float t2 = mo_value(run.heights_i0, x_l2, y_l3, is_smooth_l4);
  uint t3 = mo_picture(run.colors_i1, (x_l2 + (t2 * 0.1)), y_l3, is_smooth_l4);
  return t3;
}
out vec4 mo_color;
void main() {
  vec2 at = pixel();
  run.stop = 0u;
  run.heights_i0 = 0u;
  run.colors_i1 = 1u;
  int step = int(u[3].x);
  uint color = 0u;
  for (int i = 0; i < (step * step); i++) {
  run.rounds = 0u;
  float px = (floor(at.x) * float(step)) + float(i % step) + 0.5;
  float py = (floor(at.y) * float(step)) + float(i / step) + 0.5;
  float x = clamp((px * u[1].x) + (py * u[1].z) + u[2].x, 0.0, u[2].z);
  float y = clamp((px * u[1].y) + (py * u[1].w) + u[2].y, 0.0, u[2].w);
  if ((px <= u[3].y) && (py <= u[3].z)) {
  color = f0_Pictured_pixel(make_S0_Point(x, y), make_S1_Size(u[2].z, u[2].w));
  }
  if (run.stop != 0u) { break; }
  }
  if (run.stop != 0u) { color = 4278255615u; }
  float alpha = float(color & 255u) / 255.0;
  float share = alpha;
  if (step > 1) {
  color = run.stop;
  alpha = float(color & 255u) / 255.0;
  share = 1.0;
  }
  float red = (float((color >> 24u) & 255u) / 255.0) * share;
  float green = (float((color >> 16u) & 255u) / 255.0) * share;
  float blue = (float((color >> 8u) & 255u) / 255.0) * share;
  mo_color = vec4(red, green, blue, alpha);
}
