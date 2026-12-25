// Which ways to negate a comparison, or to choose by one, are right for NaN with the driver that EGL finds here.
// gcc -w negations.c -o negations -lEGL -lGLESv2 && ./negations
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES3/gl31.h>
#include <stdio.h>
#include <string.h>
#include <stdint.h>
#include <stdlib.h>
static const char *forms[] = {"!X", "((uint(X) ^ 1u) != 0u)", "((X ? 0u : 1u) != 0u)", "((X ? 0 : 1) == 1)", "((X ? 2.5 : 7.5) > 5.0)", "mo_if(X)", "mo_early(X)", "mo_loop(X)", "(X ? (a > 1e30) || true : false) ^^ true", "mo_xor(X)", "((uint(X) ^ one) != 0u)", "P"};
static const char *ops[] = {"(a < b)", "(a <= b)", "(a > b)", "(a >= b)", "(a == b)", "(a != b)"};
int main(void) {
  EGLDisplay d = eglGetPlatformDisplay(0x31DD, EGL_DEFAULT_DISPLAY, 0);
  eglInitialize(d, 0, 0); eglBindAPI(EGL_OPENGL_ES_API);
  EGLint ca[] = {EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT, EGL_SURFACE_TYPE, 0, EGL_NONE}; EGLConfig c; EGLint n; eglChooseConfig(d, ca, &c, 1, &n);
  EGLint xa[] = {EGL_CONTEXT_MAJOR_VERSION, 3, EGL_CONTEXT_MINOR_VERSION, 1, EGL_NONE};
  EGLContext x = eglCreateContext(d, n ? c : 0, 0, xa); if (!eglMakeCurrent(d, 0, 0, x)) { printf("no context %x\n", eglGetError()); return 1; }
  printf("%s\n", glGetString(GL_RENDERER));
  float v[] = {__builtin_nanf(""), 1, 2, 1000.1f, 1000.2f, -0.0f, 0, __builtin_inff()};
  for (unsigned f = 0; f < sizeof forms / sizeof *forms; f++) {
    int wrong = 0; char where[400] = "";
    for (int o = 0; o < 6; o++) {
      char body[200] = "", src[2000]; const char *s = forms[f];
      for (char *p = body; *s; s++) if (*s == 'X') p += sprintf(p, "%s", ops[o]); else { *p++ = *s; *p = 0; }
      int prec = !strcmp(forms[f], "P"); if (prec) sprintf(body, "!%s", ops[o]); sprintf(src, "#version 310 es\n#extension GL_EXT_gpu_shader5 : enable\nprecision highp float; precision highp int;\nlayout(local_size_x=1) in;\nlayout(std430,binding=0) readonly buffer A { float v[]; };\nlayout(std430,binding=1) writeonly buffer B { uint r[]; };\nconst uint one = 1u;\nbool mo_xor(bool x) { return (uint(x) ^ 1u) != 0u; }\nbool mo_if(bool x) { if (x) { return false; } else { return true; } }\nbool mo_early(bool x) { if (x) return false; return true; }\nbool mo_loop(bool x) { while (x) { return false; } return true; }\nvoid main() { float a = v[gl_GlobalInvocationID.x], b = v[gl_GlobalInvocationID.y]; %s bool t = %s; %s uint z = t ? 1u : 0u; r[gl_GlobalInvocationID.y * 8u + gl_GlobalInvocationID.x] = z; }\n", prec ? "precise" : "", body, prec ? "precise" : "");
      GLuint sh = glCreateShader(GL_COMPUTE_SHADER), p = glCreateProgram(); const char *q = src; glShaderSource(sh, 1, &q, 0); glCompileShader(sh); glAttachShader(p, sh); glLinkProgram(p);
      GLint ok; glGetProgramiv(p, GL_LINK_STATUS, &ok); if (!ok) { char l[500]; glGetShaderInfoLog(sh, 500, 0, l); printf("%s: %s\n", body, l); wrong = -1; break; }
      GLuint b[2]; glGenBuffers(2, b); glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 0, b[0]); glBufferData(GL_SHADER_STORAGE_BUFFER, sizeof v, v, GL_STATIC_DRAW);
      glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 1, b[1]); glBufferData(GL_SHADER_STORAGE_BUFFER, 256, 0, GL_STATIC_READ);
      glUseProgram(p); glDispatchCompute(8, 8, 1); glMemoryBarrier(GL_BUFFER_UPDATE_BARRIER_BIT);
      uint32_t *r = glMapBufferRange(GL_SHADER_STORAGE_BUFFER, 0, 256, GL_MAP_READ_BIT);
      int w = 0;
      for (int j = 0; j < 8; j++) for (int i = 0; i < 8; i++) { float A = v[i], B = v[j]; int t[] = {A < B, A <= B, A > B, A >= B, A == B, A != B}; if (r[j * 8 + i] != (unsigned)!t[o]) w++; }
      if (w) sprintf(where + strlen(where), " %s:%d", ops[o], w); wrong += w;
    }
    printf("%-28s %d wrong%s\n", forms[f], wrong, where);
  }
}
