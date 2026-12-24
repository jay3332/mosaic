#!/usr/bin/env python3
"""Makes the files that tests/corpus.rs decodes, and what they must look like.

    generate.py                      writes the small files next to this script
    generate.py --large DIR [PHOTO]  writes a few hundred larger ones, for MOSAIC_IMAGE_CORPUS=DIR

Needs Pillow, NumPy, resvg_py, and ImageMagick 6 or 7. The expected pixels come from their decoders, never from ours.
cases.txt has one line per file: name, name of the expected picture, largest and average difference allowed per channel
(after premultiplying), and for animations the duration of each frame in milliseconds. The expected picture of an
animation has its frames below each other.
"""

import io
import os
import random
import re
import shutil
import struct
import subprocess
import sys
import zlib

import numpy as np
import resvg_py
from PIL import Image, ImageCms, ImageOps

HERE = os.path.dirname(os.path.abspath(__file__))
CONVERT = shutil.which("magick") or shutil.which("convert")


class Corpus:
    def __init__(self, folder):
        self.folder = folder
        self.lines = []
        self.expected = {}
        os.makedirs(folder, exist_ok=True)
        for name in os.listdir(folder):
            if name.split(".")[-1] in ("png", "jpg", "webp", "gif", "svg", "txt"):
                os.remove(os.path.join(folder, name))

    def add(self, name, data, expected, largest=0, average=0.0, durations=()):
        """`expected` is a picture, or a list of them for an animation."""
        with open(os.path.join(self.folder, name), "wb") as f:
            f.write(data)
        frames = expected if isinstance(expected, list) else [expected]
        stack = np.concatenate([np.asarray(f.convert("RGBA")) for f in frames])
        # Files with the same pixels share the expected picture.
        key = stack.shape, stack.tobytes()
        if key not in self.expected:
            self.expected[key] = f"expected-{len(self.expected):03}.png"
            path = os.path.join(self.folder, self.expected[key])
            Image.fromarray(stack, "RGBA").save(path, optimize=True)
        times = ",".join(str(d) for d in durations)
        self.lines.append(f"{name} {self.expected[key]} {largest} {average} {times}".rstrip())

    def finish(self):
        with open(os.path.join(self.folder, "cases.txt"), "w") as f:
            f.write("\n".join(self.lines) + "\n")
        size = sum(os.path.getsize(os.path.join(self.folder, n)) for n in os.listdir(self.folder))
        print(f"{len(self.lines)} files, {size // 1024} kB with expected pictures")


def magick(data, *args, source="-", target="png:-"):
    return subprocess.run([CONVERT, source, *args, target], input=data, capture_output=True, check=True).stdout


def by_magick(data, kind, size):
    """Decodes a still picture with ImageMagick."""
    raw = magick(data, "-depth", "8", source=f"{kind}:-", target="RGBA:-")
    return Image.frombytes("RGBA", size, raw)


def by_pillow(data):
    im = Image.open(io.BytesIO(data))
    im.load()
    return im


def png_bytes(im):
    f = io.BytesIO()
    im.save(f, "PNG")
    return f.getvalue()


def save(im, **options):
    f = io.BytesIO()
    im.save(f, **options)
    return f.getvalue()


PHOTO = None


def picture(w, h, seed=0, channels=3):
    """Smooth areas, edges and some noise, or a part of a photo."""
    rng = np.random.default_rng(seed + w * 1000 + h)
    if PHOTO is not None and seed % 2 == 0 and PHOTO.width > w and PHOTO.height > h:
        x, y = rng.integers(PHOTO.width - w), rng.integers(PHOTO.height - h)
        a = np.asarray(PHOTO.crop((x, y, x + w, y + h))).astype(float)
    else:
        y, x = np.mgrid[0:h, 0:w].astype(float)
        a = np.stack([
            128 + 100 * np.sin(x / 9 + seed) * np.cos(y / 7),
            40 + 180 * x / max(w - 1, 1),
            220 - 190 * y / max(h - 1, 1),
        ], axis=-1)
        r = min(w, h) / 3
        disc = (x - w * 0.6) ** 2 + (y - h * 0.4) ** 2 < r * r
        a[disc] = [230, 60, 20]
        a[h * 2 // 3:, :w // 3] = [15, 15, 40]
        a += rng.normal(0, 3, a.shape)
    if channels == 4:
        y, x = np.mgrid[0:h, 0:w].astype(float)
        alpha = 255 * np.clip(1.4 - np.hypot(x - w / 2, y - h / 2) / (max(w, h) / 2 + 1), 0, 1)
        a = np.dstack([a, alpha])
    return Image.fromarray(np.clip(a, 0, 255).astype(np.uint8), "RGBA" if channels == 4 else "RGB")


# PNG, written here to have every combination of features.


def chunk(name, data):
    return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))


