#!/usr/bin/env python3
"""Runs programs on chips that QEMU plays, compares their pictures with expected/, and says what they need.

    run.py                    the test: both programs on a Cortex-M4F and as code for a Cortex-M0+, a few seconds
    run.py --measure          also flash by part, memory and instructions, on all chips
    run.py --accept           keeps the pictures as the expected ones
    run.py --only counter --chip m4f

Needs arm-none-eabi-gcc and qemu-system-arm: in the PATH, or in the folders that ARM_GCC and QEMU name (each with `bin` in it). The programs are
what the compiler writes for examples/*.mos: MOSAIC_BUILD is the example `build` of mosaic_c, and without it cargo makes it.
Counting needs a compiler for this computer (cc, gcc or clang) and the header of QEMU's plugins.
"""
import argparse
import os
import re
import shutil
import subprocess
import sys
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
CORE = HERE.parent / "runtime"
OURS = ["scene.c", "layout.c", "paint.c", "heap.c", "system.c"]
CHIPS = {  # the machine of QEMU, and what the code is made for. Code for M0+ also runs on M3, and QEMU has no large M0+
    "m4f": ("mps2-an386", ["-mcpu=cortex-m4", "-mfloat-abi=hard", "-mfpu=fpv4-sp-d16"]),
    "m7": ("mps2-an500", ["-mcpu=cortex-m7", "-mfloat-abi=hard", "-mfpu=fpv5-sp-d16"]),
    "m3": ("mps2-an385", ["-mcpu=cortex-m3"]),
    "m0": ("mps2-an385", ["-mcpu=cortex-m0plus"]),
}
DOWN, MOVE, UP = 0, 1, 2
ASCII = "all"
PROGRAMS = {
    "counter": {
        "fonts": {"52:680": "-0123456789", "14:500": "LessMore", "14:400": "0"}, "icons": [16],
        "steps": [("press", DOWN, 206, 156), ("more", UP, 206, 156), (None, DOWN, 206, 156), ("again", UP, 206, 156)],
    },
    "settings": {
        "fonts": {"28:650": "Settings", "20:600": ASCII, "14:400": ASCII, "14:500": ASCII, "12:400": ASCII, "16:400": ASCII, "16:600": "Dletyouracn?"}, "icons": [16],
        "steps": [(None, DOWN, 160, 200), ("scroll", MOVE, 160, 160), ("scroll-more", MOVE, 160, 10), ("scroll-rest", MOVE, 160, -170), (None, UP, 160, -170),
                  (None, DOWN, 60, 214), ("choose", UP, 60, 214),
                  (None, DOWN, 160, 200), ("end", MOVE, 160, -1800), (None, UP, 160, -1800), (None, DOWN, 60, 200), ("dialog", UP, 60, 200)],
    },
}


def tool(name, home):
    folder = os.environ.get(home)
    found = str(Path(folder) / "bin" / name) if folder else shutil.which(name)
    if not found or not Path(found).exists():
        sys.exit(f"{name} isn't here: put it into the PATH, or name its folder in {home}")
    return found


def call(command, **more):
    done = subprocess.run([str(c) for c in command], capture_output=True, text=True, **more)
    if done.returncode:
        sys.exit(f"{' '.join(map(str, command))}\n{done.stdout}{done.stderr}")
    return done.stdout + done.stderr


def generated(name, out):
    maker = os.environ.get("MOSAIC_BUILD")
    maker = [maker] if maker else ["cargo", "run", "-q", "-p", "mosaic_c", "--example", "build", "--"]
    source = subprocess.run([*maker, f"examples/{name}.mos", "--front", "window", "--optimize", "size"], capture_output=True, text=True, cwd=ROOT)
    if source.returncode:
        sys.exit(source.stderr)
    path = out / f"{name}.c"
    if not path.exists() or path.read_text() != source.stdout:
        path.write_text(source.stdout)
    return path


