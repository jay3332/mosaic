#!/usr/bin/env python3
"""Collects the codes of diagnostics that the crates use, for appendix C.

    python3 spec/diagnostics.py            writes spec/src/generated/codes.typ and says how the crates, the chapters and the design differ
    python3 spec/diagnostics.py --check    fails when that file isn't what the sources give

A code is used by the crates where a diagnostic is made: in `Diagnostic::error("…"`, `::warning(` and `::new(`, and in
calls of functions that pass their parameter `code` on to these. Tests don't count. What a code means comes from `CODES` in
crates/mosaic_*/src/codes.rs, and from the entries in crates/mosaic_check/src/codes/. Something without a meaning there isn't a code
of a diagnostic, but a warning of a running program, or a name such as `self.width`.
The design uses a code where it is written in backticks and its first part is that of a known code, or where it stands alone in
parentheses or after "error". Only what this prints has these: many of them are planned, or names of something else.
"""

import argparse
import re
import sys
from pathlib import Path

SPEC = Path(__file__).resolve().parent
ROOT = SPEC.parent
OUTPUT = SPEC / "src/generated/codes.typ"

CODE = r"[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*"
# Written like codes in the design, but members of values.
MEMBERS = {
    "asset.bytes",
    "asset.names",
    "asset.text",
    "asset.value",
    "call.deps",
    "markdown.files",
    "storage.problem",
    "view.events",
}


def fail(message):
    sys.exit(f"diagnostics.py: {message}")


def without_tests(text):
    """Rust source without `#[cfg(test)] mod … { … }`, comments kept."""
    at = re.search(r"#\[cfg\(test\)\]\s*(?:pub )?mod \w+ \{", text)
    return text[: at.start()] if at else text


def rust_files():
    for path in sorted(ROOT.glob("crates/*/src/**/*.rs")):
        if path.name not in ("tests.rs", "testing.rs", "codes.rs") and not {"tests", "codes"} & set(path.parts):
            yield path, without_tests(path.read_text(encoding="utf-8"))


def in_crates():
    """Every code with its severities and the crates that use it."""
    sources = list(rust_files())
    # Functions with a parameter `code`, and which argument that is, without `self`.
    helpers = {}
    for _, text in sources:
        for name, params in re.findall(r"\bfn (\w+)(?:<[^>(]*>)?\(([^)]*)\)", text):
            names = [p.split(":")[0].strip().removeprefix("mut ") for p in params.split(",") if p.strip()]
            names = [n for n in names if n not in ("self", "&self", "&mut self")]
            if "code" in names:
                helpers[name] = names.index("code")
    found = {}
    skip = r"(?:\s|//[^\n]*\n)*"
    direct = re.compile(rf'Diagnostic::(error|warning){skip}\({skip}"({CODE})"')
    new = re.compile(rf'Diagnostic::new{skip}\({skip}(?:Severity::(\w+){skip},{skip})?"({CODE})"')
    choice = re.compile(rf'Diagnostic::(error|warning)\({skip}(if [^;]*?),\n', re.S)
    for path, text in sources:
        crate = path.relative_to(ROOT / "crates").parts[0]
        uses = [(severity, code) for severity, code in direct.findall(text)]
        uses += [((severity or "error").lower(), code) for severity, code in new.findall(text)]
        for severity, condition in choice.findall(text):
            uses += [(severity, code) for code in re.findall(rf'\{{\s*"({CODE})"\s*\}}', condition)]
        for name, index in helpers.items():
            if f"{name}(" not in text:
                continue
            before = rf"(?:[^,()\"]*,){{{index}}}" if index else ""
            # `Diagnostic::warning` is one of them.
            severity = "warning" if name == "warning" else "error"
            uses += [(severity, code) for code in re.findall(rf'\b{name}\({before}{skip}"({CODE})"', text)]
        for severity, code in uses:
            entry = found.setdefault(code, {"severity": set(), "crates": set()})
            entry["severity"].add(severity)
            entry["crates"].add(crate)
    if not found:
        fail("no diagnostics found in crates/: has the way to make them changed?")
    return found


