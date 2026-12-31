"""Sees whether a program is made of anything that isn't named: `made_of.py target/debug/mosaic.d crates std …`.

Otherwise a change there would go on with the old program out of the cache.
"""

import re
import sys
from pathlib import Path

root = Path.cwd().resolve()
named = [root / name for name in [*sys.argv[2:], "target"]]
text = Path(sys.argv[1]).read_text().split(": ", 1)[1]
files = {Path(name.replace("\\ ", " ")).resolve() for name in re.split(r"(?<!\\)\s+", text) if name}
missing = sorted(str(f.relative_to(root)) for f in files if f.is_relative_to(root) and not any(f.is_relative_to(n) for n in named))
if missing or len(files) < 100:
    sys.exit(f"{len(files)} files, and these aren't named in action.yml: {', '.join(missing)}")
print(f"{len(files)} files, all of them named")
