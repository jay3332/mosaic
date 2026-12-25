"""Which macros a compiler knows for each version of the language: macros.py"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gl import *

NAMES = ["GL_NV_gpu_shader5", "GL_NV_shader_thread_group", "GL_NV_bindless_texture", "GL_NV_shader_buffer_load", "GL_EXT_gpu_shader5", "GL_ARB_gpu_shader5", "GL_OES_gpu_shader5",
         "GL_MESA_shader_integer_functions", "GL_ES", "__VERSION__ >= 310"]
for api, versions in (("es", ["300 es", "310 es", "320 es"]), ("gl", ["330 core", "430", "460"])):
    print(context(api))
    for version in versions:
        known = []
        for name in NAMES:
            test = f"#if {name}" if " " in name else f"#ifdef {name}"
            text = f"#version {version}\n{test}\n#else\nthis is wrong\n#endif\nvoid main() {{ gl_Position = vec4(0.0); }}\n"
            shader = gl("glCreateShader", C.c_uint, C.c_uint)(0x8B31)
            source = C.c_char_p(text.encode())
            gl("glShaderSource", None, C.c_uint, C.c_int, P, P)(shader, 1, C.byref(source), None)
            gl("glCompileShader", None, C.c_uint)(shader)
            ok = C.c_int()
            gl("glGetShaderiv", None, C.c_uint, C.c_uint, P)(shader, 0x8B81, C.byref(ok))
            if ok.value:
                known.append(name)
        print("  ", version, known)