def explained():
    """The table for `mosaic explain`."""
    found = {}
    for path in sorted(ROOT.glob("crates/*/src/codes.rs")):
        for code, text in re.findall(rf'\(\s*"({CODE})",\s*"((?:[^"\\]|\\.)*)",?\s*\)', path.read_text(encoding="utf-8")):
            found[code] = re.sub(r"\\(.)", r"\1", text)
    # `error("code", "title", "text", wrong, right)`
    for path in sorted(ROOT.glob("crates/*/src/codes/*.rs")):
        string = r'"((?:[^"\\]|\\.)*)"'
        for code, _, text in re.findall(rf'\b(?:error|warning)\(\s*"({CODE})",\s*{string},\s*{string},', path.read_text(encoding="utf-8")):
            found.setdefault(code, re.sub(r"\\(.)", r"\1", text))
    return found


def in_text():
    """Codes with a rule in a chapter."""
    errors, stops = set(), set()
    for path in sorted((SPEC / "src/chapters").glob("*.typ")):
        text = path.read_text(encoding="utf-8")
        errors |= set(re.findall(rf'#error-rule\(\s*"({CODE})"', text))
        stops |= set(re.findall(rf'#stop-rule\(\s*"({CODE})"', text))
    return errors, stops


def in_design(known):
    groups = {code.split(".")[0] for code in known}
    found = {}
    for path in sorted((ROOT / "docs/design").glob("*.md")):
        text = re.sub(r"```.*?```", "", path.read_text(encoding="utf-8"), flags=re.S)
        for code in re.findall(rf"`({CODE})`", text):
            if code not in MEMBERS and code.split(".")[1] not in ("js", "md", "mos", "rs") and (code.split(".")[0] in groups or f"(`{code}`)" in text or f"error `{code}`" in text):
                found.setdefault(code, set()).add(path.name)
    return found


def prose(text):
    """Typst text for a sentence with `code` in it."""
    parts = text.split("`")
    out = []
    for i, part in enumerate(parts):
        if i % 2:
            out.append('#raw("' + part.replace("\\", "\\\\").replace('"', '\\"') + '")')
        else:
            out.append(re.sub(r"([\\#$*_<>@\[\]~])", r"\\\1", part))
    return re.sub(r"\n+", " ", "".join(out)).strip()


def generate():
    crates, texts = in_crates(), explained()
    errors, stops = in_text()
    known = errors | stops | set(crates) | set(texts)
    design = in_design(known)
    others = sorted((set(crates) & set(texts)) - errors - stops)
    lines = [
        "// Made by spec/diagnostics.py from crates/.",
        "// Don't edit: run `python3 spec/diagnostics.py`.",
        "",
        "/// Codes without a rule in the chapters: code, whether it is a warning, what it means.",
        "#let other-codes = (",
    ]
    for code in others:
        is_warning = crates[code]["severity"] == {"warning"}
        lines.append(f'  ("{code}", {str(is_warning).lower()}, [{prose(texts[code])}]),')
    lines += [")", ""]
    report = {
        "in the crates, without a rule": sorted(set(crates) - errors - stops),
        "in the design, without a rule": sorted(set(design) - errors - stops - set(crates)),
        "in the crates, without a text for `mosaic explain`": sorted(set(crates) - set(texts)),
        "with a text, but never made": sorted(set(texts) - set(crates)),
        "with a rule, not made by a crate yet": sorted(errors - set(crates)),
        "severity differs from the rule": sorted(differing(crates)),
    }
    return "\n".join(lines), report


def differing(crates):
    for path in sorted((SPEC / "src/chapters").glob("*.typ")):
        for code, severity in re.findall(rf'#error-rule\(\s*"({CODE})"(?:,\s*severity:\s*"(\w+)")?', path.read_text(encoding="utf-8")):
            if code in crates and (severity or "error") not in crates[code]["severity"]:
                yield code


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="only compare")
    args = parser.parse_args()
    made, report = generate()
    if args.check:
        if not OUTPUT.exists() or OUTPUT.read_text(encoding="utf-8") != made:
            fail("appendix C is out of date: run python3 spec/diagnostics.py")
        print("appendix C is up to date")
        return
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    OUTPUT.write_text(made, encoding="utf-8")
    print(OUTPUT)
    for title, codes in report.items():
        print(f"{len(codes):4} {title}" + (": " + " ".join(codes) if len(codes) <= 40 else ""))


if __name__ == "__main__":
    main()
