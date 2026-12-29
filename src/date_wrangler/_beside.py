"""What stands beside a month: the weeks of "March 2027, week 2 and week 3", and the year of
"January to December 2025"."""

from __future__ import annotations

import re
from collections.abc import Sequence

from ._connectors import _CUE, _WEAK_RULES, _looks_like_a_person, _Raw
from ._scanning import (
    _BLANKS,
    _in_a_year,
    _is_a_year,
    _opens_a_line,
    _scan,
    _year_from_now,
)
from .config import WranglerConfig
from .spec import Kind, Spec
from .types import Grain

#: Between the two ends of a span: "January to March".
_TO_THE_END = re.compile(r"\s*(?:-|\u2013|\u2014|\b(?:to|through|thru|until|till)\b)\s*$", re.I)
_AND_THE_END = re.compile(r"\s+and\s+$", re.IGNORECASE)
_BETWEEN = re.compile(r"\bbetween\s+$", re.IGNORECASE)
_THEN_WEEKS = re.compile(r"[\s,:(-]+(?=(?:week|wk))", re.IGNORECASE)
_MORE_WEEKS = re.compile(r"\d|(?:week|wk)", re.IGNORECASE)
_A_PLAIN_WEEK = re.compile(r"(?:week|wk)\s*0?([1-5])", re.IGNORECASE)
#: What comes just before the next week of the same month: "week 1 - design, week 2", "week
#: 1 and week 2". Not a word that says whose week it is: "and fiscal week 3", "ISO week 3".
_THE_NEXT_WEEK = re.compile(r"(?:[^\w\s]|\b(?:and|or|to|then|vs|versus|plus))\s*$", re.I)
_THEN_ITS_YEAR = re.compile(r"[\s,(]*$")


def _weeks_beside_months(raws: list[_Raw], text: str, cfg: WranglerConfig) -> list[_Raw]:
    """What the text around "March 2027, week 2" says of it.

    After "January to", March ends a span and the week stands alone: "January to March 2027,
    week 2" is not a span to the middle of March. And a later week on the same line is that
    month's too: "March 2027: week 1 - design, week 2 - build".
    """
    if not any(raw.rule == "month_then_weeks" for raw in raws):
        return raws
    out: list[_Raw] = []
    month: Spec | None = None
    done = 0
    for i, raw in enumerate(raws):
        if i < done:
            continue
        gap = text[out[-1].end : raw.start] if out else ""
        if raw.rule == "month_then_weeks":
            if _ends_a_span(out, gap, text):
                # With the rest of a list, "March, weeks 2 and 3": each begins with a number.
                done = i + 1
                while done < len(raws) and _MORE_WEEKS.match(text, raws[done].start):
                    done += 1
                month = None
                out.extend(_month_and_weeks(raw.start, raws[done - 1].end, text, cfg))
                continue
            if _is_a_verb(raw, text):
                out.extend(_month_and_weeks(raw.start, raw.end, text, cfg))
                continue
            # "March week 2 last year", as "week 2 of March last year" is.
            then = raws[i + 1] if i + 1 < len(raws) else None
            year = _year_from_now(then.spec) if then is not None else None
            if (
                then is not None
                and year is not None
                and raw.spec.year is None
                and _BLANKS.match(text[raw.end : then.start])
            ):
                raw = _Raw(raw.rule, _in_a_year(raw.spec, *year), raw.start, then.end)
                done = i + 2
            month = raw.spec
        elif (
            month is not None
            and raw.rule == "week_number"
            and "\n" not in gap
            and _THE_NEXT_WEEK.search(gap)
            and not _then_a_year(raws, i, text)
            and (week := _A_PLAIN_WEEK.fullmatch(text, raw.start, raw.end)) is not None
        ):
            spec = month.with_(sub_period=(int(week.group(1)), 1, Grain.WEEK))
            out.append(_Raw("month_then_weeks", spec, raw.start, raw.end))
            continue
        else:
            month = None
        out.append(raw)
    return out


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
            or (not text[raw.start].isupper() and word in _ALSO_WORDS)
            or _looks_like_a_person(text, raw.start, raw.end)
        ):
            continue
        found.add(far)
    return kept | found
