#!/usr/bin/env python3
"""Compares the module `markdown` with the examples of CommonMark, and with those of GitHub for what GitHub adds.

    python3 -I tools/commonmark.py --folder /tmp/commonmark -- <command that runs the tests of a package and shows what they print>
    python3 -I tools/commonmark.py --folder /tmp/commonmark --github -- …

The examples belong to the specifications, whose texts are under CC BY-SA. So they aren't in this repository: they are loaded into the folder, unless they are
there already. One program with all of them is written there, too, and the command is called with its path.

A link with bold words in it is a tree in HTML, and several pieces in Mosaic. So both sides are brought into one form first: which words look how, and in which
block. Titles of links aren't compared, because Mosaic has none, and a picture in a sentence is its label.
"""

import argparse
import json
import re
import shutil
import subprocess
import sys
import urllib.parse
import urllib.request
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
COMMONMARK = "https://raw.githubusercontent.com/commonmark/commonmark-spec/0.31.2/spec.txt"
GITHUB = "https://raw.githubusercontent.com/github/cmark-gfm/0.29.0.gfm.13/test/spec.txt"

# What is different on purpose, by the numbers of the examples.
KNOWN = {
    "commonmark": {
        "HTML is text": [21, 31, *range(148, 192), 201, 308, 309, 344, 475, 476, 477, 491, 494, 524, 536, 613, 614, 615, 616, 617, 623, *range(625, 632), 642, 643],
        "names of signs that only HTML 5 has": [25],
        "a picture without a label stands alone, so there is no paragraph around it": [581],
        "addresses are links without brackets, as on GitHub": [602, 606, 608, 611, 612],
    },
    "github": {"an address that begins with `www.` leads to `https:`": [621, 622, 623, 624, 625, 626, 627]},
}

PROGRAM = '''import json
import markdown.{Block, Item, Piece, parse}

test "examples" {
  let examples = json.decode<List<string>>(examples).value ?? []
  for (i, text) in examples.enumerated() { print("example ${i + 1}: ${json.encode(html(parse(text)))}") }
}

func escaped(text: string) -> string = text.replace("&", with: "&amp;").replace("<", with: "&lt;").replace("\\"", with: "&quot;")

func html(blocks: List<Block>) -> string = blocks.map(one).join("\\n")

func one(block: Block) -> string = match block {
  case heading(level, _, text) => "<h$level>${words(text)}</h$level>"
  case paragraph(text) => "<p>${words(text)}</p>"
  case quote(blocks) => "<blockquote>${html(blocks)}</blockquote>"
  case list(items, first) => if let n = first {
    "<ol start=$n>${items.map(item).join("")}</ol>"
  } else {
    "<ul>${items.map(item).join("")}</ul>"
  }
  case code(language, text) => "<pre><code class=\\"${if language == "" { "" } else { "language-${escaped(language)}" }}\\">${escaped(text)}\\n</code></pre>"
  case table(columns, head, rows) => "<table>${row(head, columns)}${rows.map(r => row(r, columns)).join("")}</table>"
  case picture(_, label) => "<img alt=\\"${escaped(label)}\\">"
  case line => "<hr>"
  case tag(name, _, blocks) => "<div class=\\"$name\\">${html(blocks)}</div>"
}

func row(cells: List<List<Piece>>, columns: List<Align>) -> string {
  let all = cells.zip(columns).map(c => "<td align=\\"${match c.1 { case end => "right"  case center => "center"  case _ => "" }}\\">${words(c.0)}</td>")
  return "<tr>${all.join("")}</tr>"
}

func item(item: Item) -> string {
  let blocks = item.blocks.map(block => match block {
    case paragraph(text) if !item.loose => "<div>${words(text)}</div>"
    case _ => one(block)
  })
  let box = match item.done { case true => "<input checked>"  case false => "<input>"  case none => "" }
  return "<li>$box${blocks.join("\\n")}</li>"
}

func words(pieces: List<Piece>) -> string = pieces.map(piece => run(() => {
  var text = escaped(piece.text).replace("\\n", with: "<br>")
  if piece.code { text = "<code>$text</code>" }
  if piece.bold { text = "<strong>$text</strong>" }
  if piece.italic { text = "<em>$text</em>" }
  if piece.struck { text = "<del>$text</del>" }
  if let to = piece.href { text = "<a href=\\"${escaped(to)}\\">$text</a>" }
  return text
})).join("")

const examples: string = '''

