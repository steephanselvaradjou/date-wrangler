"""What stands beside a month: the weeks of "March 2027, week 2 and week 3", and the year of
"January to December 2025"."""

from __future__ import annotations

import re
from collections.abc import Sequence

from ._connectors import _CUE, _WEAK_RULES, _looks_like_a_person, _Raw
from ._scanning import (
    _BLANKS,
    _THEN_ISO,
    _in_a_year,
    _is_a_year,
    _opens_a_line,
    _scan,
    _takes_a_year,
    _year_from_now,
)
from .config import WranglerConfig
from .spec import Kind, Spec
from .types import Grain
from .vocab import MONTH_DISPLAY, MONTHS

#: Between the two ends of a span: "January to March".
_TO_THE_END = re.compile(r"\s*(?:-|\u2013|\u2014|\b(?:to|through|thru|until|till)\b)\s*$", re.I)
_AND_THE_END = re.compile(r"\s+and\s+$", re.IGNORECASE)
_BETWEEN = re.compile(r"\bbetween\s+$", re.IGNORECASE)
_THEN_WEEKS = re.compile(r"[\s,:(-]+(?=(?:week|wk))", re.IGNORECASE)
_MORE_WEEKS = re.compile(r"\d|(?:week|wk)", re.IGNORECASE)
_A_PLAIN_WEEK = re.compile(r"(?:week|wk)\s*0?([1-5]),?", re.IGNORECASE)
#: Just before a week that is not the month's: "fiscal week 3" is another rule's, but "ISO
#: week 3" opens at "week", and "3 days a week 4 hours each" names no week.
_ANOTHER_WEEK = re.compile(
    r"(?:\b(?:a|an|per|each|every|this|next|last|days?|hours?|project|sprint|gestation(?:al)?"
    r"|pregnancy|course|training|season)[ \t-]*"
    r"|\biso(?:[ \t-]*8601)?[ \t-]+)\Z",
    re.IGNORECASE,
)
#: Just after one that is counted from something else: "week 5 of employment", "week 4 after
#: delivery".
_OF_ANOTHER = re.compile(r"[ \t]+(?:of|after|before|post|since)\b", re.IGNORECASE)
#: Between two weeks of one month: a few words that join them, whatever they are -- "to",
#: "as well as", "instead of" -- or any at all where the next opens an item of the line, "week
#: 1 - kickoff with everybody, week 2 - build". REGRESSION: only "to", "and" and a few were
#: taken, and "March 2027, week 1 through week 3" ran to week 3 of 2028.
_JOINS_WEEKS = re.compile(r"[^.!?\n]{1,20}|[^\n]*(?:[^\w\s]|\b(?:and|or|then|to))[ \t]*", re.I)
#: How near a week is to the "week 3, March 2027" it is listed with.
_JUST_BEFORE = re.compile(r"(?:[^.:\n]|\bvs\.){1,20}", re.IGNORECASE)
_QUOTED_YEAR_GAP = re.compile(r"[ \t]*(?:,[ \t]*)?'$")
_THEN_ITS_YEAR = re.compile(r"[\s,(]*$")


#: A line that ends with its month, "March 2027:", "## Plan for March 2027".
#: Never two runs of blanks side by side: each way of sharing them out would be tried.
_ENDS_THE_LINE = re.compile(
    r"[ \t]*(?:(?:\*\*|__)[ \t]*)?(?::[ \t]*)?(?:(?:\*\*|__)[ \t]*)?\r?\n"
)
#: The start of an item listed below it: "- ", "* ", "1. ", or a week at the start of a line.
_ITEM = re.compile(
    r"[ \t]*(?:(?:[-*+\u2022\u2013\u2014]|\d{1,2}[.)])[ \t]+|(?=(?:week|wk)s?\b))", re.IGNORECASE
)
_WEEK_THEN_A_WORD = re.compile(r"[ \t]*(?:week|wk)s?\s*\d{1,2}[ \t]+\w", re.IGNORECASE)
_A_WEEK_NEXT = re.compile(r"\s*(?:week|wk)s?\s*\d", re.IGNORECASE)
_HASHES = re.compile(r"[ \t]*(#*)")
_SAYS_WEEK = re.compile(r"(?:week|wk)s?\s*\d|\d", re.IGNORECASE)


