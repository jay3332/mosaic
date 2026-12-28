#!/usr/bin/env python3
"""Checks the grammar in the specification by running it.

The productions are read out of the Typst source (code blocks marked `grammar` and `lexical`), and turned into a
recognizer. It must accept every file in std/ and examples/ and every `mosaic` code block in the specification, and
reject the wrong programs listed below and every block marked `mosaic-error`. The lexical productions are run
too, and must split those files into the same tokens as the hand-written lexer in this file.

    python3 spec/check_grammar.py            everything
    python3 spec/check_grammar.py a.mos …    only these files, with the first problem of each
"""

import re
import sys
import threading
import unicodedata
from pathlib import Path

SPEC = Path(__file__).resolve().parent
ROOT = SPEC.parent

HARD = set(
    "let var func return if else match case for in while break continue import export struct enum trait extend "
    "const true false none async await defer is spawn".split()
)
UNITS = {"px", "fr", "deg", "ms", "s", "min", "h", "%", "x", "b", "kb", "mb", "gb"}
SYMBOLS = [
    "..<", "<<=",
    "..", "?.", "??", "=>", "==", "!=", "<=", "<<", "->", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "&&", "||",
    "(", ")", "{", "}", "[", "]", ",", ";", ":", ".", "?", "=", "!", "<", ">", "+", "-", "*", "/", "%", "&", "|", "^", "@",
]  # fmt: skip


class Wrong(Exception):
    """A program the specification rejects, with the diagnostic code and the position."""

    def __init__(self, code, at, message):
        super().__init__(f"{code}: {message}")
        self.code, self.at, self.message = code, at, message


# --------------------------------------------------------------------------------------------------------------------
# Tokens
# --------------------------------------------------------------------------------------------------------------------


class Token:
    __slots__ = ("kind", "text", "newline", "start", "end")

    def __init__(self, kind, text, newline, start, end):
        self.kind, self.text, self.newline, self.start, self.end = kind, text, newline, start, end

    def __repr__(self):
        return f"{self.kind}:{self.text!r}"


def xid_start(c):
    return ("a" + c).isidentifier() and c.isidentifier() and c != "_"


def xid_continue(c):
    return ("a" + c).isidentifier()


def upper(c):
    # The Unicode property Uppercase.
    return c.isupper() or unicodedata.category(c) == "Lu"


NUMBER = re.compile(
    r"0x[0-9a-fA-F](?:_?[0-9a-fA-F])*|0b[01](?:_?[01])*"
    r"|[0-9](?:_?[0-9])*(?:\.[0-9](?:_?[0-9])*)?(?:[eE][+-]?[0-9](?:_?[0-9])*)?"
)
ESCAPE = re.compile(r"\\(?:[nrt\\\"'0$]|u\{([0-9a-fA-F]{1,6})\})")
RAW = re.compile(r'(#+)(?:"""[\s\S]*?"""|"(?!"")[^\n\r]*?")\1')


# What ends the characters that turn the direction of the text.
TURNS = dict.fromkeys("\u202a\u202b\u202d\u202e", "\u202c") | dict.fromkeys("\u2066\u2067\u2068", "\u2069")


