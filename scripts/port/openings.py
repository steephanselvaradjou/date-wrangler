"""Writes src/openings.rs of the core from the tables of the Python code."""

import sys

sys.path.insert(0, "src")
from date_wrangler._openings import OPENINGS, AFTER_THE


def q(s):
    o = ""
    for c in s:
        o += {'"': '\\"', "\\": "\\\\"}.get(c) or (c if 32 <= ord(c) < 127 else "\\u{%x}" % ord(c))
    return '"' + o + '"'


out = """//! How each rule can begin: only the rules that can open the way a word does are tried there.
//! Worked out from the patterns: change the rule, and not this file.

/// For each rule, first characters and the second ones that may follow any of them; none where a
/// match may end there. " " is any blank, and `\\u{80}` to `\\u{82}` are what `prefilter.rs` calls
/// DIGIT, SPACE and OTHER.
pub type Openings = &'static [(&'static str, &'static [(&'static str, &'static str)])];

"""
for name, doc, t in (
    ("OPENINGS", "At the start of a word.", OPENINGS),
    ("AFTER_THE", 'The same after "the ", with which many can open.', AFTER_THE),
):
    out += f"/// {doc}\n#[rustfmt::skip]\npub static {name}: Openings = &[\n"
    for rule, pairs in t.items():
        out += f"    ({q(rule)}, &[" + ", ".join(f"({q(a)}, {q(b)})" for a, b in pairs) + "]),\n"
    out += "];\n\n"
open("crates/date-wrangler-core/src/openings.rs", "w", encoding="utf8", newline="\n").write(
    out.rstrip() + "\n"
)
