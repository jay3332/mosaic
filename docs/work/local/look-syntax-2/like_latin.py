"""The Greek and Cyrillic letters that Unicode calls confusable with a letter of ASCII, from src/tables.rs of the crate
unicode-security 0.1.2: python3 like_latin.py tables.rs. LIKE_LATIN in crates/mosaic_syntax/src/parser/letters.rs is that
list with the changes that the report names."""
import re,sys,unicodedata as u
t=open(sys.argv[1],encoding="utf-8").read()
i=t.index("CONFUSABLES") if "CONFUSABLES" in t else 0
out={}
for m in re.finditer(r"\('\\u\{([0-9a-f]+)\}',\s*&\[([^\]]*)\]\)", t):
    c=chr(int(m[1],16)); to="".join(chr(int(x,16)) for x in re.findall(r"\\u\{([0-9a-f]+)\}", m[2]))
    if ("CYRILLIC" in u.name(c,"") or "GREEK" in u.name(c,"")) and len(to)==1 and to.isascii() and to.isalpha() and (0x370<=ord(c)<0x530 or 0x1f00<=ord(c)<0x2000):
        out[c]=to
print(" ".join(f"{c}{hex(ord(c))[2:]}>{t}" for c,t in sorted(out.items())))