class Lexer:
    """Chapter 2 of the specification."""

    def __init__(self, text):
        self.text = text
        self.pos = 0
        self.newline = True
        self.tokens = []

    def push(self, kind, start, end):
        self.tokens.append(Token(kind, self.text[start:end], self.newline, start, end))
        self.newline = False
        self.pos = end

    def run(self):
        if self.text.startswith("\ufeff"):
            self.pos = 1
        self.until_close(None)
        self.push("end", len(self.text), len(self.text))
        self.tokens[-1].newline = True
        return self.tokens

    def turned(self, start, end):
        """Refuses text that turns its direction and not back."""
        ends = []
        for m in re.compile("[\u202a-\u202e\u2066-\u2069]").finditer(self.text, start, end):
            if m.group() in TURNS:
                ends.append((TURNS[m.group()], m.start()))
            elif ends and ends[-1][0] == m.group():
                ends.pop()
        if ends:
            raise Wrong("syntax.character", ends[0][1], "text that isn't turned back")

    def until_close(self, string):
        """Tokens up to the end of the file or, in an interpolation, to the `}` that closes it."""
        text, depth = self.text, 0
        while self.pos < len(text):
            at, c = self.pos, text[self.pos]
            if c in " \t":
                self.pos += 1
            elif c == "\n" or text.startswith("\r\n", at):
                if string == '"':
                    raise Wrong("syntax.unclosed_string", at, "a line break in an interpolation of a one-line string")
                self.newline = True
                self.pos += 1 if c == "\n" else 2
            elif text.startswith("//", at):
                end = text.find("\n", at)
                self.pos = len(text) if end < 0 else end - (text[end - 1] == "\r")
                if m := re.compile("[\r\x85\u2028\u2029]").search(text, at, self.pos):
                    raise Wrong("syntax.character", m.start(), "a line comment that seems to end")
                self.turned(at, self.pos)
            elif text.startswith("/*", at):
                self.block_comment(string)
            elif c == "_" or xid_start(c):
                end = at + 1
                while end < len(text) and xid_continue(text[end]):
                    end += 1
                self.push("word", at, end)
            elif c in "0123456789":
                self.number()
            elif c == '"':
                self.string()
            elif c == "'":
                self.char()
            elif raw := RAW.match(text, at):
                if string == '"' and "\n" in raw.group():
                    raise Wrong("syntax.unclosed_string", at, "a line break in a one-line string")
                self.turned(at, raw.end())
                self.push("string", at, raw.end())
            elif c == "#" and re.match(r'#+"', text[at:]):
                raise Wrong("syntax.unclosed_string", at, "a raw string is not closed")
            elif c == "#":
                end = at + 1
                while end < len(text) and xid_continue(text[end]):
                    end += 1
                if not re.fullmatch(r"#(?:[0-9a-fA-F]{6}|[0-9a-fA-F]{8})", text[at:end]):
                    raise Wrong("syntax.color", at, "not a color")
                self.push("color", at, end)
            else:
                if c == "}" and depth == 0 and string:
                    return
                symbol = next((s for s in SYMBOLS if text.startswith(s, at)), None)
                if symbol is None:
                    raise Wrong("syntax.character", at, f"unexpected character {c!r}")
                depth += (symbol == "{") - (symbol == "}")
                self.push("symbol", at, at + len(symbol))
        if string:
            raise Wrong("syntax.unclosed_string", self.pos, "an interpolation is not closed")

    def block_comment(self, string):
        start, depth = self.pos, 1
        for m in re.compile(r"/\*|\*/|\n").finditer(self.text, start + 2):
            if m.group() == "\n":
                if string == '"':
                    raise Wrong("syntax.unclosed_string", m.start(), "a line break in a one-line string")
                self.newline = True
                continue
            depth += 1 if m.group() == "/*" else -1
            if depth == 0:
                self.pos = m.end()
                self.turned(start, self.pos)
                return
        raise Wrong("syntax.unclosed_comment", start, "a comment is not closed")

    def number(self):
        start, tokens = self.pos, self.tokens
        if tokens and tokens[-1].text in (".", "?.") and tokens[-1].end == start:
            end = start
            while end < len(self.text) and self.text[end] in "0123456789":
                end += 1
            return self.push("index", start, end)
        end = NUMBER.match(self.text, start).end()
        digits = self.text[start:end].replace("_", "")
        stop = end
        while stop < len(self.text) and xid_continue(self.text[stop]):
            stop += 1
        # `0b` with nothing after it is zero bytes.
        cut = digits == "0" and (self.text[end:end + 1] == "x" or self.text[end:end + 1] == "b" and stop > end + 1)
        decimal = digits[:2] not in ("0x", "0b") and not cut
        if stop == end and self.text[end:end + 1] == "%":
            stop += 1
        suffix = self.text[end:stop]
        if suffix.startswith("_") or (suffix and not decimal):
            raise Wrong("syntax.number", start, "malformed number")
        if suffix and suffix not in UNITS:
            raise Wrong("syntax.unit", end, f"unknown unit {suffix!r}")
        if re.fullmatch(r"[0-9]+|0x.*|0b.*", digits):
            if int(digits, 0 if not decimal else 10) >= 1 << 64:
                raise Wrong("syntax.number", start, "too large")
        elif float(digits) == float("inf"):
            raise Wrong("syntax.number", start, "too large")
        self.push("number", start, stop)

    def escape(self):
        m = ESCAPE.match(self.text, self.pos)
        if not m or (m.group(1) and (int(m.group(1), 16) > 0x10FFFF or 0xD800 <= int(m.group(1), 16) < 0xE000)):
            raise Wrong("syntax.escape", self.pos, "unknown escape")
        self.pos = m.end()

    def char(self):
        start = self.pos
        self.pos += 1
        if self.text[self.pos:self.pos + 1] == "\\":
            self.escape()
        elif self.text[self.pos:self.pos + 1] in ("", "'", "\n", "\r"):
            raise Wrong("syntax.quotes", start, "not one character")
        else:
            self.pos += 1
        if self.text[self.pos:self.pos + 1] != "'":
            raise Wrong("syntax.quotes", start, "not one character")
        self.turned(start, self.pos)
        self.push("char", start, self.pos + 1)

    def string(self):
        text, start = self.text, self.pos
        quote = '"""' if text.startswith('"""', start) else '"'
        first, plain = len(self.tokens), True
        self.push("string-start", start, start + len(quote))
        piece = self.pos

        def flush(end):
            if piece < end:
                self.turned(piece, end)
                self.push("string-text", piece, end)

        while True:
            c = text[self.pos:self.pos + 1]
            if not c or (quote == '"' and c in "\n\r"):
                raise Wrong("syntax.unclosed_string", start, "a string is not closed")
            if text.startswith(quote, self.pos):
                flush(self.pos)
                self.push("string-end", self.pos, self.pos + len(quote))
                break
            if c == "\\":
                self.escape()
            elif c == "$" and text[self.pos + 1:self.pos + 2] == "{":
                plain = False
                flush(self.pos)
                self.push("symbol", self.pos, self.pos + 2)
                self.until_close(quote)
                self.push("symbol", self.pos, self.pos + 1)
                piece = self.pos
            elif c == "$" and re.match(r"[^\W\d]", text[self.pos + 1:self.pos + 2]):
                plain = False
                flush(self.pos)
                end = self.pos + 1
                while end < len(text) and xid_continue(text[end]):
                    end += 1
                if text[self.pos + 1:end] in HARD:
                    raise Wrong("syntax.interpolation", self.pos, "a keyword is not a value")
                self.push("string-name", self.pos, end)
                piece = self.pos
            else:
                self.pos += 1
        if plain:
            opening = self.tokens[first]
            del self.tokens[first:]
            self.tokens.append(Token("string", text[start:self.pos], opening.newline, start, self.pos))


# --------------------------------------------------------------------------------------------------------------------
# Productions
# --------------------------------------------------------------------------------------------------------------------

