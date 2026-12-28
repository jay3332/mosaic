"""OpenGL without a screen, with ctypes: contexts of the driver that EGL finds, and shaders that go from words to words."""
import ctypes as C, struct, sys

P = C.c_void_p
egl_lib = C.CDLL("libEGL.so.1")
egl_lib.eglGetProcAddress.restype = P
egl_lib.eglGetProcAddress.argtypes = [C.c_char_p]
egl_lib.eglQueryString.restype = C.c_char_p
egl_lib.eglQueryString.argtypes = [P, C.c_int]
egl_lib.eglInitialize.argtypes = [P, P, P]
egl_lib.eglCreateContext.restype = P
egl_lib.eglCreateContext.argtypes = [P, P, P, P]
egl_lib.eglMakeCurrent.argtypes = [P] * 4
CACHE = {}


def gl(name, res, *args):
    if name not in CACHE:
        CACHE[name] = C.CFUNCTYPE(res, *args)(egl_lib.eglGetProcAddress(name.encode()))
    return CACHE[name]


def context(api="es", version=None):
    """Makes a context current. `api` is `es` or `gl`."""
    platform = gl("eglGetPlatformDisplayEXT", P, C.c_int, P, P)
    display = None
    vendor = egl_lib.eglQueryString(None, 0x3055) or b""
    if b"EGL_MESA_platform_surfaceless" in vendor:
        display = platform(0x31DD, None, None)
    if not display or not egl_lib.eglInitialize(display, None, None):
        found, count = (P * 16)(), C.c_int()
        gl("eglQueryDevicesEXT", C.c_uint, C.c_int, P, P)(16, found, C.byref(count))
        for i in range(count.value):
            display = platform(0x313F, found[i], None)
            if display and egl_lib.eglInitialize(display, None, None):
                break
    egl_lib.eglBindAPI(0x30A0 if api == "es" else 0x30A2)
    tries = [version] if version else ([(3, 2), (3, 1), (3, 0)] if api == "es" else [(4, 6), (4, 5), (4, 3), (3, 3)])
    for major, minor in tries:
        wanted = [0x3098, major, 0x30FB, minor] + ([] if api == "es" else [0x30FD, 1]) + [0x3038]
        made = egl_lib.eglCreateContext(display, None, None, (C.c_int * len(wanted))(*wanted))
        if made and egl_lib.eglMakeCurrent(display, None, None, made):
            text = gl("glGetString", C.c_char_p, C.c_uint)
            return f"{text(0x1F01).decode()} | {text(0x1F02).decode()}"
    sys.exit("no context")


class Refused(Exception):
    pass


def program(parts):
    """Compiles and links. `parts` has a kind and a text for each shader."""
    made = gl("glCreateProgram", C.c_uint)()
    ok = C.c_int()
    for kind, text in parts:
        shader = gl("glCreateShader", C.c_uint, C.c_uint)(kind)
        source = C.c_char_p(text.encode())
        gl("glShaderSource", None, C.c_uint, C.c_int, P, P)(shader, 1, C.byref(source), None)
        gl("glCompileShader", None, C.c_uint)(shader)
        gl("glGetShaderiv", None, C.c_uint, C.c_uint, P)(shader, 0x8B81, C.byref(ok))
        if not ok.value:
            log = C.create_string_buffer(8000)
            gl("glGetShaderInfoLog", None, C.c_uint, C.c_int, P, P)(shader, 8000, None, log)
            raise Refused(log.value.decode())
        gl("glAttachShader", None, C.c_uint, C.c_uint)(made, shader)
        gl("glDeleteShader", None, C.c_uint)(shader)
    gl("glLinkProgram", None, C.c_uint)(made)
    gl("glGetProgramiv", None, C.c_uint, C.c_uint, P)(made, 0x8B82, C.byref(ok))
    if not ok.value:
        log = C.create_string_buffer(8000)
        gl("glGetProgramInfoLog", None, C.c_uint, C.c_int, P, P)(made, 8000, None, log)
        raise Refused("link: " + log.value.decode())
    return made


