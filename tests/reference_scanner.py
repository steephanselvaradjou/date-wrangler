"""Every rule as one regular expression: what the library's scanner, which tries only the
rules that can open at each word, must find exactly."""

from __future__ import annotations

import re
from functools import cache

from date_wrangler.rules import RULES


@cache
def scanner() -> re.Pattern[str]:
    # Every rule opens with \b (test_every_rule_opens_with_a_word_boundary), so once is enough.
    each = "|".join(f"(?P<{r.name}>{r.pattern})" for r in RULES if r.pattern is not None)
    return re.compile(rf"\b(?:{each})", re.IGNORECASE)


def matches(text: str) -> list[tuple[int, int, str | None]]:
    return [(m.start(), m.end(), m.lastgroup) for m in scanner().finditer(text)]