NOTATION = re.compile(
    r"\s+|(?P<quoted>\"(?:\\.|[^\"\\])*\")|(?P<set>\[(?:\\.|[^\]\\])*\])|<(?P<mark>[a-z-]+)>"
    r"|\?(?P<prose> [^?]+ )\?|(?P<name>[A-Za-z][A-Za-z0-9-]*)|(?P<op>[|()?*+&!=])"
)


def blocks(kinds):
    """Fenced code blocks of these kinds in the chapters: (file, line, kind, text)."""
    fence = re.compile(r"^([ \t]*)[^\n`]*```([a-z-]+)[ \t]*\n(.*?)^[ \t]*```", re.M | re.S)
    for path in sorted((SPEC / "src" / "chapters").glob("*.typ")):
        source = path.read_text(encoding="utf-8")
        for m in fence.finditer(source):
            if m.group(2) in kinds:
                yield path, source.count("\n", 0, m.start()) + 2, m.group(2), m.group(3)


def productions(kind):
    """Name → (tree, place) for every production in blocks of this kind."""
    out = {}
    for path, line, _, text in blocks({kind}):
        for part in re.split(r"^(?=\S)", text, flags=re.M):
            if not part.strip():
                continue
            place = f"{path.name}:{line + text.count(chr(10), 0, text.index(part))}"
            name, tree = parse_production(part, place)
            if name in out:
                raise SystemExit(f"{place}: `{name}` is defined twice, first at {out[name][1]}")
            out[name] = tree, place
    return out


def parse_production(source, place):
    items, at = [], 0
    while at < len(source):
        m = NOTATION.match(source, at)
        if not m:
            raise SystemExit(f"{place}: can't read `{source[at:at + 20]}`")
        if m.lastgroup:
            items.append((m.lastgroup, m.group(m.lastgroup)))
        at = m.end()
    at = 0

    def choice():
        nonlocal at
        options = [sequence()]
        while at < len(items) and items[at] == ("op", "|"):
            at += 1
            options.append(sequence())
        return options[0] if len(options) == 1 else ("choice", options)

    def sequence():
        parts = []
        while at < len(items) and items[at] not in (("op", "|"), ("op", ")")):
            parts.append(repeated())
        if not parts:
            raise SystemExit(f"{place}: an empty alternative")
        return parts[0] if len(parts) == 1 else ("sequence", parts)

    def repeated():
        nonlocal at
        if items[at] in (("op", "&"), ("op", "!")):
            kind = "ahead" if items[at][1] == "&" else "not"
            at += 1
            return kind, repeated()
        kind, value = items[at]
        at += 1
        if (kind, value) == ("op", "("):
            node = choice()
            if at >= len(items) or items[at] != ("op", ")"):
                raise SystemExit(f"{place}: `)` is missing")
            at += 1
        elif kind == "op":
            raise SystemExit(f"{place}: `{value}` is out of place")
        elif kind == "quoted":
            node = "quoted", re.sub(r"\\(.)", r"\1", value[1:-1])
        else:
            node = kind, value
        while at < len(items) and items[at] in (("op", "?"), ("op", "*"), ("op", "+")):
            node = {"?": "optional", "*": "star", "+": "plus"}[items[at][1]], node
            at += 1
        return node

    if len(items) < 3 or items[0][0] != "name" or items[1] != ("op", "="):
        raise SystemExit(f"{place}: a production starts with `Name =`")
    at = 2
    tree = choice()
    if at < len(items):
        raise SystemExit(f"{place}: `{items[at][1]}` is out of place")
    return items[0][1], tree


# Modes: the part of the context that the grammar depends on.
HEAD, FREE = 1, 2
OPENERS = {"(": FREE, "[": FREE, "${": FREE, "{": 0}
CLOSERS = {")", "]", "}"}
STARTS_VALUE = {"number", "string", "string-start", "char", "color"}


