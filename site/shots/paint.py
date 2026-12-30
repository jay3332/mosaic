#!/usr/bin/env python3
"""Paints the pictures of the site with Mosaic's own engine, until `mosaic render` can do it. See README.md in this folder.

    paint.py [--painter painter/target/release/mosshot] [--out folder] [name …]

Without names it paints everything: the programs in `shots.json`, the tutorials, the components in `../previews`, and with `tokens` the
colors of the theme, which are measured in a picture and go to `tokens.json`.
Each picture is written in one step, so a build of the site can go on meanwhile."""

import argparse, json, os, re, shlex, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from PIL import Image, ImageChops

HERE = Path(__file__).resolve().parent
SITE, ROOT = HERE.parent, HERE.parent.parent
CARD = 800  # How many pixels a picture in a list has across: twice of what the widest tile shows.


def jobs(config, names, work):
    """Gives (name of the file, program, width, height, scale, options) for each picture in light. Dark comes from the same."""
    for shot in config["programs"]:
        if names and shot["name"] not in names: continue
        program = ROOT / shot["program"]
        width, height = shot.get("window", [1280, 800])
        yield f"shots/{shot['name']}", program, width, height, 1600 / width, said(shot)
        yield f"shots/{shot['name']}-phone", program, 390, 800, 1.25, said(shot, "phone")
        width, height = shot.get("card", [width, height])
        yield f"shots/{shot['name']}-card", program, width, height, CARD / width, said(shot, "card")
    # Components that aren't a whole program, and the small programs of the tutorials.
    for kind, card, shot in [("example", "", s) for s in config["parts"]] + [("tutorial", "tutorials-", s) for s in config["tutorials"]]:
        name = f"{kind}-{shot['name']}"
        if names and name not in names: continue
        program = ROOT / shot["program"] if "program" in shot else tutorial(shot["name"], work)
        for part, size in (("", shot["paint"]), ("-wide", shot.get("wide"))):
            if size: yield f"previews/{name}{part}", program, *size, 2, said(shot)
        width, height = shot["card"]
        yield f"shots/{card}{shot['name']}-card", program, width, height, CARD / width, said(shot, "card")
    for file in sorted((SITE / "previews/src").glob("*.mos")):
        if names and file.stem not in names: continue
        lines = file.read_text().splitlines()
        # The same program with several themes gives a picture for each, and shows what is behind it.
        themes = next((line.split()[2:] for line in lines if line.startswith("//! themes ")), [None])
        for line in lines:
            if not (found := re.match(r"//! (paint|wide) (\S+) (\S+)(.*)", line)): continue
            kind, width, height, rest = found.groups()
            # Each program alone in its folder: a mistake in one doesn't stop the others.
            own = work / file.stem
            own.mkdir(exist_ok=True)
            shutil.copy(file, own)
            rest = shlex.split(rest)
            if "--files" in rest: rest[rest.index("--files") + 1] = str(file.parent / rest[rest.index("--files") + 1])
            for theme in themes:
                part = "-wide" if kind == "wide" else f"-{theme.lower()}" if theme != themes[0] else ""
                yield f"previews/{file.stem}{part}", own / file.name, width, height, 2, [*(["--theme", theme] if theme else ["--transparent"]), *rest]


def said(shot, part=""):
    """What `shots.json` says about a picture, as options of the painter. A phone may need other steps than a large window."""
    steps = shot.get(f"steps_{part}", shot.get("steps"))
    options = ["--steps", "; ".join(steps)] if steps else []
    for name in ("at", "now", "view"):
        if name in shot: options += [f"--{name}", shot.get(f"{name}_{part}", shot[name])]
    if "fake" in shot: options += ["--fake", str(HERE / "fakes" / shot["fake"])]
    if shot.get("files"): options += ["--files", str(HERE / "files")]
    if shot.get("terminal"): options += ["--terminal"]
    return options


def tutorial(name, work):
    """The program as it is at the end of a tutorial: the last text of each of its files."""
    [page] = (SITE / "tutorials").glob(f"*-{name}.md")
    folder = work / f"tutorial-{name}"
    (folder / "src").mkdir(parents=True, exist_ok=True)
    (folder / "mosaic.toml").write_text(f'name = "{name}"\nversion = "0.1.0"\n')
    blocks = re.findall(r"^```mosaic([^\n]*)\n(.*?)^```$", page.read_text(), re.S | re.M)
    files = {info.strip(): code for info, code in blocks if info.strip().startswith("src/")}
    for path, code in files.items(): (folder / path).write_text(code)
    return folder