BLOCKS = {"p", "div", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "ul", "ol", "li", "pre", "table", "tr", "td", "th", "hr"}
STYLES = {"strong", "em", "del", "code"}


class Reader(HTMLParser):
    """Reads HTML into blocks: `[name, attributes, blocks]`, with sentences as `[text, looks]`."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.open = [["all", "", []]]
        self.styles = []
        self.links = []
        self.is_behind_break = False

    def handle_starttag(self, tag, attributes):
        attributes = dict(attributes)
        if tag in ("tbody", "thead"):
            return
        if tag in BLOCKS:
            detail = attributes.get("start", "1" if tag == "ol" else "") + attributes.get("align", "")
            block = ["td" if tag == "th" else tag, detail, []]
            self.open[-1][2].append(block)
            if tag != "hr":
                self.open.append(block)
        elif tag == "a":
            self.links.append(attributes.get("href", ""))
        elif tag == "br":
            self.add("\n")
            self.is_behind_break = True
        elif tag == "input":
            self.open[-1][1] += "[x]" if "checked" in attributes else "[ ]"
        elif tag == "img":
            self.add(attributes.get("alt", ""), picture=True)
        elif tag == "code" and self.open[-1][0] == "pre":
            self.open[-1][1] = (attributes.get("class") or "").removeprefix("language-")
        elif tag in STYLES:
            self.styles.append(tag)
        else:
            self.open[-1][2].append(["html", tag, []])

    def handle_endtag(self, tag):
        if tag in BLOCKS and len(self.open) > 1:
            self.open.pop()
        elif tag == "a" and self.links:
            self.links.pop()
        elif tag in self.styles:
            self.styles.remove(tag)

    def handle_data(self, text):
        if self.open[-1][0] != "pre":
            text = text.replace("\n", " ")
            # Behind a `<br>`, HTML has a line break that means nothing.
            if self.is_behind_break:
                text = text.removeprefix(" ")
        self.add(text)
        self.is_behind_break = False

    def add(self, text, picture=False):
        styles = sorted(set(self.styles))
        link = urllib.parse.unquote(self.links[-1]) if self.links else None
        runs = self.open[-1][2]
        if runs and isinstance(runs[-1], dict) and not picture and not runs[-1]["picture"] and (runs[-1]["styles"], runs[-1]["link"]) == (styles, link or None):
            runs[-1]["text"] += text
        elif text or picture:
            runs.append({"text": text, "styles": styles, "link": link or None, "picture": picture})


def tidy(block):
    """Without spaces around blocks, with a paragraph that has only pictures as these, and with other pictures as their labels."""
    name, detail, inside = block
    if name == "pre":
        return [name, detail, "".join(run["text"] for run in inside if isinstance(run, dict)).removesuffix("\n")]
    parts = []
    runs = []

    def end():
        words = [run for run in runs if run["text"].strip(" \n")]
        if name in ("p", "li", "div", "all") and words and all(run["picture"] and not run["link"] and not run["styles"] for run in words):
            parts.extend(["img", "", run["text"]] for run in words)
        else:
            merged = []
            for run in runs:
                look = [run["styles"], run["link"]]
                if merged and merged[-1][1:] == look:
                    merged[-1][0] += run["text"]
                elif run["text"]:
                    merged.append([run["text"], *look])
            if merged:
                merged[0][0] = merged[0][0].lstrip(" ")
                merged[-1][0] = merged[-1][0].rstrip(" ")
                parts.extend(run for run in merged if run[0])
        runs.clear()

    for part in inside:
        if isinstance(part, dict):
            runs.append(part)
        else:
            end()
            part = tidy(part)
            # Our own `<div>` is a paragraph in a tight list, and a paragraph of nothing but pictures is these.
            parts.extend(part[2] if part[0] == "div" or part[0] == "p" and part[2] and all(p[0] == "img" for p in part[2]) else [part])
    end()
    return [name, detail, parts]


def read(html):
    reader = Reader()
    reader.feed(html)
    reader.close()
    return tidy(reader.open[0])


def examples_of(text):
    """Numbers, extensions, texts and HTML of the examples in a specification."""
    found = re.findall(r"^`{32} example ?([a-z ]*)\n(.*?)^\.\n(.*?)^`{32}$", text, re.M | re.S)
    return [(i + 1, kind.strip(), md.replace("→", "\t"), html.replace("→", "\t")) for i, (kind, md, html) in enumerate(found)]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--folder", type=Path, required=True, help="where the examples and the program go")
    parser.add_argument("--github", action="store_true", help="the examples of GitHub for tables, boxes, addresses and struck text")
    parser.add_argument("--copy", type=Path, metavar="FOLDER", help="takes the module from here, such as `std/ui`, for a compiler that has it not or an older one")
    parser.add_argument("--show", type=int, nargs="*", default=[], metavar="N", help="shows these examples in full")
    parser.add_argument("command", nargs="+")
    options = parser.parse_args()

    source = options.folder / ("github.txt" if options.github else "spec.txt")
    options.folder.mkdir(parents=True, exist_ok=True)
    if not source.exists():
        with urllib.request.urlopen(GITHUB if options.github else COMMONMARK) as answer:
            source.write_bytes(answer.read())
    examples = examples_of(source.read_text("utf-8"))
    if options.github:
        examples = [e for e in examples if e[1] in ("table", "strikethrough", "autolink", "disabled")]

    package = options.folder / "package"
    shutil.rmtree(package, ignore_errors=True)
    (package / "src").mkdir(parents=True)
    (package / "mosaic.toml").write_text('name = "commonmark"\nversion = "0.0.1"\n')
    if options.copy:
        for file in options.copy.glob("markdown*.mos"):
            (package / "src/ui").mkdir(exist_ok=True)
            shutil.copy(file, package / "src/ui")
    texts = json.dumps([md for _, _, md, _ in examples], ensure_ascii=True)
    # In a text of Mosaic, a surrogate pair of JSON is written as it is, because `json.decode` reads it.
    literal = '"' + texts.replace("\\", "\\\\").replace('"', '\\"').replace("$", "\\$") + '"'
    program = PROGRAM.replace("import markdown", "import ui.markdown") if options.copy else PROGRAM
    (package / "src/main.mos").write_text(program + literal + "\n", "utf-8")

    done = subprocess.run([*options.command, str(package)], capture_output=True, text=True)
    ours = {int(n): json.loads(html) for n, html in re.findall(r'example (\d+): (".*")\s*$', done.stdout + done.stderr, re.M)}
    if len(ours) != len(examples):
        sys.exit(f"{len(ours)} of {len(examples)} examples came back\n{done.stdout[-3000:]}{done.stderr[-3000:]}")

    known = {number for numbers in KNOWN["github" if options.github else "commonmark"].values() for number in numbers}
    wrong = []
    better = []
    for i, (number, _, md, html) in enumerate(examples):
        same = read(html) == read(ours[i + 1])
        if number in options.show or not options.show and not same and number not in known:
            print(f"--- {number}\n{md}\n--- expected\n{html}--- found\n{ours[i + 1]}\n{read(html)}\n{read(ours[i + 1])}\n")
        if not same and number not in known:
            wrong.append(number)
        if same and number in known:
            better.append(number)
    print(f"{len(examples) - len(known) + len(better) - len(wrong)} of {len(examples)} are the same, {len(known) - len(better)} differ on purpose, {len(wrong)} are wrong: {wrong}")
    if better:
        print(f"The same by now, though listed as different: {better}")
    sys.exit(1 if wrong or better else 0)


if __name__ == "__main__":
    main()