class Grammar:
    """A recognizer for productions, read as a parsing expression grammar."""

    def __init__(self, rules, tokens_known):
        self.rules = rules
        self.known = tokens_known
        self.compiled = {}
        for name in rules:
            self.compiled[name] = self.rule(name)

    def rule(self, name):
        body = None

        def run(at, mode):
            nonlocal body
            key = name, at, mode
            memo = self.memo
            if key in memo:
                return memo[key]
            if body is None:
                body = self.compile(self.rules[name][0])
            memo[key] = -1  # Left recursion would end here.
            result = memo[key] = body(at, mode)
            return result

        return run

    def compile(self, node):
        kind, value = node
        if kind == "name":
            if value in self.rules:
                return lambda at, mode: self.compiled[value](at, mode)
            return self.token(value)
        if kind == "quoted":
            return self.literal(value)
        if kind == "mark":
            return getattr(self, "mark_" + value.replace("-", "_"))
        if kind == "choice":
            options = [self.compile(v) for v in value]

            def choice(at, mode):
                for option in options:
                    end = option(at, mode)
                    if end >= 0:
                        return end
                return -1

            return choice
        if kind == "sequence":
            return self.sequence(value)
        part = self.compile(value)
        if kind == "optional":
            return lambda at, mode: max(part(at, mode), at)
        if kind in ("star", "plus"):

            def repeat(at, mode):
                end = part(at, mode)
                if end < 0 and kind == "plus":
                    return -1
                while end > at:
                    at = end
                    end = part(at, mode)
                return at

            return repeat
        if kind == "ahead":
            return lambda at, mode: at if self.quietly(part, at, mode) >= 0 else -1
        if kind == "not":
            return lambda at, mode: at if self.quietly(part, at, mode) < 0 else -1
        raise SystemExit(f"can't run {node}")

    def sequence(self, parts):
        # The mode of each part follows from the brackets and marks before it in the same sequence.
        steps, inside, head = [], [], False
        for part in parts:
            if part[0] == "quoted" and part[1] in CLOSERS and inside:
                inside.pop()
            steps.append((self.compile(part), inside[-1] if inside else (-2 if head else -1)))
            if part[0] == "quoted" and part[1] in OPENERS:
                inside.append(OPENERS[part[1]])
            if part == ("mark", "head"):
                head = True

        def sequence(at, mode):
            for step, own in steps:
                at = step(at, mode if own == -1 else mode | HEAD if own == -2 else own)
                if at < 0:
                    return -1
            return at

        return sequence

    # Tokens.

    def start(self, tokens):
        self.tokens = tokens
        self.memo = {}
        self.furthest, self.expected, self.quiet = 0, set(), 0

    def quietly(self, part, at, mode):
        self.quiet += 1
        end = part(at, mode)
        self.quiet -= 1
        return end

    def fail(self, at, what):
        if at >= self.furthest and not self.quiet:
            if at > self.furthest:
                self.furthest, self.expected = at, set()
            self.expected.add(what)
        return -1

    def literal(self, text):
        def literal(at, _mode):
            token = self.tokens[at]
            if token.text == text and token.kind in ("word", "symbol"):
                return at + 1
            return self.fail(at, f"`{text}`")

        return literal

    def token(self, name):
        if name not in self.known:
            raise SystemExit(f"`{name}` is not defined")
        test = {
            "name": lambda t: t.kind == "word" and t.text not in HARD and t.text != "_",
            "hard-keyword": lambda t: t.kind == "word" and t.text in HARD,
            "upper-name": lambda t: t.kind == "word" and t.text not in HARD and upper(t.text[0]),
            "lower-name": lambda t: t.kind == "word"
            and t.text not in HARD
            and t.text != "_"
            and not upper(t.text[0]),
            "word": lambda t: t.kind == "word" and t.text != "_",
        }.get(name, lambda t: t.kind == name)
        return lambda at, _mode: at + 1 if test(self.tokens[at]) else self.fail(at, name)

    # Marks.

    def mark_same_line(self, at, _mode):
        return at if not self.tokens[at].newline else self.fail(at, "something on the same line")

    def mark_joined(self, at, mode):
        return at if mode & FREE or not self.tokens[at].newline else self.fail(at, "something on the same line")

    def mark_touching(self, at, _mode):
        return at if self.tokens[at].start == self.tokens[at - 1].end else -1

    def mark_after_name(self, at, _mode):
        before = self.tokens[at - 1]
        return at if before.kind == "word" and before.end == self.tokens[at].start else -1

    def mark_children(self, at, mode):
        return at if not mode & HEAD else -1

    def mark_head(self, at, _mode):
        return at

    def mark_line_end(self, at, _mode):
        return at if self.tokens[at].newline else self.fail(at, "a line break")

    def mark_after_closing(self, at, _mode):
        before = self.tokens[at - 1]
        return at if before.text in (")", "}") or before.kind in ("string", "string-end") else -1

    def mark_value_follows(self, at, _mode):
        word, token, after = self.tokens[at - 1], self.tokens[at], self.tokens[min(at + 1, len(self.tokens) - 1)]
        spaced = token.start > word.end
        if token.newline:
            return -1
        if token.text in (".", "(", "[") and token.kind == "symbol":
            return at if spaced else -1
        if token.text == "-" and token.kind == "symbol":
            return at if spaced and after.start == token.end else -1
        if token.kind in STARTS_VALUE or token.text == "!":
            return at
        starts = {"true", "false", "none", "if", "match", "async", "await", "spawn"}
        return at if token.kind == "word" and (token.text not in HARD or token.text in starts) else -1

    # Whole texts.

    def accepts(self, tokens, start):
        self.start(tokens)
        end = self.compiled[start](0, 0)
        if end >= 0 and tokens[end].kind == "end":
            return None
        if end >= 0:
            self.fail(end, "the end")
        token = tokens[self.furthest]
        wanted = ", ".join(sorted(self.expected)) or "something else"
        return Wrong("syntax", token.start, f"found {token.text!r}, expected {wanted}")


def walk(tree):
    kind, value = tree
    yield tree
    if isinstance(value, list):
        for part in value:
            yield from walk(part)
    elif isinstance(value, tuple):
        yield from walk(value)


# --------------------------------------------------------------------------------------------------------------------
# The lexical productions, run on characters
# --------------------------------------------------------------------------------------------------------------------


class Letters(Grammar):
    PROSE = {
        "upper": upper,
        "xid-start": xid_start,
        "xid-continue": xid_continue,
        "any-character": lambda c: True,
    }

    def __init__(self, rules):
        super().__init__(rules, set())

    def start(self, text):
        super().start(text)

    def fail(self, at, what):
        return -1

    def compile(self, node):
        if node[0] == "prose":
            raise SystemExit(f"no meaning for `? {node[1]} ?`")
        if node[0] == "set":
            body = node[1][1:-1]
            unescaped = re.sub(
                r"\\u\{([0-9a-fA-F]+)\}|\\(.)",
                lambda m: re.escape(chr(int(m[1], 16))) if m[1] else {"n": "\\n", "r": "\\r", "t": "\\t"}.get(m[2], re.escape(m[2])),
                body,
            )
            test = re.compile(f"[{unescaped}]")
            return lambda at, _mode: at + 1 if at < len(self.tokens) and test.match(self.tokens[at]) else -1
        return super().compile(node)

    def rule(self, name):
        if name == "raw-string":
            return lambda at, _mode: m.end() if (m := RAW.match(self.tokens, at)) else -1
        if name in self.PROSE and self.rules[name][0][0] == "prose":
            test = self.PROSE[name]
            return lambda at, _mode: at + 1 if at < len(self.tokens) and test(self.tokens[at]) else -1
        run = super().rule(name)
        return lambda at, mode: run(at, 0)

    def sequence(self, parts):
        steps = [self.compile(part) for part in parts]

        def sequence(at, mode):
            for step in steps:
                at = step(at, mode)
                if at < 0:
                    return -1
            return at

        return sequence

    def literal(self, text):
        text = text.replace("\\n", "\n")
        return lambda at, _mode: at + len(text) if self.tokens.startswith(text, at) else -1

    def split(self, text):
        """Ends of the tokens of a text, or the position where the productions don't match."""
        self.start(text)
        ends, at = [], 1 if text.startswith("\ufeff") else 0
        while at < len(text):
            space = self.compiled["space"](at, 0)
            if space > at:
                at = space
                continue
            after_dot = ends and ends[-1][1] == at and text[slice(*ends[-1])] in (".", "?.")
            end = self.compiled["index"](at, 0) if after_dot else -1
            if end < 0:
                end = self.compiled["token"](at, 0)
            if end <= at:
                return ends, at
            ends.append((at, end))
            at = end
        return ends, None