def built(name, chip, out, options):
    """The program for a chip, and its link map."""
    program = PROGRAMS[name]
    source = generated(name, out)
    assets = out / f"{name}-assets.c"
    fonts = [f"--font={font}={chars}" for font, chars in program["fonts"].items()]
    call([sys.executable, HERE / "tools/assets.py", source, assets, *fonts, *(f"--icons={size}" for size in program["icons"])])
    gcc = tool("arm-none-eabi-gcc", "ARM_GCC")
    folder = out / f"{name}-{chip}"
    folder.mkdir(exist_ok=True)
    steps = ",".join('{%s,{%d,%d,%d}}' % (f'"{n}"' if n else 0, x, y, what) for n, what, x, y in program["steps"])
    flags = [*CHIPS[chip][1], "-mthumb", options.level, "-std=gnu11", "-ffunction-sections", "-fdata-sections", "-ffp-contract=off", "-fno-builtin-malloc",
             "-fno-strict-aliasing",  # generated C reads an `Extent` as a `mos_extent`, and GCC 15 leaves out the store before that
             "-fno-tree-loop-distribute-patterns",  # `memset` isn't a call of itself
             "-DMOS_CHUNK=1024", f"-I{CORE}/include", f"-I{HERE}", f"-DMCU_LINES={options.lines}", *options.define]
    ours = ["-Wall", "-Wextra"]
    jobs, objects = [], []
    # The memory for the heap is as large as the chip allows. What a program needs of it is measured.
    for path, extra in [(source, []), (assets, []), (HERE / "qemu/board.c", [*ours, f"-DSCRIPT={steps}", f"-DMCU_HEAP={options.heap}",
                                                    f"-DMCU_DISPLAY={'0x60000000' if chip == 'm7' else '0x21000000'}"]),
                        *((HERE / one, ours) for one in OURS), *((path, []) for path in sorted((CORE / "src").glob("*.c")))]:
        where = "core-" if path.parent == CORE / "src" else ""
        objects.append(folder / f"{where}{path.stem}.o")
        if path.name == "paint.c":
            extra = [*extra, "-O2"]
        jobs.append(subprocess.Popen([gcc, *flags, *extra, "-c", path, "-o", objects[-1]], stderr=subprocess.PIPE, text=True))
        if len(jobs) % 4 == 0:
            jobs[-4].wait()
    for job in jobs:
        errors = job.communicate()[1]
        if job.returncode:
            sys.exit(errors)
        if errors:
            print(errors)
    elf = folder / "program.elf"
    call([gcc, *CHIPS[chip][1], "-mthumb", "--specs=nano.specs", "-nostartfiles", "-Wl,--gc-sections", f"-Wl,-Map={folder}/program.map",
          "-T", HERE / "qemu/chip.ld", *objects, "-lm", "-o", elf])
    return elf


def plugin(out):
    path, header = out / "counts.so", out / "glib.h"
    qemu = Path(tool("qemu-system-arm", "QEMU")).parents[1]
    if not path.exists() or path.stat().st_mtime < (HERE / "tools/counts.c").stat().st_mtime:
        header.write_text("typedef struct _GByteArray GByteArray;\ntypedef struct _GArray GArray;\n")
        cc = next(filter(None, map(shutil.which, ["cc", "gcc", "clang"])), None) or sys.exit("no compiler for this computer")
        call([cc, "-O2", "-shared", "-fPIC", f"-I{out}", f"-I{qemu}/include", HERE / "tools/counts.c", "-o", path])
    return path


def run(elf, chip, counter=None):
    machine = CHIPS[chip][0]
    command = [tool("qemu-system-arm", "QEMU"), "-machine", machine, "-display", "none", "-monitor", "none", "-serial", "none",
               "-semihosting-config", "enable=on,target=native", "-kernel", elf]
    if counter:
        command += ["-plugin", f"{counter},out=counts.txt"]
    said = call(command, cwd=elf.parent, timeout=120)
    steps = []
    for line in said.splitlines():
        words = line.split()
        if words[:1] == ["step"]:
            steps.append({"name": words[1], **{k: int(v) for k, v in zip(words[2::2], words[3::2])}})
        elif line:
            print(line)
    if counter:
        for step, part in zip(steps, (elf.parent / "counts.txt").read_text().split("step\n")):
            step["counts"] = {w[0]: list(map(int, w[1:])) for w in map(str.split, part.splitlines())}
    return steps