def _weeks_under_a_month(raws: list[_Raw], text: str) -> list[_Raw]:
    """The weeks of a list under a month: "March 2027" and below it "- week 1: design",
    "- week 2: build". With a week past five among them they are the year's, all of them. A
    day of that month, "- 5 March", is of its year.

    REGRESSION: "week 1" under "March 2027" ended a span from that March, in January 2028.
    """
    if "\n" not in text:
        return raws
    out = list(raws)
    for i, heading in enumerate(raws):
        if not _is_a_heading(heading, text):
            continue
        if i and "\n" not in text[raws[i - 1].end : heading.start]:
            continue  # "January to March 2027"
        below: list[int] = []
        read = text.find("\n", heading.end) + 1
        level = _depth(text, text.rfind("\n", 0, heading.start) + 1)
        for at in range(i + 1, len(raws)):
            raw = raws[at]
            line = text.rfind("\n", 0, raw.start) + 1
            last = raws[below[-1]].spec.index if below else None
            goes_on = last is not None and raw.spec.index == last + 1
            if (
                _is_a_heading(raw, text)
                or _ITEM.match(text, line) is None
                or _the_list_ends(text, read, line, level, goes_on)
            ):
                break
            read = max(read, line)
            if raw.rule in _WEEK_RULES and _SAYS_WEEK.match(text, raw.start):
                below.append(at)
            elif (
                raw.spec.kind is Kind.ABS_DAY
                and raw.spec.month == heading.spec.month
                and _takes_a_year(raw.spec)
                and heading.spec.year is not None
                and heading.spec.basis is None
            ):
                spec = raw.spec.with_(year=heading.spec.year)
                out[at] = _Raw(raw.rule, spec, raw.start, raw.end)
        if any((raws[at].spec.index or 0) > 5 for at in below):
            continue
        for at in below:
            raw = raws[at]
            if raw.spec.year is None and raw.spec.year_offset is None:
                if _says_another_week(raw, text) or _then_a_year(raws, at, text):
                    continue
                spec = heading.spec.with_(sub_period=(raw.spec.index, 1, Grain.WEEK))
                out[at] = _Raw("month_then_weeks", spec, raw.start, raw.end)
    return out


def _the_list_ends(text: str, start: int, line: int, level: int, goes_on: bool) -> bool:
    """Whether the list below a month ends between ``start`` and the item at ``line``, both
    the start of a line: at a paragraph of its own, "Hello team," after a blank line, or
    where the item itself is one, "Week 2 saw growth." Not at an indented line, which goes on
    with the item above it, nor at a heading below the month's, ``level`` "#" deep; nor at a
    paragraph where the item ``goes_on`` from the week before it, as "Week 2: b" does."""
    blank = False
    pos = start
    while pos < line:
        end = text.find("\n", pos)
        if text[pos:end].isspace() or pos == end:
            blank = True
        elif (
            blank
            and text[pos] not in " \t"
            and _ITEM.match(text, pos) is None
            and not 0 < level < _depth(text, pos)
            and (not goes_on or _depth(text, pos) > 0)
        ):
            return True
        else:
            blank = False
        pos = end + 1
    return blank and not goes_on and _is_a_sentence(text, line)


def _is_a_sentence(text: str, line: int) -> bool:
    """Whether the week at ``line`` opens a sentence, "Week 2 saw growth.", and not an item:
    "Week 2 build", or "Week 1 is for design." with "Week 2 is for build." below it. The
    sentence may run over several lines."""
    if _WEEK_THEN_A_WORD.match(text, line) is None:
        return False
    last = ""
    pos = line
    while pos < len(text):
        end = text.find("\n", pos)
        end = len(text) if end < 0 else end
        row = text[pos:end].strip()
        if pos > line and (not row or _ITEM.match(text, pos) is not None):
            break
        last = row
        pos = end + 1
    return last.endswith((".", "!", "?")) and _A_WEEK_NEXT.match(text, pos) is None


def _depth(text: str, line: int) -> int:
    hashes = _HASHES.match(text, line)
    return len(hashes.group(1)) if hashes is not None else 0


#: "week 1", and each end of "week 1-2".
_WEEK_RULES = frozenset({"week_number", "week_span"})


def _is_a_heading(raw: _Raw, text: str) -> bool:
    """A whole month at the end of its line."""
    spec = raw.spec
    if spec.kind is not Kind.ABS_MONTH or not _ENDS_THE_LINE.match(text, raw.end):
        return False
    plain = Spec(
        Kind.ABS_MONTH, year=spec.year, month=spec.month, basis=spec.basis,
        year_offset=spec.year_offset, confidence=spec.confidence,
    )  # fmt: skip
    return spec == plain


