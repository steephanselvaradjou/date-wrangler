"""``date-wrangler "q1 fy25"``: what does this think that phrase means?

The program is the one of the Rust package, compiled into this one. ``--json`` is the answer an
agent's tool call gets, which is what lets a skill run this command.
"""

from __future__ import annotations

import sys

from . import _clock, _core


def main(argv: list[str] | None = None) -> int:
    """0 when there is an answer, 1 when there is no date, 2 for a wrong option."""
    for stream in (sys.stdout, sys.stderr):
        # Windows consoles default to a code page without most letters.
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8")
    out, err, code = _core.command_line(sys.argv[1:] if argv is None else argv, _clock.today)
    sys.stdout.write(out)
    sys.stderr.write(err)
    return code


if __name__ == "__main__":
    raise SystemExit(main())