# --------------------------------------------------------------------------------------------------------------------
# Checks
# --------------------------------------------------------------------------------------------------------------------

# Whole files that are wrong: (code or None for any, text).
WRONG = [
    # A sign that a function can't have as its name, or one with type parameters.
    ("", "struct A { func +=(b: A) -> A = b }"),
    ("", "struct A { func ==(b: A) -> bool = true }"),
    ("", "struct A { func <<(b: int) -> A = self }"),
    ("", "struct A { func +<T>(b: T) -> A = self }"),
    ("", "struct A { func\n+(b: A) -> A = b }"),
    # Lexical
    ("syntax.unit", "const a = 1.5em"),
    ("syntax.number", "const a = 1__0"),
    ("syntax.number", "const a = 1_"),
    ("syntax.number", "const a = 0x"),
    ("syntax.number", "const a = 0xffpx"),
    ("syntax.number", "const a = 0b12"),
    ("syntax.number", "const a = 0b2"),
    ("syntax.number", "const a = 0b_"),
    ("syntax.number", "const a = 18446744073709551616"),
    ("syntax.number", "const a = 1e999"),
    ("syntax.color", "const a = #fff"),
    ("syntax.color", "const a = #12345g"),
    ("syntax", "const a = 1 @ 2"),
    ("syntax", "@ allow(a.b, \"c\") const d = 1"),
    ("syntax", "@allow (a.b, \"c\") const d = 1"),
    ("syntax", "export @allow(a.b, \"c\") const d = 1"),
    ("syntax", "@allow(a.b, \"c\") import d"),
    ("syntax", "func a() { @allow(b.c, \"d\") }"),
    ("syntax", "@inline func a() { }"),
    ("syntax.character", "const a = b \\ c"),
    ("syntax.character", "const a\u00a0= 1"),
    ("syntax.quotes", "const a = 'ab'"),
    ("syntax.quotes", "const a = ''"),
    ("syntax.escape", 'const a = "\\q"'),
    ("syntax.escape", 'const a = "\\u{d800}"'),
    ("syntax.escape", 'const a = "\\u{110000}"'),
    ("syntax.unclosed_string", 'const a = "abc\n"'),
    ("syntax.unclosed_string", 'const a = "${b\n}"'),
    ("syntax.unclosed_string", 'const a = """abc'),
    ("syntax.unclosed_string", 'const a = #"abc"'),
    ("syntax.unclosed_string", 'const a = ##"abc"#'),
    ("syntax.unclosed_string", 'const a = #"a\nb"#'),
    ("syntax.unclosed_string", 'const a = #"""abc"#'),
    ("syntax.unclosed_string", 'const a = "${#"""b\n"""#}"'),
    (None, 'const a = #"abc"##'),
    ("syntax.unclosed_comment", "/* a /* b */ const a = 1"),
    ("syntax.interpolation", 'const a = "$if"'),
    # Numbers and `%`
    (None, "const a = 10%3"),
    (None, "const a = 10% 3"),
    (None, "const a = .5"),
    (None, "const a = 5."),
    # Operators
    (None, "const a = b == c == d"),
    (None, "const a = b < c < d"),
    (None, "const a = b is .c is .d"),
    (None, "const a = 1..2..3"),
    (None, "const a = b > = c"),
    (None, "const a = b > > c"),
    (None, "const a = +b"),
    (None, "const a = -5.abs()"),
    (None, "const a = b * -5px?.abs()"),
    (None, "const a = - -5\n  .abs()"),
    (None, "const a = b ?? x => x"),
    (None, "const a = b + x => x"),
    (None, "const a = b ? c : d"),
    (None, "const a = ()"),
    (None, "const a = (b,)"),
    (None, "const a = [b: c, d]"),
    (None, "const a = {}"),
    (None, "const a = _"),
    (None, "const a = b.(c)"),
    (None, "const a = func (b) => c"),
    # Line breaks
    (None, "func f() {\n  g\n  (1)[2] = 3 4\n}"),
    (None, "func f() {\n  let a = b\n    - c - \n}"),
    (None, "func f() { a = 1 b = 2 }"),
    (None, "func f() { g() b = 2 }"),
    (None, "func f() { g() b() }"),
    (None, "component A { Text(\"a\") state b = 1 }"),
    (None, "func f() { let a = raw 1px }"),
    (None, "component A { B(c: 1px + raw 2px) }"),
    (None, "component A { B(c: if d { bind e } else { f }) }"),
    (None, "component A { B(c: raw raw 1px) }"),
    (None, "func f() { g(1) 2 }"),
    (None, "func f() { a b }"),
    (None, "func f() { a\n  = 1 }"),
    (None, "func f() { let a }"),
    (None, "component A {\n  Row\n  { \"a\" }\n}"),
    (None, "component A { Row { a b } }"),
    (None, "const a: int = f\n  ? b"),
    # Braces
    (None, "component A { row { \"a\" } }"),
    (None, "func f() { if A { b() } { c() } }"),
    (None, "func f() { { a() } }"),
    (None, "component A { for x in Row { \"a\" } { x } }"),
    # Statements and patterns
    (None, "func f() { for x of xs { } }"),
    (None, "func f() { for (var i = 0; i < 3; i += 1) { } }"),
    (None, "func f() { if a { } else b }"),
    (None, "func f() { if a = b { } }"),
    (None, "func f() { match a { b => c } }"),
    (None, "func f() { match a { case b: c } }"),
    (None, "func f() { match a { case b => c,, case d => e } }"),
    (None, "func f() { match a { , case b => c } }"),
    (None, "func f() { match a { case let b => c } }"),
    (None, 'func f() { match a { case "$b" => c } }'),
    (None, "func f() { let func = 1 }"),
    (None, "func f() { func g() { } }"),
    (None, "func f() { if a { b } + 1 }"),
    # Declarations
    (None, "func f(a, b) { }"),
    (None, "func f(a: int = 1, b) { }"),
    (None, "export import a"),
    (None, "import a.*"),
    (None, "import a as b"),
    (None, "component A { state b }"),
    (None, "component A { property b }"),
    (None, "component A { property b = 1 }"),
    (None, "component A { event b }"),
    (None, "component A { const b = 1 }"),
    (None, "struct A { b }"),
    (None, "enum A { case b,, case c }"),
    (None, "enum A { , case b }"),
    (None, "enum A { case b, c }"),
    (None, "enum A { case b, func c() { }, }"),
    (None, "theme A { b { c = 1,, d = 2 } }"),
    (None, "theme A { b { c = 1 }, d { e = 2 } }"),
    (None, "template A for B { set c = 1, set d = 2 }"),
    (None, "component A { B(when c { set d = 1, set e = 2 }) }"),
    (None, "func f() { a = 1, b = 2 }"),
    (None, "func f() { a(), b() }"),
    (None, "struct A { is: bool }"),
    (None, "enum A { b, c }"),
    (None, "theme A { b = 1 }"),
    (None, "template A { set b = c }"),
    (None, "template A for B { b = c }"),
    (None, "context a = 1"),
    (None, "app A { route => B() }"),
    (None, "kernel a(b: int) { reference = b }"),
    (None, "let a = 1"),
    (None, "test name { }"),
    (None, "test \"a\"\n  with { b: C() } { }"),
    (None, "service A { event b() }"),
    (None, "component A { B(on click: c()) }"),
    (None, "component A { B(on click(c)) }"),
    (None, "component A { event b() -> bool }"),
    (None, "gesture A { when b { on click } }"),
    (None, "component A { key a }"),
    (None, "component A { B() key a }"),
    (None, "component A { B(on click = c()) }"),
    (None, "component A { B(c: ) }"),
    (None, "component A { B(,) }"),
    (None, "type A = [int]"),
    (None, "type A = ()"),
    (None, "type A = int | none"),
    (None, "type A = (a: int, int)"),
    (None, "type A = (in: int) -> int"),
    # Private members
    (None, "struct A { static private func f() {} }"),
    (None, "enum A { private case b }"),
    (None, "trait A { private func f() }"),
    (None, "component A { private state b = 1 }"),
    (None, "service a { private consume b }"),
    (None, "private func f() {}"),
    (None, "const a = 0xff%16"),
    (None, "const a = b.c(.failed(_))"),
    ("syntax.number", "const a = 99999999999999999999px"),
    ("syntax.number", "const a = 18446744073709551616%"),
    # A component is named by its path
    (None, "component A { self.B { } }"),
    (None, "component A { self.B(1) { \"c\" } }"),
    (None, "component A { self.b.C { } }"),
    # Characters that make a program look like another one
    ("syntax.character", "// a \u202e b\nconst a = 1"),
    ("syntax.character", "/* a \u2067\u202e b \u2069\n */"),
    ("syntax.character", "const a = \"\u2068$b\u2069\""),
    ("syntax.character", "const a = \"\"\"\n  \u202a${b}\n  \"\"\""),
    ("syntax.character", "const a = #\"\u2066 a\"#"),
    ("syntax.character", "const a = '\u202d'"),
    ("syntax.character", "// a\rconst a = 1"),
    ("syntax.character", "// a\u2028const a = 1"),
    ("syntax.character", "/// a\u2029"),
    ("syntax.character", "// a\x85\r\n"),
    ("syntax.character", "// a\r\r\n"),
]