def run(painter, program, png, size, options):
    """Paints one picture, or gives what the painter says is wrong."""
    ran = subprocess.run([painter, str(program), str(png), *map(str, size), *options], capture_output=True, text=True)
    return None if not ran.returncode and png.exists() else (ran.stderr or ran.stdout).strip()[-1500:]


def paint(job, painter, out, work):
    name, program, width, height, scale, options, dark = job
    file = f"{name}{'-dark' if dark else ''}"
    png = work / f"{file.replace('/', '-')}.png"
    if wrong := run(painter, program, png, (width, height, f"{scale:g}"), [*options, *(["--dark"] if dark else [])]): return f"{file}: {wrong}", False
    image = Image.open(png).convert("RGBA" if "--transparent" in options else "RGB")
    png.unlink()
    if image.mode == "RGB":  # 256 colors are half as large, and enough where nobody sees a difference. Shadows and photos need all.
        fewer = image.quantize(256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE).convert("RGB")
        if max(high for _, high in ImageChops.difference(image, fewer).getextrema()) <= 4: image = fewer
    image = Image.frombytes(image.mode, image.size, image.tobytes())  # Without what the PNG says about itself.
    done = out / f"{file}.webp"
    done.parent.mkdir(parents=True, exist_ok=True)
    part = done.with_suffix(".part")
    image.save(part, format="WEBP", lossless=True, quality=100, method=4)
    # A picture that is full of noise, as the ray tracer paints it, is stored like a photograph.
    if part.stat().st_size * 5 > image.width * image.height: image.save(part, format="WEBP", quality=85, method=6)
    os.replace(part, done)
    return f"{file} {image.width}x{image.height}, {done.stat().st_size:,} bytes", True


def tokens(painter, work):
    """The colors of the theme, light and dark: a square for each one on a surface, and what the picture has in its middle."""
    group = re.search(r"^  color \{\n(.*?)^  \}", (ROOT / "std/ui/theme.mos").read_text(), re.S | re.M)[1]
    names = re.findall(r"^    (\w+)(?:: Color)? =", group, re.M)
    squares = "\n".join(f"      Box(width: 8px, height: 8px, background: color.{name})" for name in names)
    program = work / "tokens.mos"
    program.write_text(f"import std.ui.{{Base}}\n\nexport component Tokens {{\n  Box(background: color.surface) {{\n    Column {{\n{squares}\n    }}\n  }}\n}}\n")
    colors = []
    for look in ([], ["--dark"]):
        png = work / "tokens.png"
        if wrong := run(painter, program, png, (8, 8 * len(names), "1"), look): return f"tokens: {wrong}", False
        image = Image.open(png).convert("RGB")
        colors.append(["#%02x%02x%02x" % image.getpixel((4, 8 * i + 4)) for i in range(len(names))])
    lines = ",\n".join(f'  "color.{name}": ["{light}", "{dark}"]' for name, light, dark in zip(names, *colors))
    (HERE / "tokens.json").write_text(f"{{\n{lines}\n}}\n")
    return f"tokens.json, {len(names)} colors", True


def main():
    say = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    say.add_argument("--painter", default=str(HERE / "painter/target/release/mosshot"))
    say.add_argument("--out", type=Path, default=SITE / "files")
    say.add_argument("--jobs", type=int, default=os.cpu_count())
    say.add_argument("names", nargs="*")
    args = say.parse_args()
    with tempfile.TemporaryDirectory() as work, ThreadPoolExecutor(args.jobs) as pool:
        work = Path(work)
        all = [(*job, dark) for job in jobs(json.loads((HERE / "shots.json").read_text()), args.names, work) for dark in (False, True)]
        good = True
        if not args.names or "tokens" in args.names:
            text, good = tokens(args.painter, work)
            print(text, flush=True)
            if args.names == ["tokens"]: sys.exit(0 if good else 1)
        for text, worked in pool.map(lambda job: paint(job, args.painter, args.out, work), all):
            print(text, flush=True)
            good &= worked
    sys.exit(0 if good and all else 1)


main()