def _weeks_beside_months(raws: list[_Raw], text: str, cfg: WranglerConfig) -> list[_Raw]:
    """What the text around "March 2027, week 2" says of it.

    After "January to", March ends a span and the week stands alone: "January to March 2027,
    week 2" is not a span to the middle of March. And a later week on the same line is that
    month's too: "March 2027: week 1 - design, week 2 - build".
    """
    if not any(raw.rule in ("month_then_weeks", "weeks_then_month") for raw in raws):
        return _weeks_under_a_month(raws, text)
    out: list[_Raw] = []
    month: Spec | None = None
    done = 0
    for i, raw in enumerate(raws):
        if i < done:
            continue
        gap = text[out[-1].end : raw.start] if out else ""
        if raw.rule == "month_then_weeks":
            if _ends_a_span(out, gap, text) or _is_a_verb(raw, text):
                # With the rest of a list, "March, weeks 2 and 3": each begins with a number.
                done = i + 1
                while (
                    done < len(raws)
                    and raws[done].rule == raw.rule
                    and _MORE_WEEKS.match(text, raws[done].start)
                ):
                    done += 1
                month = None
                out.extend(_month_and_weeks(raw.start, raws[done - 1].end, text, cfg))
                continue
            if out and raw.spec.year is None and _is_a_year(out[-1].spec) and _BLANKS.match(gap):
                # "2027 March: week 1", whose year is joined to it only later.
                year = out.pop()
                basis = raw.spec.basis if raw.spec.basis is not None else year.spec.basis
                spec = raw.spec.with_(year=year.spec.year, basis=basis)
                raw = _Raw(raw.rule, spec, year.start, raw.end)
            if i + 1 < len(raws) and raw.spec.year is None:
                dated = _with_the_year_after(raw, raws[i + 1], text)
                if dated is not None:
                    raw, done = dated, i + 2
            month = raw.spec
        elif (
            month is not None
            and _JOINS_WEEKS.fullmatch(gap)
            and not _then_a_year(raws, i, text)
            and (week := _in_the_month(raw, month, text)) is not None
        ):
            out.append(week)
            continue
        elif raw.rule == "weeks_then_month":
            # "week 1 vs week 3, March 2027": the one before is that month's too.
            month = raw.spec
            at, start = len(out) - 1, raw.start
            while (
                at >= 0
                and _JUST_BEFORE.fullmatch(text, out[at].end, start)
                and (week := _in_the_month(out[at], month, text)) is not None
            ):
                out[at], start, at = week, week.start, at - 1
        else:
            month = None
        out.append(raw)
    return _weeks_under_a_month([_with_whole_brackets(raw, text) for raw in out], text)


def _with_whole_brackets(raw: _Raw, text: str) -> _Raw:
    """The first and the last of "March 2027 (weeks 1 and 3)" without the bracket each has
    one half of, so that what is written in their place leaves the brackets whole."""
    if raw.rule != "month_then_weeks":
        return raw
    said = text[raw.start : raw.end]
    if "(" in said and ")" not in said:
        start = raw.start + said.index("(") + 1
        while text[start].isspace():
            start += 1
        return _Raw(raw.rule, raw.spec, start, raw.end)
    if ")" in said and "(" not in said:
        end = raw.start + len(said[: said.index(")")].rstrip())
        return _Raw(raw.rule, raw.spec, raw.start, end)
    return raw


def _in_the_month(raw: _Raw, month: Spec, text: str) -> _Raw | None:
    """"week 3" as that month's week, or None where it says it is another."""
    week = _A_PLAIN_WEEK.fullmatch(text, raw.start, raw.end)
    if (
        raw.rule != "week_number"
        or week is None
        or _says_another_week(raw, text)
    ):
        return None
    spec = month.with_(sub_period=(int(week.group(1)), 1, Grain.WEEK))
    return _Raw("month_then_weeks", spec, raw.start, week.end(1))


def _says_another_week(raw: _Raw, text: str) -> bool:
    before = text[max(0, raw.start - 16) : raw.start]
    return bool(
        _ANOTHER_WEEK.search(before)
        or _THEN_ISO.match(text, raw.end)
        or _OF_ANOTHER.match(text, raw.end)
    )


def _with_the_year_after(raw: _Raw, then: _Raw, text: str) -> _Raw | None:
    """"March week 2 last year" and "March week 2 '27", as "week 2 of March last year" is;
    None where what comes next is not its year."""
    gap = text[raw.end : then.start]
    if then.rule == "quoted_year" and _QUOTED_YEAR_GAP.fullmatch(gap):
        return _Raw(raw.rule, raw.spec.with_(year=then.spec.year), raw.start, then.end)
    year = _year_from_now(then.spec)
    if year is None or not _BLANKS.match(gap):
        return None
    return _Raw(raw.rule, _in_a_year(raw.spec, *year), raw.start, then.end)


def _is_a_verb(raw: _Raw, text: str) -> bool:
    """The "may" of "You may week 1 only", and the "march" of "They march week 2": in small
    letters, with no year, and nothing before to say that a date comes next."""
    word = _WORD.match(text, raw.start)
    return (
        word is not None
        and word.group() in _ALSO_WORDS
        and raw.spec.year is None
        and not _opens_a_line(text[max(0, raw.start - 32) : raw.start], raw.start)
        and _CUE.search(text[max(0, raw.start - 32) : raw.start]) is None
    )