# Right programs that are easy to get wrong.
RIGHT = [
    "component A { B(on click); C(a: 1, on click, on change,); D(on click => b(), on c) }",
    "component A { key a.b { B() } key (a, b) { B() } B() key 1 { } key .c { } if key { \"x\" }; key.d(); key(1); key = 2 }",
    "struct A { func +(b: A) -> A = b func -() -> A = self; func |(b: A) -> A = b func /(b: A) -> A = b }",
    "trait A { static const func *(b: Self) -> Self func ! () -> Self }",
    "const a = - 5 % 3 + b%c",
    "const a = b<c && d > e",
    "const a = f(b < c, d > e)",
    "const a = f(b<c, d>(e))",
    "const a = json.decode<List<Map<string, int>>>(b)",
    "const a = b >> 2 >= c",
    "const a: List<int>= []",
    "const a = p.0.1 + p?.0",
    "const a = 1..<b.count",
    "const a = 1.5.floor() + 2.abs()",
    "const a = (-5).abs() - 5.abs() + -(5.abs()) - b.c",
    "test \"a\" with { b: C(), d } { e() }",
    "service A { mount { a() } }",
    'const a = "${"${"b"}"}$c.d $$ 5$ $1 {e}"',
    'const a = "${ if b { "}" } else { c } }"',
    "const a = (b\n  - c)",
    "const a = b\n  + c\n  .d\n  ?? e",
    "const a = () => {}",
    "const a = async (b: int, _) => await c(b)",
    "const a: ((int) -> int?)? = none",
    "type A = (a: int, (b: string) -> bool) -> int",
    "const a: int?? = none",
    "const a = -b is .c | .d && !e",
    "const a = b * if c { 1 } else { 2 } + 3",
    "const a = 0xff_00 + 0b10_1 + 1_000px + 2e-3 + 1.2x + 50%",
    "const a = 0b + 1b - 2gb",
    "const component = state + key + on + raw + expect",
    "const a = raw - 1 + raw(2) + raw.b",
    "component A { B(raw -1px, c: raw (d + e), on: 1, use: 2, when: 3, use, on, when) }",
    "component A { state state = 1\n  Text(\"$state\")\n  state\n  watch }",
    "func f() { if a == B(1) { c() } }",
    "func f() { match P(1, 2) { case (0, _) => a, case _ {} } }",
    "func f() { match a { case b if c => d, case _ if (c) => e } }",
    "func f() { g()\n  .h()\n  let a = 1 - 1; a = 2 }",
    "func f() { return\n  -1 }",
    "func f() { if a { } else { }\n  .b }",
    "func f() { expect (a || b) && c\n  expect(a)\n  expect .a == b\n  expect = 1\n  expect.a() }",
    "struct A { b: int, c: int }",
    "enum A { case b(c: int = 1, d: int? = none), case e(int = 2,), case f }",
    "func f() { g() let b = 2; g() return }",
    "func f() { g() go b }",
    "component A { B(c: raw if d { 1px } else { 2px }, raw d ?? e) }",
    "template A for B { set c = raw 1px }",
    "component A { B(c: if d { raw 1px } else { match e { case f => raw -2px, case _ { raw .g } } }) }",
    "func f() { raw = 1; raw(2)\n  raw - 1\n  raw.a() }",
    "func f() { go = 1\n  go tracking\n  go(1) }",
    "component A { provide b = () => c() { d } }",
    "component A { for x in xs.filter(x => x) key key(x) { x } }",
    "component A { Row { Icon(.star) Text(\"a\") \"b\" if c { } let d = e } }",
    "component A { if let .b(c) = d, let e = f, e > 3 { } }",
    "struct A { is_b: int, c: int; d: int static func is(e: int) -> bool = e.is(1) }",
    "func f(a: int = 1)\n  -> int\n  needs { b }\n{ return await await c()?.d()? }",
    "component A { state b = 1 property c: int func d() { } D() }",
    "const a = 18446744073709551615px + 1e20px + 99999999999999999999.0px",
    "component A { self.B(1)\n self.B\n selfish.B { } }",
    "// a \u202e\u2067b\u2069\u202c c\r\n/* \u2068 a\n  \u2069 \u2028 */ const a = '\u202c'",
    "const a = \"\u202ba\u202c $b \\u{202e}\"",
    "extern c \"a.h\" link \"a\" { type B = \"b*\" close: b_close; func b(out c: int, out: int) -> int }",
    "enum A { case b, case c(d: int, e: int), case f, }",
    "enum A {\n  case b,\n  case c,\n  func d() { }\n}",
    "enum A { case b; case c, case d case e }",
    "func f() { match a { case b => c, case d => e, } }",
    "func f() {\n  match a {\n    case b => c,\n    case d { },\n  }\n}",
    "func f() { match a { case b => c(1, 2), case d => [1, 2], case e => (g, h) => g, case i => match j { case k => l, case m => n } } }",
    "func f() { g(match a { case b => c, case d => e }, match a { case _ => b, }, c) }",
    "theme A { b { c = 1, d: int = f(1, 2), e = (g, h) => g, } func i() -> int = 1 }",
    "theme A {\n  b {\n    c = 1,\n    d = 2,\n  }\n}",
    "theme A { b { c = () => let d = 1, e = 2 } }",
    "/// a\n@allow(b.c, \"d\") @allow(extern.for, \"e\",)\nexport func f() {\n  @allow(g.h, \"i\") let j = 1\n  @allow(g.h, \"i\")\n  k()\n}",
    "component A { @allow(b.c, \"d\") state e = 1; @allow(f.g, \"h\") Row { @allow(i.j, \"k\") Text(\"l\") } }",
    "struct A { @allow(b.c, \"d\") e: int, @allow(b.c, \"d\") private f: int }\nenum G { @allow(b.c, \"d\") case h, case i }",
    "theme A { @allow(b.c, \"d\") e { @allow(f.g, \"h\") i = 1, j = 2 } }\ntemplate B for C { @allow(d.e, \"f\") set g = 1 }",
    "func allow(allow: int) -> int = allow",
    "func f() { a |= 1; a[0] &= b | c; a.b ^= 2 }\nfunc g() { a <<= 1; a >>= 2\n  let b: List<List<int>>= [] }",
    "func f() { match a { case b => let c = 1, case d => return, case e => return f, } }",
    "extern c \"a.h\" link \"a\" { type B = \"b*\" close: b_close  func b(out c: int, out: int) -> int }",
    "component A { watch a => B { }\n  watch c needs { d } { } }",
    "test \"a\" { let b = render C() with { } at (1px, 2px,) }",
    "const a = s.reaches(.failed(_)) || s.reaches(b, c + 1) || s.reaches(b + 1)",
    "component A { B(raw \"b\" + c, d: raw \"${e}\" + f, g: raw h + 1px) }",
]