def compute(text, words, out, groups=1):
    """Buffer 0 has `words`, and buffer 1 gets `out` words."""
    made = program([(0x91B9, text)])
    names = (C.c_uint * 2)()
    gl("glGenBuffers", None, C.c_int, P)(2, names)
    bind = gl("glBindBufferBase", None, C.c_uint, C.c_uint, C.c_uint)
    data = gl("glBufferData", None, C.c_uint, C.c_ssize_t, P, C.c_uint)
    bind(0x90D2, 0, names[0])
    data(0x90D2, 4 * max(1, len(words)), (C.c_uint * max(1, len(words)))(*words), 0x88E4)
    bind(0x90D2, 1, names[1])
    data(0x90D2, 4 * out, (C.c_uint * out)(), 0x88E1)
    gl("glUseProgram", None, C.c_uint)(made)
    gl("glDispatchCompute", None, C.c_uint, C.c_uint, C.c_uint)(groups, 1, 1)
    gl("glMemoryBarrier", None, C.c_uint)(0xFFFFFFFF)
    at = gl("glMapBufferRange", P, C.c_uint, C.c_ssize_t, C.c_ssize_t, C.c_uint)(0x90D2, 0, 4 * out, 1)
    found = list((C.c_uint * out).from_address(at))
    gl("glUnmapBuffer", C.c_uint, C.c_uint)(0x90D2)
    gl("glDeleteBuffers", None, C.c_int, P)(2, names)
    gl("glDeleteProgram", None, C.c_uint)(made)
    error = gl("glGetError", C.c_uint)()
    assert error == 0, hex(error)
    return found


READY = {}


def pixels(head, text, words, out):
    """A shader for pixels, which reads `arguments` and writes `result`, a word for each pixel of one row."""
    vertex = head + "void main() { gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0); }\n"
    made = program([(0x8B31, vertex), (0x8B30, head + text)])
    if not READY:
        array = C.c_uint()
        gl("glGenVertexArrays", None, C.c_int, P)(1, C.byref(array))
        gl("glBindVertexArray", None, C.c_uint)(array.value)
        READY["array"] = array.value
    names = (C.c_uint * 2)()
    gl("glGenTextures", None, C.c_int, P)(2, names)

    def texture(name, width, data):
        gl("glBindTexture", None, C.c_uint, C.c_uint)(0x0DE1, name)
        for what in (0x2801, 0x2800):
            gl("glTexParameteri", None, C.c_uint, C.c_uint, C.c_int)(0x0DE1, what, 0x2600)
        full = gl("glTexImage2D", None, C.c_uint, C.c_int, C.c_int, C.c_int, C.c_int, C.c_int, C.c_uint, C.c_uint, P)
        full(0x0DE1, 0, 0x8236, width, 1, 0, 0x8D94, 0x1405, data)

    texture(names[0], out, None)
    frame = C.c_uint()
    gl("glGenFramebuffers", None, C.c_int, P)(1, C.byref(frame))
    gl("glBindFramebuffer", None, C.c_uint, C.c_uint)(0x8D40, frame.value)
    gl("glFramebufferTexture2D", None, C.c_uint, C.c_uint, C.c_uint, C.c_uint, C.c_int)(0x8D40, 0x8CE0, 0x0DE1, names[0], 0)
    texture(names[1], max(1, len(words)), (C.c_uint * max(1, len(words)))(*words))
    gl("glUseProgram", None, C.c_uint)(made)
    gl("glViewport", None, C.c_int, C.c_int, C.c_int, C.c_int)(0, 0, out, 1)
    gl("glDrawArrays", None, C.c_uint, C.c_int, C.c_int)(4, 0, 3)
    # Only this form of reading is promised for whole numbers.
    all_ = (C.c_uint * (4 * out))()
    gl("glReadPixels", None, C.c_int, C.c_int, C.c_int, C.c_int, C.c_uint, C.c_uint, P)(0, 0, out, 1, 0x8D99, 0x1405, all_)
    gl("glDeleteFramebuffers", None, C.c_int, P)(1, C.byref(frame))
    gl("glDeleteTextures", None, C.c_int, P)(2, names)
    gl("glDeleteProgram", None, C.c_uint)(made)
    error = gl("glGetError", C.c_uint)()
    assert error == 0, hex(error)
    return list(all_)[::4]


def bits(x):
    return struct.unpack("I", struct.pack("f", x))[0]


def number(word):
    return struct.unpack("f", struct.pack("I", word))[0]