def picture(raw):
    """A PNG of 320 x 240 pixels from 16-bit ones."""
    data = raw.read_bytes()
    rows = bytearray()
    for y in range(240):
        rows.append(0)
        for i in range(y * 640, (y + 1) * 640, 2):
            v = data[i] | data[i + 1] << 8
            r, g, b = v >> 11, v >> 5 & 63, v & 31
            rows += bytes((r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2))

    def chunk(kind, body):
        return len(body).to_bytes(4, "big") + kind + body + zlib.crc32(kind + body).to_bytes(4, "big")
    head = (320).to_bytes(4, "big") + (240).to_bytes(4, "big") + bytes([8, 2, 0, 0, 0])
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(bytes(rows), 9)) + chunk(b"IEND", b"")


def pixels_of(png):
    at, body = 8, b""
    while at < len(png):
        size = int.from_bytes(png[at:at + 4], "big")
        if png[at + 4:at + 8] == b"IDAT":
            body += png[at + 8:at + 8 + size]
        at += size + 12
    return zlib.decompress(body)


def compare(name, chip, elf, steps, accept):
    good = True
    for step in steps:
        png = picture(elf.parent / f"picture-{step['name']}.raw")
        (elf.parent / f"{step['name']}.png").write_bytes(png)
        expected = HERE / "expected" / f"{name}-{step['name']}.png"
        if accept:
            expected.write_bytes(png)
        elif not expected.exists() or pixels_of(expected.read_bytes()) != pixels_of(png):
            print(f"{name} on {chip}: `{step['name']}` is another picture: compare {elf.parent}/{step['name']}.png with {expected}")
            good = False
    return good



def part_of(file, name):
    stem = Path(file).name
    if stem == f"{name}.o":
        return "program"
    if stem == f"{name}-assets.o":
        return "letters and icons"
    if stem.startswith("core-"):
        return "core"
    if stem == "board.o":
        return "board"
    if stem[:-2] + ".c" in OURS:
        return "scene"
    return "C library, `double`"


def parts(elf, name):
    """Bytes of flash and of memory by part, and by function which part it is in."""
    text = (elf.parent / "program.map").read_text().split("Linker script and memory map")[1]
    flash, memory, files, owner = {}, {}, {}, {}
    for section, size, file in re.findall(r"^ (\.\S+|COMMON)\s+0x[0-9a-f]+\s+0x([0-9a-f]+) (\S.*)$", re.sub(r"^( \.\S+)\n\s+0x", r"\1 0x", text, flags=re.M), re.M):
        size, part = int(size, 16), part_of(file, name)
        if re.match(r"\.(text|rodata|vectors|ARM|data)", section):
            flash[part] = flash.get(part, 0) + size
            files[Path(file).name] = files.get(Path(file).name, 0) + size
        if re.match(r"\.(data|bss)|COMMON", section):
            memory[section] = memory.get(section, 0) + size
        if section.startswith(".text."):
            owner[section[6:]] = part
    return flash, memory, files, owner


# Chips to think of, with the clock in MHz.
BOARDS = {"m4f": [("STM32F411", 100), ("STM32F429", 180)], "m7": [("STM32H743", 480)], "m3": [("STM32F103", 72)], "m0": [("RP2040", 133)]}


def cycles(chip, n):
    """From counted instructions to a range of cycles. QEMU doesn't know cycles, so this is an estimate from ARM's tables for each kind of
    instruction, for code and data that come without waiting (low), and with waits for flash and between instructions (high)."""
    instructions, loads, stores, jumps, divisions, _ = n
    if chip == "m0":  # a load and a store take 2, a jump 2 or 3. Flash of an RP2040 is behind a cache
        low = instructions + loads + stores + jumps
        return low, low * 1.3
    # A load takes 2, or 1 right after another one; a jump that is taken 2 to 4; a division 2 to 12.
    low, high = instructions + loads * 0.5 + jumps + divisions * 4, instructions + loads + stores * 0.5 + jumps * 3 + divisions * 12
    return (low * 0.6, high) if chip == "m7" else (low, high)  # M7 can begin two instructions at once