def write_png(samples, depth, color, interlaced=False, before=(), level=9, strategy=0, parts=1, rng=None):
    """`samples` is height × width × channels, with values that fit the depth."""
    rng = rng or random.Random(1)
    h, w, channels = samples.shape

    def rows(part):
        out = bytearray()
        bpp = max(1, channels * depth // 8)
        above = None
        for row in part:
            if depth == 16:
                raw = row.astype(">u2").tobytes()
            elif depth == 8:
                raw = row.astype(np.uint8).tobytes()
            else:
                bits = "".join(format(int(v), f"0{depth}b") for v in row.flatten())
                bits += "0" * (-len(bits) % 8)
                raw = int(bits, 2).to_bytes(len(bits) // 8, "big")
            above = above or bytes(len(raw))
            kind = rng.randrange(5)
            out.append(kind)
            for i, v in enumerate(raw):
                a = raw[i - bpp] if i >= bpp else 0
                b = above[i]
                c = above[i - bpp] if i >= bpp else 0
                p = a + b - c
                best = min((abs(p - a), 0, a), (abs(p - b), 1, b), (abs(p - c), 2, c))[2]
                out.append((v - [0, a, b, (a + b) // 2, best][kind]) & 255)
            above = raw
        return bytes(out)

    if interlaced:
        passes = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)]
        data = b"".join(rows(samples[y::dy, x::dx]) for x, y, dx, dy in passes if x < w and y < h)
    else:
        data = rows(samples)
    packer = zlib.compressobj(level, zlib.DEFLATED, 15, 9, strategy)
    data = packer.compress(data) + packer.flush()
    step = -(-len(data) // parts)
    out = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, depth, color, 0, 0, interlaced))
    for name, extra in before:
        out += chunk(name, extra)
    for i in range(0, len(data), step):
        out += chunk(b"IDAT", data[i:i + step])
    return out + chunk(b"IEND", b"")


def channels_of(color):
    return {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[color]


def add_png(corpus, sizes):
    rng = random.Random(7)
    count = 0
    for w, h in sizes:
        base = np.asarray(picture(w, h, count, 4)).astype(np.uint32)
        noise = np.random.default_rng(count).integers(0, 257, base.shape)
        wide = np.minimum(base * 257 + noise, 65535)
        gray = wide[..., :3].mean(axis=-1, keepdims=True).astype(np.uint32)
        for color, depths in ((0, (1, 2, 4, 8, 16)), (2, (8, 16)), (3, (1, 2, 4, 8)), (4, (8, 16)), (6, (8, 16))):
            for depth in depths:
                for interlaced in (False, True):
                    for clear in (False, True) if color in (0, 2, 3) else (False,):
                        before = []
                        if color == 3:
                            n = 1 << depth
                            palette = np.random.default_rng(depth).integers(0, 256, (n, 3), np.uint8)
                            before.append((b"PLTE", palette.tobytes()))
                            if clear:
                                before.append((b"tRNS", bytes((i * 37 + 5) % 256 for i in range(min(n, 200)))))
                            samples = (gray * n) >> 16
                        else:
                            samples = {0: gray, 2: wide[..., :3], 4: np.dstack([gray, wide[..., 3]]), 6: wide}[color]
                            samples = samples >> (16 - depth)
                            if clear:
                                key = samples[h // 2, w // 2]
                                before.append((b"tRNS", struct.pack(f">{len(key)}H", *key)))
                        data = write_png(samples, depth, color, interlaced, before, rng.choice((1, 6, 9)),
                                         rng.choice((0, 0, zlib.Z_FILTERED, zlib.Z_HUFFMAN_ONLY, zlib.Z_RLE, zlib.Z_FIXED)),
                                         rng.choice((1, 1, 2, 5)), rng)
                        expected = by_magick(data, "png", (w, h))
                        if depth == 16:
                            # ImageMagick rounds down.
                            near = np.asarray(expected).copy()
                            exact = (samples * 255 + 32767) // 65535
                            near[..., :3] = exact[..., :3] if channels_of(color) > 2 else exact[..., :1]
                            if color & 4:
                                near[..., 3] = exact[..., -1]
                            assert np.abs(near.astype(int) - np.asarray(expected)).max() <= 1
                            expected = Image.fromarray(near, "RGBA")
                        # Pillow keeps too little of 16 bits, and compares the transparent gray after scaling it.
                        if depth < 16 and not (clear and color == 0 and depth in (2, 4)):
                            check_with_pillow(data, expected)
                        name = f"png-{color}-{depth}{'i' if interlaced else ''}{'t' if clear else ''}-{w}x{h}.png"
                        corpus.add(name, data, expected)
                        count += 1


def check_with_pillow(data, expected):
    """The two references must agree."""
    a = premultiplied(by_pillow(data).convert("RGBA"))
    b = premultiplied(expected)
    assert np.abs(a - b).max() <= 1, "Pillow and ImageMagick disagree"


def premultiplied(im):
    a = np.asarray(im.convert("RGBA")).astype(float)
    a[..., :3] *= a[..., 3:] / 255
    return a


def matrix_profile(primaries, curve):
    """An ICC profile from three colors in XYZ (D50) and the bytes of a curve tag."""
    def xyz(v):
        return b"XYZ \0\0\0\0" + b"".join(struct.pack(">i", round(x * 65536)) for x in v)

    text = b"text\0\0\0\0none\0\0\0\0"
    desc = b"desc\0\0\0\0" + struct.pack(">I", 5) + b"test\0" + bytes(78)
    tags = [(b"desc", desc), (b"cprt", text), (b"wtpt", xyz((0.9642, 1.0, 0.8249)))]
    tags += [(n, xyz(p)) for n, p in zip((b"rXYZ", b"gXYZ", b"bXYZ"), primaries)]
    tags += [(n, curve) for n in (b"rTRC", b"gTRC", b"bTRC")]
    table, body = b"", b""
    start = 132 + 12 * len(tags)
    for name, data in tags:
        data += bytes(-len(data) % 4)
        table += name + struct.pack(">II", start + len(body), len(data))
        body += data
    size = start + len(body)
    head = struct.pack(">I4sI4s4s4s", size, b"lcms", 0x02200000, b"mntr", b"RGB ", b"XYZ ")
    head += bytes(12) + b"acsp" + bytes(28) + struct.pack(">iii", 63190, 65536, 54061)
    head += bytes(128 - len(head))
    return head + struct.pack(">I", len(tags)) + table + body


SRGB_CURVE = b"curv\0\0\0\0" + struct.pack(">I", 1024) + b"".join(
    struct.pack(">H", round(65535 * (x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4)))
    for x in (i / 1023 for i in range(1024)))
P3 = matrix_profile([(0.51512, 0.24120, -0.00105), (0.29198, 0.69225, 0.04189), (0.15710, 0.06657, 0.78407)],
                    SRGB_CURVE)
ADOBE = matrix_profile([(0.60974, 0.31111, 0.01947), (0.20528, 0.62567, 0.06087), (0.14919, 0.06322, 0.74457)],
                       b"curv\0\0\0\0\0\0\0\x01\x02\x33\0\0")


def to_srgb(im, profile):
    """What lcms, which is part of Pillow, makes of the profile."""
    alpha = im.getchannel("A") if im.mode == "RGBA" else None
    out = ImageCms.profileToProfile(im.convert("RGB"), ImageCms.ImageCmsProfile(io.BytesIO(profile)),
                                    ImageCms.createProfile("sRGB"), ImageCms.Intent.RELATIVE_COLORIMETRIC,
                                    outputMode="RGB")
    if alpha:
        out.putalpha(alpha)
    return out


def exif(orientation):
    e = Image.Exif()
    e[0x0112] = orientation
    return e


def add_meta(corpus, w, h):
    """Color profiles and orientation in every format that has them."""
    im = picture(w, h, 1)
    alpha = picture(w, h, 1, 4)
    for name, profile in (("p3", P3), ("adobe", ADOBE)):
        corpus.add(f"png-{name}.png", save(alpha, format="PNG", icc_profile=profile), to_srgb(alpha, profile), 2, 0.3)
        data = save(im, format="JPEG", quality=95, icc_profile=profile)
        corpus.add(f"jpeg-{name}.jpg", data, to_srgb(by_pillow(data), profile), 3, 0.4)
        data = save(im, format="WEBP", lossless=True, icc_profile=profile)
        corpus.add(f"webp-{name}.webp", data, to_srgb(im, profile), 2, 0.3)
    code_points = write_png(np.asarray(im).astype(np.uint32), 8, 2, before=[(b"cICP", bytes((12, 13, 0, 1)))])
    corpus.add("png-cicp.png", code_points, to_srgb(im, P3), 2, 0.3)
    for o in range(1, 9):
        data = save(im, format="JPEG", quality=90, exif=exif(o))
        corpus.add(f"jpeg-turned-{o}.jpg", data, ImageOps.exif_transpose(by_pillow(data)), 1, 0.2)
    data = save(alpha, format="PNG", exif=exif(6))
    corpus.add("png-turned.png", data, ImageOps.exif_transpose(by_pillow(data)))
    data = save(alpha, format="WEBP", lossless=True, exact=True, exif=exif(8))
    # Browsers show it as it is.
    corpus.add("webp-turned.webp", data, by_pillow(data))


# JPEG. Pillow and ImageMagick write most kinds. The rest comes from this small encoder.

ZIGZAG = [0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7,
          14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46,
          53, 60, 61, 54, 47, 55, 62, 63]


def write_jpeg(im, factors, scans, restart=0, step=6, wide_table=False):
    """Sequential, with these sampling factors, and the components of each scan. Some codes have 12 bits, others 4 or 8."""
    dc_symbols = list(range(12))
    ac_symbols = [0] + sorted(r << 4 | s for r in range(16) for s in range(1, 11)) + [0xf0]
    dc_codes = {s: format(s, "04b") for s in dc_symbols}
    ac_codes = {s: format(i if i < 100 else 100 * 16 + i - 100, "08b" if i < 100 else "012b")
                for i, s in enumerate(ac_symbols)}

    ycc = np.asarray(im.convert("YCbCr")).astype(float) if len(factors) == 3 else np.asarray(im.convert("L"))[..., None]
    h_max, v_max = max(h for h, _ in factors), max(v for _, v in factors)
    w, h = im.size
    units = -(-w // (8 * h_max)), -(-h // (8 * v_max))
    basis = np.array([[(0.5 if u else 0.5 ** 0.5 / 2 * 1) * np.cos((2 * x + 1) * u * np.pi / 16) for x in range(8)]
                      for u in range(8)])
    planes = []
    for i, (fh, fv) in enumerate(factors):
        ph, pv = units[0] * 8 * fh, units[1] * 8 * fv
        ys = np.minimum(((np.arange(pv) + 0.5) * v_max / fv).astype(int), h - 1)
        xs = np.minimum(((np.arange(ph) + 0.5) * h_max / fh).astype(int), w - 1)
        planes.append(ycc[..., i][np.ix_(ys, xs)] - 128)

    def bits_of(v):
        size = int(abs(v)).bit_length()
        return size, format(v if v >= 0 else v + (1 << size) - 1, f"0{size}b") if size else ""

    def block(plane, x, y, last):
        f = basis @ planes[plane][y * 8:y * 8 + 8, x * 8:x * 8 + 8] @ basis.T
        q = np.round(f / step).astype(int).flatten()[ZIGZAG]
        size, extra = bits_of(int(q[0]) - last)
        out = [dc_codes[size] + extra]
        zeros = 0
        for v in q[1:]:
            if v == 0:
                zeros += 1
                continue
            while zeros > 15:
                out.append(ac_codes[0xf0])
                zeros -= 16
            size, extra = bits_of(int(v))
            out.append(ac_codes[zeros << 4 | size] + extra)
            zeros = 0
        if zeros:
            out.append(ac_codes[0])
        return "".join(out), int(q[0])

    def segment(marker, data):
        return bytes((0xff, marker)) + struct.pack(">H", len(data) + 2) + data

    out = b"\xff\xd8"
    if wide_table:
        out += segment(0xdb, b"\x10" + struct.pack(">64H", *[step] * 64))
    else:
        out += segment(0xdb, b"\0" + bytes([step] * 64))
    out += segment(0xc0, struct.pack(">BHHB", 8, h, w, len(factors))
                   + b"".join(bytes((i + 1, fh << 4 | fv, 0)) for i, (fh, fv) in enumerate(factors)))
    for kind, symbols, codes in ((0x00, dc_symbols, dc_codes), (0x10, ac_symbols, ac_codes)):
        counts = [sum(len(c) == n for c in codes.values()) for n in range(1, 17)]
        out += segment(0xc4, bytes([kind] + counts + symbols))
    if restart:
        out += segment(0xdd, struct.pack(">H", restart))
    for scan in scans:
        out += segment(0xda, bytes([len(scan)]) + b"".join(bytes((c + 1, 0)) for c in scan) + b"\0\x3f\0")
        if len(scan) > 1:
            grid = units
            parts = [(c, dx, dy) for c in scan for dy in range(factors[c][1]) for dx in range(factors[c][0])]
        else:
            fh, fv = factors[scan[0]]
            grid = -(-(-(-w * fh // h_max)) // 8), -(-(-(-h * fv // v_max)) // 8)
            parts = [(scan[0], 0, 0)]
        last, text, done, marker = [0] * len(factors), [], 0, 0

        def flush():
            s = "".join(text)
            s += "1" * (-len(s) % 8)
            return int(s, 2).to_bytes(len(s) // 8, "big").replace(b"\xff", b"\xff\0") if s else b""

        for y in range(grid[1]):
            for x in range(grid[0]):
                if restart and done == restart:
                    out += flush() + bytes((0xff, 0xd0 + marker))
                    last, text, done, marker = [0] * len(factors), [], 0, (marker + 1) % 8
                done += 1
                for c, dx, dy in parts:
                    fh, fv = factors[c] if len(scan) > 1 else (1, 1)
                    s, last[c] = block(c, x * fh + dx, y * fv + dy, last[c])
                    text.append(s)
        out += flush()
    return out + b"\xff\xd9"


def add_jpeg(corpus, sizes, full):
    def add(name, data, largest=1, average=0.1):
        im = by_pillow(data)
        corpus.add(name, data, im.convert("RGB"), largest, average)

    for i, (w, h) in enumerate(sizes):
        im = picture(w, h, i)
        size = f"{w}x{h}"
        for mode, sampling in (("444", "4:4:4"), ("422", "4:2:2"), ("420", "4:2:0"), ("411", "4:1:1")):
            for progressive in (False, True):
                quality = (30, 75, 88, 97)[(i + progressive) % 4]
                name = f"jpeg-{mode}{'p' if progressive else ''}-{size}.jpg"
                add(name, save(im, format="JPEG", quality=quality, subsampling=sampling, progressive=progressive))
        for progressive in (False, True):
            p = "p" if progressive else ""
            add(f"jpeg-gray{p}-{size}.jpg", save(im.convert("L"), format="JPEG", quality=80, progressive=progressive))
            cmyk = save(im.convert("CMYK"), format="JPEG", quality=85, progressive=progressive)
            add(f"jpeg-cmyk{p}-{size}.jpg", cmyk, 2, 0.6)
            # The same data, but said to be brightness and differences.
            at = cmyk.index(b"Adobe") + 11
            add(f"jpeg-ycck{p}-{size}.jpg", cmyk[:at] + b"\2" + cmyk[at + 1:], 2, 0.6)
        add(f"jpeg-rgb-{size}.jpg", save(im, format="JPEG", quality=85, keep_rgb=True))
        add(f"jpeg-restart-{size}.jpg", save(im, format="JPEG", quality=70, restart_marker_blocks=2))
        add(f"jpeg-restartp-{size}.jpg",
            save(im, format="JPEG", quality=70, restart_marker_rows=1, progressive=True))
        for factors in ("1x2", "2x4", "4x2") if full else ("1x2",):
            data = magick(png_bytes(im), "-sampling-factor", factors, "-quality", "85", target="jpeg:-")
            add(f"jpeg-{factors}-{size}.jpg", data)
        add(f"jpeg-scans-{size}.jpg", write_jpeg(im, [(2, 2), (1, 1), (1, 1)], [[0], [1], [2]], wide_table=True))
        add(f"jpeg-scans2-{size}.jpg", write_jpeg(im, [(2, 1), (1, 1), (2, 1)], [[0], [2, 1]], restart=3))
        add(f"jpeg-mixed-{size}.jpg", write_jpeg(im, [(2, 2), (1, 2), (2, 1)], [[0, 1, 2]], restart=1))


# WebP and GIF


def add_webp(corpus, sizes, full):
    def add(name, data, largest=1, average=0.1):
        corpus.add(name, data, by_pillow(data).convert("RGBA"), largest, average)

    for i, (w, h) in enumerate(sizes):
        im, alpha = picture(w, h, i), picture(w, h, i, 4)
        size = f"{w}x{h}"
        for method in (0, 3, 6):
            quality = (5, 50, 95)[(method // 3 + i) % 3]
            add(f"webp-lossy-{method}-{size}.webp", save(im, format="WEBP", quality=quality, method=method))
            data = save(alpha, format="WEBP", quality=quality, method=method, alpha_quality=(100, 60)[i % 2])
            add(f"webp-alpha-{method}-{size}.webp", data)
            add(f"webp-lossless-{method}-{size}.webp",
                save(alpha if method else im, format="WEBP", lossless=True, quality=method * 16, method=method), 0, 0)
        few = im.quantize(13).convert("RGB")
        add(f"webp-palette-{size}.webp", save(few, format="WEBP", lossless=True), 0, 0)
        add(f"webp-palette2-{size}.webp", save(im.convert("1").convert("RGB"), format="WEBP", lossless=True), 0, 0)
        settings = [("simple", ["filter-type=0", "filter-strength=60"]), ("sharp", ["filter-sharpness=6", "filter-strength=90"]),
                    ("parts", ["partitions=3", "segments=4", "sns-strength=100"]), ("raw", ["alpha-compression=0"]),
                    ("lines", ["alpha-filtering=1", "segments=1"]), ("blocks", ["alpha-filtering=2", "preprocessing=2"])]
        for name, define in settings if full else settings[:5]:
            options = [o for d in define for o in ("-define", f"webp:{d}")]
            data = magick(png_bytes(alpha), "-quality", str((20, 70, 40)[i % 3]), *options, target="webp:-")
            add(f"webp-{name}-{size}.webp", data)
    # Animations: whole frames and parts, blended and replaced, lossy and lossless.
    w, h = sizes[0]
    for name, options in (("lossy", {"quality": 60}), ("lossless", {"lossless": True}),
                          ("mixed", {"allow_mixed": True, "minimize_size": True})):
        frames = moving(w, h, 5)
        times = [40, 70, 100, 130, 500]
        data = save(frames[0], format="WEBP", save_all=True, append_images=frames[1:], duration=times, loop=3, **options)
        shown, durations = play(data)
        corpus.add(f"webp-moving-{name}.webp", data, shown, 2, 0.2, durations)


def moving(w, h, count, binary=False):
    """Frames with something that moves over something that stays, partly transparent."""
    frames = []
    for i in range(count):
        a = np.asarray(picture(w, h, 3, 4)).copy()
        a[h // 5:h // 2, i * w // 8:i * w // 8 + w // 4] = [(40 * i) % 256, 200, 90, 255 if i % 2 else 120]
        a[h * 3 // 4:, w // 2:] = 0 if i == 2 else a[h * 3 // 4:, w // 2:]
        if binary:
            a[..., 3] = np.where(a[..., 3] > 100, 255, 0)
            a[a[..., 3] == 0] = 0
        frames.append(Image.fromarray(a, "RGBA"))
    return frames


def play(data):
    """All frames as Pillow shows them, with durations as browsers do."""
    im = Image.open(io.BytesIO(data))
    frames, durations = [], []
    for i in range(im.n_frames):
        im.seek(i)
        frames.append(im.convert("RGBA"))
        duration = round(im.info.get("duration", 0))
        durations.append(duration if duration > 10 else 100)
    return frames, durations


def add_apng(corpus, w, h):
    # Pillow does not blend half transparent pixels as the format says, and "restore" with "over" keeps the last frame.
    # The layers below have both.
    frames = moving(w, h, 5, binary=True)
    for name, dispose, blend in (("keep", 0, 0), ("over", 0, 1), ("clear", 1, 1), ("mixed", [0, 2, 1, 0, 2], [0, 1, 0, 1, 1])):
        data = save(frames[0], format="PNG", save_all=True, append_images=frames[1:], duration=[5, 50, 60, 70, 80],
                    disposal=dispose, blend=blend)
        shown, durations = play(data)
        corpus.add(f"apng-{name}.png", data, shown, durations=durations)
    data = save(frames[0], format="PNG", save_all=True, append_images=frames[1:3], default_image=True, duration=20)
    corpus.add("apng-other-default.png", data, frames[1:3], durations=[20, 20])

    # Half transparent parts, put together here.
    rng = np.random.default_rng(3)
    canvas = np.zeros((h, w, 4))
    out, shown, durations = [], [], []
    for i in range(12):
        fw, fh = (w, h) if i == 0 else (int(rng.integers(1, w)), int(rng.integers(1, h)))
        x, y = int(rng.integers(0, w - fw + 1)), int(rng.integers(0, h - fh + 1))
        dispose, blend = (int(rng.integers(0, 3)), int(rng.integers(0, 2))) if i else (0, 0)
        part = np.asarray(picture(fw, fh, i, 4)).astype(np.uint32)
        file = write_png(part, 8, 6)
        header, data = file[8:33], file[41:-16]
        numerator, denominator = [(7, 100), (1, 30), (300, 1000), (4, 0)][i % 4]
        control = struct.pack(">IIIIIHHBB", max(0, 2 * i - 1), fw, fh, x, y, numerator, denominator, dispose, blend)
        out.append(chunk(b"fcTL", control))
        out.append(chunk(b"IDAT", data) if i == 0 else chunk(b"fdAT", struct.pack(">I", 2 * i) + data))
        before = canvas.copy()
        area = canvas[y:y + fh, x:x + fw]
        alpha = part[..., 3:] / 255
        new = np.dstack([part[..., :3] * alpha, part[..., 3:]])
        area[...] = new + area * (1 - alpha) * blend
        straight = canvas.copy()
        straight[..., :3] /= np.maximum(canvas[..., 3:] / 255, 1e-9)
        shown.append(Image.fromarray(np.round(np.clip(straight, 0, 255)).astype(np.uint8), "RGBA"))
        durations.append(round(numerator * 1000 / (denominator or 100)))
        if dispose == 1:
            area[...] = 0
        elif dispose == 2:
            canvas = before
        if i == 0:
            first = header
    data = b"\x89PNG\r\n\x1a\n" + first + chunk(b"acTL", struct.pack(">II", 12, 0)) + b"".join(out) + chunk(b"IEND", b"")
    # Each layer may round differently.
    corpus.add("apng-layers.png", data, shown, 4, 0.7, durations)


def add_gif(corpus, sizes):
    for i, (w, h) in enumerate(sizes):
        im = picture(w, h, i)
        for interlace in (0, 1):
            for colors in (2, 16, 256):
                data = save(im.quantize(colors), format="GIF", interlace=interlace)
                name = f"gif-{colors}{'i' if interlace else ''}-{w}x{h}.gif"
                corpus.add(name, data, by_pillow(data), durations=[100])
    w, h = sizes[0]
    frames = moving(w, h, 5, binary=True)
    size = f"{w}x{h}"
    for name, options in (("none", ["-dispose", "none"]), ("clear", ["-dispose", "background"]),
                          ("restore", ["-dispose", "previous"]), ("optimized", ["-dispose", "none", "-layers", "optimize"]),
                          ("plus", ["-dispose", "none", "-layers", "optimize-plus"])):
        list_of_frames = b"".join(magick(png_bytes(frame), "-set", "delay", str(3 + i * 4), target="miff:-")
                                  for i, frame in enumerate(frames))
        data = magick(list_of_frames, *options, "-loop", "2", source="miff:-", target="gif:-")
        # ImageMagick implements disposal as browsers do.
        raw = magick(data, "-coalesce", "-depth", "8", source="gif:-", target="RGBA:-")
        shown = [Image.frombytes("RGBA", (w, h), raw[k:k + w * h * 4]) for k in range(0, len(raw), w * h * 4)]
        delays = magick(data, "-coalesce", "-format", "%T ", source="gif:-", target="info:-").split()
        durations = [int(d) * 10 if int(d) > 1 else 100 for d in delays]
        corpus.add(f"gif-moving-{name}-{size}.gif", data, shown, durations=durations)


# Each has 64x48 units. The expected pixels come from resvg.
SVGS = {
    "shapes": """
        <rect x="2" y="2" width="12" height="8" fill="tomato"/>
        <rect x="16.5" y="2.25" width="12" height="8.5" rx="3" fill="#36c8"/>
        <rect x="31" y="2" width="14" height="9" rx="20" ry="2" fill="green" stroke="black" stroke-width=".5"/>
        <circle cx="54" cy="8" r="6.3" fill="rgb(10%, 50%, 90%)" stroke="orange" stroke-width="2"/>
        <ellipse cx="12" cy="20" rx="10" ry="5" fill="hsl(280, 60%, 50%)"/>
        <line x1="25" y1="14" x2="38" y2="26" stroke="navy" stroke-width="1.5"/>
        <polyline points="42,14 48 26,54,15 60,26" fill="gold" stroke="brown" stroke-linejoin="round"/>
        <polygon points="8 30 20 46 2 36 22 34 6 46" fill="teal" fill-rule="evenodd"/>
        <polygon points="28 30 40 46 22 36 42 34 26 46" fill="purple"/>
        <rect x="75%" y="75%" width="20%" height="10" fill="currentColor" color="red" fill-opacity=".6"/>""",
    "paths": """
        <path d="M4 4h10v8H4zm3 2v4h4v-4z" fill="#345"/>
        <path d="M18 12c0-10 10-10 10 0s10 10 10 0" fill="none" stroke="crimson" stroke-width="2"/>
        <path d="M42 12Q46-2 50 10T60 8" fill="none" stroke="darkgreen"/>
        <path d="M10 30a6 6 0 1110 5L15 30z" fill="orange"/>
        <path d="M28 26A9 5 30 0 0 44 34A4 4 0 1 1 28 26" fill="slateblue" stroke="black" stroke-width=".7"/>
        <path d="M50 20l8 0 0 8-8 0zM52 22 56 22 56 26 52 26z" fill-rule="evenodd"/>
        <path d="M46 36.5l1.5.5.5-3 2e0 4-6 1 L 60 46 z" fill="olive"/>
        <path d="M2 40 L12 42 L oops 60 60" stroke="red"/>""",
    "strokes": """
        <g fill="none" stroke="#246" stroke-width="5">
        <path d="M5 14L12 5L19 14"/><path d="M25 14L32 5L39 14" stroke-linejoin="round" stroke-linecap="round"/>
        <path d="M45 14L52 5L59 14" stroke-linejoin="bevel" stroke-linecap="square"/>
        <path d="M5 28L30 28L6 24" stroke-width="3" stroke-miterlimit="2"/>
        <path d="M34 22h10v8h-10z" stroke-width="2" stroke="#a40"/><path d="M52 22z" stroke-linecap="round"/>
        <circle cx="12" cy="39" r="6" stroke-width="2" stroke-dasharray="4 2.5" stroke-dashoffset="1"/>
        <path d="M24 34h20v10h-20" stroke-width="1.5" stroke-dasharray="3" stroke-linecap="square"/>
        <path d="M50 34c10 0 0 10 10 10" stroke-width="2.5" stroke-dasharray="0 4" stroke-linecap="round"/></g>
        <path d="M58 26l.4 6" stroke="black" stroke-width=".2"/>""",
    "groups": """
        <g transform="translate(16 12) rotate(30)"><rect x="-8" y="-5" width="16" height="10" fill="seagreen"/>
        <rect x="-8" y="-5" width="16" height="10" fill="none" stroke="white" transform="scale(.6 .3)"/></g>
        <g transform="matrix(1 .2 -.3 1 40 3)" stroke="black" stroke-width="2"><circle cx="10" cy="9" r="7" fill="pink"/></g>
        <g opacity=".5"><rect x="4" y="26" width="16" height="12" fill="red"/><rect x="12" y="32" width="16" height="12" fill="blue"/></g>
        <circle cx="42" cy="36" r="8" fill="lime" stroke="black" stroke-width="4" opacity=".4"/>
        <g transform="skewX(20)translate(40,26)"><rect width="8" height="16" opacity=".7"/></g>
        <g display="none"><rect width="64" height="48"/></g><g visibility="hidden"><rect width="64" height="48"/>
        <rect x="58" y="42" width="5" height="5" visibility="visible"/></g>""",
    "gradients": """
        <defs><linearGradient id="a"><stop offset="0" stop-color="red"/><stop offset="50%" stop-color="#ff0"/>
        <stop offset="1" stop-color="blue" stop-opacity=".2"/></linearGradient>
        <linearGradient id="b" href="#a" x1="0" y1="0" x2="0.3" y2="0.5" spreadMethod="reflect"/>
        <linearGradient id="h"><stop stop-color="navy"/><stop offset=".3" stop-color="lime"/><stop offset="1" stop-color="navy"/>
        </linearGradient><linearGradient id="c" xlink:href="#h" gradientUnits="userSpaceOnUse" x1="44" y1="0" x2="50" y2="4"
        spreadMethod="repeat" gradientTransform="rotate(10)"/>
        <radialGradient id="d"><stop stop-color="white"/><stop offset="1" style="stop-color:darkblue"/></radialGradient>
        <radialGradient id="e" href="#d" cx=".5" cy=".4" r=".4" fx=".7" fy=".5"/>
        <radialGradient id="f" href="#d" gradientUnits="userSpaceOnUse" cx="54" cy="24" r="6" spreadMethod="reflect"/>
        <linearGradient id="g"><stop stop-color="tan"/></linearGradient></defs>
        <rect x="2" y="2" width="18" height="12" fill="url(#a)"/><rect x="22" y="2" width="18" height="12" fill="url(#b)"/>
        <rect x="42" y="2" width="20" height="12" fill="url(#c)"/><ellipse cx="11" cy="24" rx="9" ry="7" fill="url(#d)"/>
        <rect x="22" y="17" width="20" height="14" fill="url(#e)"/><rect x="44" y="17" width="19" height="14" fill="url(#f)"/>
        <path d="M4 40H30" stroke="url(#b)" stroke-width="6" fill="none"/>
        <circle cx="38" cy="40" r="5" fill="none" stroke="url(#a)" stroke-width="3"/>
        <rect x="46" y="35" width="7" height="10" fill="url(#g)"/><rect x="55" y="35" width="7" height="10" fill="url(#no) green"/>""",
    "clips": """
        <defs><clipPath id="a"><circle cx="12" cy="12" r="9"/><rect x="14" y="4" width="12" height="5"/></clipPath>
        <clipPath id="b" clipPathUnits="objectBoundingBox"><circle cx=".5" cy=".5" r=".5"/></clipPath>
        <clipPath id="c"><path clip-rule="evenodd" d="M4 28h20v16h-20zM8 32h12v8h-12z"/></clipPath>
        <clipPath id="d" clip-path="url(#c)" transform="translate(2 3)"><rect y="28" width="18" height="30"/></clipPath>
        <rect id="r" x="30" y="28" width="9" height="14" rx="2"/><clipPath id="e"><use href="#r" x="2"/></clipPath></defs>
        <rect width="28" height="24" fill="steelblue" clip-path="url(#a)"/>
        <g clip-path="url(#b)"><rect x="32" y="3" width="20" height="10" fill="red"/><rect x="36" y="9" width="24" height="12" fill="blue"/></g>
        <rect y="24" width="30" height="24" fill="green" clip-path="url(#d)"/>
        <g clip-path="url(#e)"><g clip-path="url(#none)"><rect x="28" y="24" width="30" height="10" fill="gold"/>
        <circle cx="38" cy="40" r="6" fill="black"/></g></g>""",
    "masks": """
        <defs><linearGradient id="g" y2="1" x2="0"><stop stop-color="white"/><stop offset="1"/></linearGradient>
        <mask id="a" maskUnits="userSpaceOnUse" x="2" y="2" width="24" height="18"><rect width="40" height="22" fill="url(#g)"/></mask>
        <mask id="b" style="mask-type:alpha"><circle cx="45" cy="12" r="9" fill="black" fill-opacity=".8"/></mask>
        <mask id="c" maskContentUnits="objectBoundingBox"><rect x=".1" y=".2" width=".5" height=".6" fill="#0f8"/></mask></defs>
        <rect width="30" height="24" fill="crimson" mask="url(#a)"/>
        <g mask="url(#b)" opacity=".9"><rect x="34" y="2" width="12" height="20" fill="blue"/><rect x="44" y="6" width="14" height="10" fill="orange"/></g>
        <rect x="4" y="26" width="30" height="20" fill="purple" stroke="black" mask="url(#c)"/>""",
    "uses": """
        <defs><g id="a"><rect width="8" height="6"/><circle cx="9" cy="6" r="3" fill="white" stroke="inherit"/></g>
        <symbol id="s" viewBox="0 0 10 10"><circle cx="5" cy="5" r="6" fill="gray"/><path d="M0 0L10 10" stroke="red"/></symbol>
        <g id="loop"><use href="#loop"/><rect x="50" y="2" width="4" height="4"/></g></defs>
        <use href="#a" x="3" y="3" fill="royalblue" stroke="black"/>
        <use xlink:href="#a" transform="translate(20 4) scale(1.5)" fill="orchid"/>
        <use href="#s" x="4" y="24" width="20" height="16"/><use href="#s" x="28" y="24" width="8" height="20" overflow="visible"/>
        <svg x="40" y="20" width="20" height="24" viewBox="0 0 30 20" preserveAspectRatio="xMinYMax slice">
        <rect width="30" height="20" fill="khaki"/><circle cx="10" cy="10" r="9" fill="maroon"/></svg>
        <switch><foreignObject/><rect x="60" y="2" width="3" height="3" fill="red"/><rect x="60" y="8" width="3" height="3"/></switch>""",
    "sheets": """
        <style><![CDATA[/* <rect> */ .a{fill:teal;stroke:#000} rect{fill:red;stroke-width:3} #i.a, .b { fill : gold !important }
        @media print { rect { fill: black } } * { stroke-linejoin: round } .a.c{opacity:.5}]]></style>
        <rect class="a" x="4" y="4" width="14" height="10"/><rect id="i" class="x a" x="24" y="4" width="14" height="10" stroke="blue"/>
        <rect class="a c" x="44" y="4" width="14" height="10"/><rect x="4" y="22" width="14" height="10" fill="blue"/>
        <rect class="b" x="24" y="22" width="14" height="10" style="fill:navy; stroke: rgba(255,0,0,.5)"/>
        <circle cx="51" cy="28" r="6" class="a b"/><!-- <circle r="99"/> --><text x="4" y="44">not drawn</text>""",
}


def add_svg(corpus, scale, suffix=""):
    w, h = round(64 * scale), round(48 * scale)
    for name, content in SVGS.items():
        head = (f'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" '
                f'width="{w}" height="{h}" viewBox="0 0 64 48" preserveAspectRatio="none">')
        data = "\n".join(line.strip() for line in f"{head}{content}\n</svg>\n".split("\n")).encode()
        # Text would need fonts, which are not the same everywhere.
        shown = re.sub("<text.*?</text>", "", f"{head}{content}</svg>")
        # At its own size, resvg is not very exact with thin lines. So take the average of a large picture.
        large = resvg_py.svg_to_bytes(svg_string=shown, width=w * 16, skip_system_fonts=True)
        large = np.asarray(Image.open(io.BytesIO(bytes(large))).convert("RGBA")).astype(np.float64)
        large[..., :3] *= large[..., 3:] / 255
        mean = large[:h * 16, :w * 16].reshape(h, 16, w, 16, 4).mean(axis=(1, 3))
        mean[..., :3] *= 255 / np.maximum(mean[..., 3:], 1e-9)
        im = Image.fromarray((mean + 0.5).clip(0, 255).astype(np.uint8), "RGBA")
        corpus.add(f"svg-{name}{suffix}.svg", data, im, 140, 0.6)


def small():
    corpus = Corpus(HERE)
    add_png(corpus, [(13, 9)])
    add_meta(corpus, 24, 17)
    add_apng(corpus, 24, 20)
    add_jpeg(corpus, [(43, 37)], False)
    add_webp(corpus, [(39, 34)], False)
    add_gif(corpus, [(31, 26)])
    add_svg(corpus, 1)
    corpus.finish()


def large(folder, photo):
    global PHOTO
    PHOTO = Image.open(photo).convert("RGB") if photo else None
    corpus = Corpus(folder)
    add_png(corpus, [(1, 1), (1, 7), (6, 1), (3, 5), (64, 48), (131, 77), (255, 129)])
    add_meta(corpus, 120, 91)
    add_apng(corpus, 90, 70)
    sizes = [(200, 150), (1, 1), (2, 3), (8, 8), (16, 16), (17, 33), (5, 100), (131, 9), (350, 257), (64, 641), (799, 40)]
    add_jpeg(corpus, sizes, True)
    add_webp(corpus, sizes, True)
    add_gif(corpus, [(120, 95), (1, 1), (3, 2), (64, 64), (333, 201)])
    add_svg(corpus, 7, "-7")
    add_svg(corpus, 2.5, "-2.5")
    corpus.finish()


if __name__ == "__main__":
    if len(sys.argv) > 2 and sys.argv[1] == "--large":
        large(sys.argv[2], sys.argv[3] if len(sys.argv) > 3 else None)
    elif len(sys.argv) == 1:
        small()
    else:
        sys.exit(__doc__)
