"""The licences of the code of others that is compiled into the packages.

    python scripts/licences.py          # are the files up to date?
    python scripts/licences.py write    # write them

The Python package and the npm package hold compiled Rust code, and its licences ask that they come
with it. The crate `date-wrangler` is source code alone and needs none of this.
"""

import collections
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PACKAGES = {
    "date-wrangler-python": "python/THIRD-PARTY-LICENSES.txt",
    "date-wrangler-wasm": "javascript/THIRD-PARTY-LICENSES.txt",
}
# Where a crate has several, one of these is enough. "Unicode" is for tables beside the code.
CHOSEN = ("LICENSE-MIT", "LICENSE-MIT.txt", "LICENSE-MIT.md", "LICENSE", "LICENSE.txt")
HEAD = """\
This package contains compiled code of the projects below, under their licences. The licence of
date-wrangler itself is in the file LICENSE.
"""
# It has no crate of its own to read this from.
STANDARD = """\
Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT
OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""
RUST = f"Copyright (c) The Rust Project Contributors\n\n{STANDARD}"


def cargo(*arguments: str) -> str:
    done = subprocess.run(
        ["cargo", *arguments, "--locked"], cwd=ROOT, check=True, capture_output=True
    )
    return done.stdout.decode("utf-8")


def licences(crate: Path) -> list[str]:
    """The texts of the licences of one crate."""
    files = [crate / name for name in CHOSEN if (crate / name).is_file()][:1]
    if not files:
        raise SystemExit(f"{crate.name} has no licence that is known here: look at it")
    files += sorted(crate.rglob("LICENSE-UNICODE"))
    texts = [file.read_text(encoding="utf-8").strip().splitlines() for file in files]
    return ["\n".join(line.rstrip() for line in lines) for lines in texts]


def notices(package: str, folders: dict[str, Path]) -> str:
    # Proc macros run while it is compiled, and are not in what comes out.
    tree = cargo("tree", "-p", package, "-e", "normal,no-proc-macro", "--target", "all",
                 "--prefix", "none", "-f", "{p}")
    crates = {" ".join(line.split()[:2]) for line in tree.splitlines() if line}
    texts = collections.defaultdict(list)
    texts[RUST].append("the Rust standard library")
    for crate in sorted(crates):
        name = crate.split()[0]
        if not name.startswith("date-wrangler"):
            for text in licences(folders[crate]):
                texts[text].append(name)
    parts = [f"{', '.join(names)}\n\n{text}\n" for text, names in texts.items()]
    line = "\n" + "-" * 98 + "\n\n"
    return HEAD + line + line.join(parts)


def main() -> int:
    everything = json.loads(cargo("metadata", "--format-version", "1"))["packages"]
    folders = {f"{p['name']} v{p['version']}": Path(p["manifest_path"]).parent for p in everything}
    old = []
    for package, name in PACKAGES.items():
        text, file = notices(package, folders), ROOT / name
        if sys.argv[1:] == ["write"]:
            file.write_text(text, encoding="utf-8", newline="\n")
        elif not file.is_file() or file.read_text(encoding="utf-8") != text:
            old.append(name)
    if old:
        print(f"not up to date: {', '.join(old)}. Run: python scripts/licences.py write")
    return int(bool(old))


if __name__ == "__main__":
    raise SystemExit(main())