def measure(name, chip, elf, steps):
    flash, memory, files, owner = parts(elf, name)
    print(f"\n## {name} on {chip}\n\nflash {sum(flash.values())}: " + ", ".join(f"{k} {v}" for k, v in sorted(flash.items(), key=lambda x: -x[1])))
    print("  files: " + ", ".join(f"{k} {v}" for k, v in sorted(files.items(), key=lambda x: -x[1])[:22]))
    static = {k: v for k, v in memory.items() if "heap" not in k and "pixels" not in k}
    print(f"memory: static {sum(static.values())}, lines {memory.get('.bss.pixels', 0)}, "
          f"heap at most {max(s['most'] for s in steps)}, stack at most {max(s['stack'] for s in steps)}")
    print("  static: " + ", ".join(f"{k} {v}" for k, v in sorted(static.items(), key=lambda x: -x[1])[:6]))
    for step in steps:
        total, by = [0] * 6, {}
        for function, n in step["counts"].items():
            total = [a + b for a, b in zip(total, n)]
            part = owner.get(function, "C library, `double`")
            if part == "scene":
                part = {"scene.o": "looks", "layout.o": "layout", "paint.o": "paint"}.get(FILES.get(function), "scene")
            by[part] = by.get(part, 0) + n[0]
        low, high = cycles(chip, total)
        print(f"- {step['name']}: {step['pixels']} pixels in {step['calls']} parts, heap {step['heap']}; {total[0]} instructions, "
              f"{total[1]} loads, {total[2]} stores, {total[3]} jumps, {total[4]} divisions, cycles {low:.0f} to {high:.0f}")
        print("    ms: " + ", ".join(f"{board} {low / mhz / 1000:.1f} to {high / mhz / 1000:.1f}" for board, mhz in BOARDS[chip])
              + f"; to a display by SPI with 40 MHz {step['pixels'] * 16 / 40000:.1f}, with 62.5 MHz {step['pixels'] * 16 / 62500:.1f}")
        print("    " + ", ".join(f"{k} {v}" for k, v in sorted(by.items(), key=lambda x: -x[1])))
        print("    " + ", ".join(f"{k} {v[0]}" for k, v in sorted(step["counts"].items(), key=lambda x: -x[1][0])[:14]))


FILES = {}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--measure", action="store_true")
    parser.add_argument("--accept", action="store_true")
    parser.add_argument("--only", choices=PROGRAMS)
    parser.add_argument("--chip", choices=CHIPS)
    parser.add_argument("--level", default="-Os")
    parser.add_argument("--lines", type=int, default=16)
    parser.add_argument("--heap", type=int, default=160 * 1024)
    parser.add_argument("--define", action="append", default=[], help="for all of the C, such as -DMOS_PLAIN_MALLOC")
    parser.add_argument("--out", type=Path, default=Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "device")
    options = parser.parse_args()
    options.out = options.out.resolve()
    options.out.mkdir(parents=True, exist_ok=True)
    good = True
    for name in [options.only] if options.only else PROGRAMS:
        for chip in [options.chip] if options.chip else CHIPS if options.measure else ["m4f", "m0"]:
            elf = built(name, chip, options.out, options)
            for unit in ("scene.o", "layout.o", "paint.o"):
                listed = call([tool("arm-none-eabi-nm", "ARM_GCC"), "--defined-only", elf.parent / unit])
                FILES.update({line.split()[2]: unit for line in listed.splitlines()})
            steps = run(elf, chip, plugin(options.out) if options.measure else None)
            if len(steps) != 1 + sum(1 for s in PROGRAMS[name]["steps"] if s[0]):
                sys.exit(f"{name} on {chip} ended early")
            good &= compare(name, chip, elf, steps, options.accept)
            if options.measure:
                measure(name, chip, elf, steps)
    if not good:
        sys.exit(1)
    print("good")


main()