def show(path, text, wrong):
    line = text.count("\n", 0, wrong.at) + 1
    column = wrong.at - (text.rfind("\n", 0, wrong.at) + 1) + 1
    return f"{path}:{line}:{column}: {wrong}"


def check(grammar, text, starts):
    """The problem with a text, or None when one of the start symbols covers it."""
    try:
        tokens = Lexer(text).run()
    except Wrong as wrong:
        return wrong
    worst = None
    for start in starts:
        wrong = grammar.accepts(tokens, start)
        if wrong is None:
            return None
        if worst is None or wrong.at > worst.at:
            worst = wrong
    return worst


def main():
    lexical, syntax = productions("lexical"), productions("grammar")
    token_names = {
        "name", "upper-name", "lower-name", "word", "index", "number", "char", "color",
        "string", "string-start", "string-text", "string-name", "string-end", "hard-keyword",
    }  # fmt: skip
    problems = []

    # Every name has a definition, and every production is used.
    for own, others, roots in ((lexical, {}, {"token", "space"}), (syntax, lexical, {"Module"})):
        used = set(roots)
        for name, (tree, place) in own.items():
            for kind, value in walk(tree):
                if kind == "name":
                    used.add(value)
                    if value not in own and value not in others:
                        problems.append(f"{place}: `{value}` has no production")
                if kind == "mark" and not hasattr(Grammar, "mark_" + value.replace("-", "_")):
                    problems.append(f"{place}: unknown mark <{value}>")
        for name, (_, place) in own.items():
            if name not in used and own is syntax:
                problems.append(f"{place}: `{name}` is never used")
    for name in token_names - set(lexical):
        problems.append(f"the lexical grammar doesn't define `{name}`")
    if problems:
        print("\n".join(problems))
        return 1

    # A code block may be a part of a component or function.
    syntax["Snippet"] = parse_production("Snippet = Members", "check_grammar.py")[1], "check_grammar.py"
    grammar = Grammar(syntax, token_names)
    letters = Letters(lexical)
    files = [Path(a) for a in sys.argv[1:]]
    everything = not files
    if everything:
        files = sorted([*(ROOT / "std").rglob("*.mos"), *(ROOT / "examples").rglob("*.mos")])
    accepted = compared = 0
    for path in files:
        text = path.read_text(encoding="utf-8")
        shown = path.relative_to(ROOT) if path.is_absolute() and path.is_relative_to(ROOT) else path
        wrong = check(grammar, text, ["Module"])
        if wrong:
            problems.append(show(shown, text, wrong))
            continue
        accepted += 1
        # The two lexers agree. The icons are all alike, so a part is enough.
        part = text[:40000].rsplit("\n", 1)[0] if len(text) > 200000 else text
        ends, stuck = letters.split(part)
        hand = [(t.start, t.end) for t in merge_strings(Lexer(part).run())]
        if stuck is not None or ends != hand:
            at = stuck if stuck is not None else next(a[0] for a, b in zip(ends, hand) if a != b)
            problems.append(show(shown, text, Wrong("lexical", at, "the lexical productions disagree with the lexer")))
        compared += len(hand)
    print(f"{accepted} of {len(files)} files accepted, {compared} tokens split alike")

    if everything:
        starts = ["Module", "Snippet"]
        good = bad = 0
        for path, line, kind, text in blocks({"mosaic", "mosaic-error"}):
            indent = min((len(s) - len(s.lstrip()) for s in text.splitlines() if s.strip()), default=0)
            text = "\n".join(s[indent:] for s in text.splitlines())
            wrong = check(grammar, text, starts)
            if kind == "mosaic":
                good += 1
                if wrong:
                    problems.append(show(f"{path.name} (block at line {line})", text, wrong))
            else:
                bad += 1
                if not wrong:
                    problems.append(f"{path.name}:{line}: a block marked wrong is accepted")
        print(f"{good} examples and {bad} wrong examples in the specification")
        for text in RIGHT:
            wrong = check(grammar, text, ["Module"])
            if wrong:
                problems.append(f"rejected: {text!r}\n    {wrong}")
        for code, text in WRONG:
            wrong = check(grammar, text, ["Module"])
            if wrong is None:
                problems.append(f"accepted: {text!r}")
            elif code and wrong.code != code:
                problems.append(f"{text!r} gives {wrong.code} instead of {code}")
        print(f"{len(RIGHT)} tricky programs accepted, {len(WRONG)} wrong programs rejected")
    print("\n".join(problems) if problems else "no problems")
    return 1 if problems else 0


def merge_strings(tokens):
    """Tokens as the lexical productions see them: a string with everything in it is one."""
    depth, start = 0, None
    for token in tokens:
        if token.kind == "end":
            continue
        if token.kind == "string-start":
            if depth == 0:
                start = token.start
            depth += 1
        elif token.kind == "string-end":
            depth -= 1
            if depth == 0:
                yield Token("string", "", False, start, token.end)
        elif depth == 0:
            yield token


if __name__ == "__main__":
    sys.setrecursionlimit(1_000_000)
    threading.stack_size(512 * 1024 * 1024)
    status = []
    thread = threading.Thread(target=lambda: status.append(main()))
    thread.start()
    thread.join()
    sys.exit(status[0] if status else 1)