def _then_a_year(raws: list[_Raw], i: int, text: str) -> bool:
    """Whether the week has a year of its own after it: "week 3 last year", "wk 3 (FY26)"."""
    if i + 1 == len(raws) or not _THEN_ITS_YEAR.match(text[raws[i].end : raws[i + 1].start]):
        return False
    after = raws[i + 1].spec
    return _is_a_year(after) or _year_from_now(after) is not None


def _ends_a_span(before: list[_Raw], gap: str, text: str) -> bool:
    """Whether a span from a month or a quarter, not from a week, ends in what comes next."""
    if not before or before[-1].spec.sub_period is not None:
        return False
    if _TO_THE_END.match(gap):
        return True
    lead = text[max(0, before[-1].start - 12) : before[-1].start]
    return _AND_THE_END.match(gap) is not None and _BETWEEN.search(lead) is not None


def _month_and_weeks(start: int, end: int, text: str, cfg: WranglerConfig) -> list[_Raw]:
    """The month and the weeks of "March 2027, weeks 2 and 3", each read alone."""
    between = _THEN_WEEKS.search(text, start, end)
    assert between is not None  # the rule has a week after the month
    return [
        _Raw(alone.rule, alone.spec, start + alone.start, start + alone.end)
        for start, end in ((start, between.start()), (between.end(), end))
        for alone in _scan(text[start:end], cfg, None)
    ]



#: Months that are also names, or ordinary words in small letters.
_ALSO_NAMES = frozenset({"april", "may", "june", "august", "jan"})
_ALSO_WORDS = frozenset({"march", "may", "mar", "sun", "sat", "dec"})
_WORD = re.compile(r"[a-z]+", re.IGNORECASE)
#: A word with a capital just before one of them, "Theresa May and June 2027": a first name,
#: unless it is a word that opens a sentence about the months.
_A_FIRST_NAME = re.compile(r"\b(?!(?:Both|Only|The|All|Either|And|Or)\b)[A-Z][a-z]+[ \t]+$")


_THEN_A_DAY = re.compile(r"[ \t]+\d{1,2}(?:st|nd|rd|th)?(?!\w)", re.IGNORECASE)
#: "Apr. 5", but not "March 2027 to April. 3 teams take part".
_DOT_THEN_A_DAY = re.compile(rf"\.{_THEN_A_DAY.pattern}", re.IGNORECASE)
_SHORT_MONTHS = frozenset(MONTHS) - {name.lower() for name in MONTH_DISPLAY}


def _is_the_month_before(first: Spec, second: Spec) -> bool:
    return (
        second.kind is Kind.ABS_MONTH
        and first.month is not None
        and first.month % 12 + 1 == second.month
    )


def _months_with_a_year_beside(
    raws: list[_Raw],
    links: Sequence[str | None],
    text: str,
    cfg: WranglerConfig,
    kept: set[int],
    dates: list[bool],
) -> set[int]:
    """Months with no cue of their own, joined to a date that has its year written: the
    January of "The year ran January to December 2025."

    REGRESSION: it was dropped for want of a cue, and the answer was December 2025, at full
    confidence. In a list a month that is a name too must be the one before the next: "April
    and May 2027 were good", but not "We met April and March 2027 was cold".
    """
    if len(kept) == len(raws):
        return kept
    found = {i for i in kept if raws[i].rule not in _WEAK_RULES and raws[i].spec.year is not None}
    pairs = [(i, i + 1, i) for i in range(len(raws) - 1)]
    for near, far, link in [(b, a, k) for a, b, k in reversed(pairs)] + pairs:
        raw = raws[far]
        if far in kept or near not in found or raw.rule != "month" or not dates[far]:
            continue
        word = text[raw.start : raw.end].lower().rstrip(".")
        if (
            links[link] is None
            # The March of "March vs March 2024" is this year's, a guess strict mode leaves.
            or (cfg.strictness == "strict" and links[link] != "range" and raw.spec.year is None)
            or (
                links[link] in ("list", "and")
                and word in _ALSO_NAMES
                and (
                    not _is_the_month_before(raw.spec, raws[near].spec)
                    or _A_FIRST_NAME.search(text[max(0, raw.start - 24) : raw.start])
                )
            )
            # "- May 5: lunch" below "March 2027" is a day, though not one that is read.
            or _THEN_A_DAY.match(text, raw.end)
            or (word in _SHORT_MONTHS and _DOT_THEN_A_DAY.match(text, raw.end))
            or (not text[raw.start].isupper() and word in _ALSO_WORDS)
            or _looks_like_a_person(text, raw.start, raw.end)
        ):
            continue
        found.add(far)
    return kept | found
