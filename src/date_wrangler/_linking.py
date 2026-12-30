"""Linking adjacent dates -- spans, lists, comparisons -- and attaching the modifiers and
counts written around a date.
"""

from __future__ import annotations

import re
from calendar import monthrange
from collections.abc import Callable, Iterator, Sequence

from ._connectors import (
    _ARTICLE,
    _BETWEEN_LEAD,
    _COMPARISON_GAP,
    _COMPARISON_LEAD,
    _COUNT_ON,
    _COUNT_ON_HINT,
    _DURATION_FROM,
    _END_OF,
    _FROM_FORWARD,
    _FROM_PREFIX,
    _LED_LINK,
    _LIST_LINK,
    _MOD_PREFIXES,
    _MOD_SUFFIXES,
    _OPERATOR_MOD,
    _PLUS_COUNT,
    _PLUS_STARTS,
    _SLASH_LINK,
    _STRONG_LINK,
    _WEAK_LINK,
    _a_day_from_today,
    _names_a_day,
    _operator_before,
    _prefix_mod,
    _Raw,
)
from ._rule_parts import _pivot_year
from .config import WranglerConfig
from .spec import Kind, Part, Spec
from .types import Basis, Grain, Mod
from .vocab import (
    MONTH_NAMES,
    UNIT_SCALE,
    UNIT_WORDS,
    alt,
    word_to_int,
)

# ---------------------------------------------------------------------------
# Linking adjacent matches
# ---------------------------------------------------------------------------


def _link_kinds(raws: list[_Raw], text: str) -> list[str | None]:
    """Classify the gap between each adjacent pair: range, list, comparison or nothing."""
    links: list[str | None] = []
    for a, b in zip(raws, raws[1:], strict=False):
        gap = text[a.end : b.start]
        # A plain "to" or "and" first: most gaps are one, and neither can be a comparison,
        # a slash or a list, so the longer patterns need not be tried.
        strong = _STRONG_LINK.match(gap) is not None
        weak = not strong and _WEAK_LINK.match(gap) is not None
        if strong and _is_a_bullet(text, a, b):
            links.append(None)
        elif a.rule == b.rule == "split_year" and gap.strip() in ("-", "/"):
            links.append("range")  # "2024-25" on a calendar basis: 2024 to 2025
        elif strong or weak:
            lead = _lead(text, a.start)
            if _COMPARISON_LEAD.search(lead) and (weak or _BARE_TO.match(gap)):
                # Only "to" and "and" can carry a comparison: a dash or "through" after
                # "compare" is still a span. Settled with the rest of the run below.
                links.append("to?" if strong else "and?")
            elif weak and not _BETWEEN_LEAD.search(lead[-24:]):
                # "and" lists periods; only "between ... and" makes a span. "Q1 and Q3" is
                # two quarters -- one range for both would hold Q2, which nobody named.
                links.append("and")
            else:
                links.append("range")
        elif _COMPARISON_GAP.match(gap):
            links.append("compare")
        elif _SLASH_LINK.match(gap):
            # Two dated days either side of a slash are an ISO 8601 interval.
            links.append("range" if _is_dated_day(a.spec) and _is_dated_day(b.spec) else "list")
        elif _LIST_LINK.match(gap):
            links.append("list")
        elif _LED_LINK.match(gap) and _COMPARISON_LEAD.search(_lead(text, a.start)):
            links.append("compare")
        else:
            links.append(None)
    return _settle_led_links(links)


#: A dash that opens a line, "March 2027" and then "- week 1: design".
_DASH_OPENS_A_LINE = re.compile(r"[^\S\n]*\n\s*[-\u2013\u2014][ \t]+")
_A_BLANK_LINE = re.compile(r"\n[ \t]*\n")
_OPENS_WITH_A_BULLET = re.compile(r"[ \t]*[-*\u2022\u2013\u2014][ \t]")
_MORE_ON_THE_LINE = re.compile(r"[ \t]*(?:[.,;:)][ \t]*)?[^\s.,;:)]")
_A_NOTE_ON_IT = re.compile(r"[ \t]*(?::|[-\u2013\u2014][ \t])")


def _is_a_week(spec: Spec) -> bool:
    """A week of a year, or of a month."""
    in_a_period = spec.sub_period is not None and spec.sub_period[2] is Grain.WEEK
    return in_a_period or spec.kind in (Kind.ISO_WEEK, Kind.NUMBERED_WEEK)


def _is_a_bullet(text: str, a: _Raw, b: _Raw) -> bool:
    """Whether the dash between two dates opens an item of a list, rather than joining them.

    A span may be broken before its dash -- "1 March 2027\\n- 5 March 2027 only" is one --
    so something must show a list: a blank line, a note on the date, "- 5 March: party",
    another bullet on the line before or after, or a day or a week under a whole month.
    REGRESSION: "March 2027\\n- week 1: design" ran from
    March 2027 to January 2028.
    """
    gap = text[a.end : b.start]
    if "\n" not in gap or not _DASH_OPENS_A_LINE.fullmatch(gap):
        return False
    if _FROM_PREFIX.search(text[max(0, a.start - 12) : a.start]) is not None:
        return False
    line = text.rfind("\n", 0, a.start) + 1
    after = text.find("\n", b.end)
    return (
        _A_BLANK_LINE.search(gap) is not None
        or _A_NOTE_ON_IT.match(text, b.end) is not None
        or (_is_a_week(b.spec) and not _is_a_week(a.spec))
        or (
            a.spec.kind in _DAYLESS
            and b.spec.kind not in _DAYLESS
            and _MORE_ON_THE_LINE.match(text, b.end) is not None
        )
        or _OPENS_WITH_A_BULLET.match(text, line) is not None
        or (after >= 0 and _OPENS_WITH_A_BULLET.match(text, after + 1) is not None)
    )


#: A bare "to" between two periods, which after "compare" may be the comparison itself.
_BARE_TO = re.compile(r"^\s*to\s*$", re.IGNORECASE)


def _settle_led_links(links: list[str | None]) -> list[str | None]:
    """After "compare", which "to" or "and" compares, run by run.

    Whichever word says it most plainly does: "with", "vs" or "against" over "and", and
    "and" over "to"; the weaker words are then the spans or lists they are elsewhere. So
    "compare 2023 to 2024" compares, and in "compare Jan to Mar 2024 with Apr to Jun 2024"
    each "to" is a span. REGRESSION: every "to", dash and "through" after "compare"
    compared, and "compare Jan-Mar 2024 with Jan-Mar 2025" fell apart into four dates.
    """
    if "to?" not in links and "and?" not in links:
        return links
    out = list(links)
    for lo, hi in _runs(links, lambda k: k is not None):
        run = links[lo:hi]
        if "compare" in run:
            settled = {"to?": "range", "and?": "and"}
        elif "and?" in run:
            settled = {"to?": "range", "and?": "compare"}
        else:
            settled = {"to?": "compare"}
        for k in range(lo, hi):
            out[k] = settled.get(out[k] or "", out[k])
    return out


def _lead(text: str, start: int) -> str:
    """The words before a period that may say a comparison is coming."""
    lead = text[max(0, start - 40) : start]
    opened = lead.rfind("(")
    if opened > lead.rfind(")"):
        # Inside brackets, a "compare" outside them does not reach in: in "compare Q1 2024
        # (January 2024 to March 2024) to Q1 2025" the bracket is one span.
        lead = lead[opened + 1 :]
    return lead


def _demote_lists(links: list[str | None]) -> list[str | None]:
    """A comma anywhere in a run makes every "and" in it a list too.

    "Q1, Q2 and Q3" is three quarters. A span stays a span: "2015 to 2016, 2016 to 2017"
    is two spans. REGRESSION: the comma turned each "to" into a list as well, and the
    answer was six separate years.
    """
    out = list(links)
    i = 0
    while i < len(out):
        if out[i] is None:
            i += 1
            continue
        j = i
        while j < len(out) and out[j] is not None:
            j += 1
        run = out[i:j]
        if "list" in run:
            for k in range(i, j):
                if out[k] == "and":
                    out[k] = "list"
        i = j
    return out


#: A month and two bare digits: "Mar 24" -- the 24th, or March 2024.
_MONTH_TWO_DIGITS = re.compile(rf"(?:{alt(MONTH_NAMES)})\.?\s+(\d{{2}})", re.IGNORECASE)
#: Periods written with no day of their own: a month, a quarter, a half, a year.
_DAYLESS = frozenset({Kind.ABS_MONTH, Kind.ABS_QUARTER, Kind.ABS_HALF, Kind.ABS_YEAR})


def _month_years_at_the_end(
    raws: list[_Raw], links: list[str | None], text: str, cfg: WranglerConfig
) -> None:
    """Two digits after the last month of a span or list of months are its year: "Jan-Mar
    24", "Jan to Mar 24", "Jan, Feb and Mar 24" are of 2024, as "Jan-Mar 2024" is.

    On its own "Mar 24" stays what month_number says, the 24th by default. Beside a period
    with no day, a span from a whole month to the 24th of another is nobody's, and a year
    written once at the end is how a span of months is written. REGRESSION: "Jan-Mar 24"
    ran from January to 24 March of this year.

    Not where the partner has a day -- "Jan 15 - Mar 24", "15 Jan - Mar 24" -- nor a month
    written first, "Mar 24 to June", nor the month's last day: "Jan-Mar 31" ends where March
    does, and 2031 was never meant.
    """
    for i, link in enumerate(links):
        if link is None or raws[i + 1].rule != "month_day_year":
            continue
        raw, before = raws[i + 1], raws[i]
        last = i + 1 == len(links) or links[i + 1] in (None, "compare")
        if link is None or (link != "range" and not last):
            continue  # inside a list: its year is written once, at the end
        spec = raw.spec
        if (
            raw.rule != "month_day_year" or spec.kind is not Kind.ABS_DAY
            or spec.year is not None or spec.year_offset is not None or spec.month is None
            or before.spec.kind not in _DAYLESS or before.spec.day_span is not None
            or before.spec.day_of_period is not None
        ):
            continue
        m = _MONTH_TWO_DIGITS.fullmatch(text[raw.start : raw.end])
        if m is None or _ends_the_month(spec.month, int(m.group(1))):
            continue
        raw.spec = spec.with_(kind=Kind.ABS_MONTH, day=None, year=_pivot_year(m.group(1), cfg))


def _ends_the_month(month: int, day: int) -> bool:
    """Whether ``day`` is the month's last, in some year: the 28th or 29th of February."""
    return day >= (28 if month == 2 else monthrange(2001, month)[1])


def _propagate_year(raws: list[_Raw], links: list[str | None], text: str) -> None:
    """Share one stated year across a list, or across a comparison.

    "Jan, Feb, Mar 2024" is three months of the same year, and comparing "Q1 versus
    Q2 2024" across two different years defeats the point. The year's basis travels with
    it: in "Q1, Q2 and Q3 of FY25" all three are fiscal quarters, not just the last.

    A list may hold spans of its own -- "Jan to Mar and Jul to Sep 2024" -- so the year
    reaches every period in it, spans included.

    Each side of a comparison shares its own year first, and only a side with none left
    takes one from across it. REGRESSION: "Q1 and Q3 2024 vs 2023" gave Q1 the 2023 on the
    far side of the "vs", when 2024 was written beside it.

    A span that states a year keeps it, for its start as well as its end: REGRESSION --
    in "Jan-Mar 2024 vs Jan-Mar 2025" and "Q1-Q3 2024 vs Q1-Q3 2025" the first span's start
    took the 2025, and the span fell apart into two dates.
    """
    _years_from_the_one_named(raws, links, text)
    if "and" not in links and "list" not in links and "compare" not in links:
        return
    written = [names_a_year(raw.spec) for raw in raws]
    _share_a_year_from_now(raws, links, text)
    links = _pairs_apart(raws, links)
    own = _spans_with_a_year(raws, links)
    for lo, hi in _runs(links, lambda k: k is not None and k != "compare"):
        if any(k in ("and", "list") for k in links[lo:hi]):
            _share_year(raws[lo : hi + 1], links[lo:hi], own, text)
    for lo, hi in _runs(links, lambda k: k is not None):
        if "compare" in links[lo:hi]:
            alike = _alike_but_for_the_year(raws, links, lo, hi)
            _share_year(raws[lo : hi + 1], links[lo:hi], own | alike, text)
    _over_the_turn_of_the_year(raws, links, text, written)


def _over_the_turn_of_the_year(
    raws: list[_Raw], links: Sequence[str | None], text: str, written: list[bool]
) -> None:
    """Where a list goes from a December straight to a January, or from a fourth quarter to a
    first, put the two in two years: "December and January 2027" is December 2026, and
    "December 2026 and January" January 2027. With each goes what runs up to it or on from it in
    order: "Oct, Dec and Jan 2027", "24, 25 December and 1 January 2027", "Oct to Dec 2026 and
    Jan to Mar".

    Not over a "vs", which may set two ends of one year against each other, nor where both have
    their year ``written``, nor in "Q4 and Q1 this year", which says that both are. A fiscal
    year's December and January follow each other as they stand. REGRESSION: "December and
    January 2027" was December 2027, after the January, and "December 2026 and January" the
    January before it.
    """
    joined = [
        link == "range" or _is_listed(raws, links, text, k) for k, link in enumerate(links)
    ]
    places = [_place_in_year(raw.spec) for raw in raws]
    turns = [
        k for k, link in enumerate(links)
        if joined[k] and link != "range" and (places[k], places[k + 1]) in _YEAR_TURNS
    ]  # fmt: skip
    if not turns:
        return
    # Whether a period with its year is written further on in the list, or before: not a year
    # by itself, which is all the list's, "In 2027, December and January were slow".
    later = [False] * len(raws)
    for k in range(len(links) - 1, -1, -1):
        later[k] = joined[k] and (places[k + 1] is not None if written[k + 1] else later[k + 1])
    earlier = [written[k] and places[k] is not None for k in range(len(raws))]
    for k in range(1, len(raws)):
        earlier[k] = earlier[k] or (not written[k] and joined[k - 1] and earlier[k - 1])

    def carry(at: int, step: int, year: Spec) -> None:
        """Give ``year`` to the period at ``at`` and those that run on from it."""
        while not written[at]:
            if names_a_year(raws[at].spec):
                raws[at].spec = raws[at].spec.with_(year=year.year, year_offset=year.year_offset)
            elif not (at < len(links) and links[at] == "range"):
                return
            link = min(at, at + step)
            if not 0 <= link < len(links) or not joined[link]:
                return
            first, second = places[link], places[link + 1]
            if first is None or second is None or first[0] != second[0]:
                return
            if second[1] < first[1]:
                return
            at += step

    for k in reversed(turns):
        if later[k] and not written[k]:
            # A span's year stands at its end, "Jan to Mar 2027", until its two ends are read.
            said = k + 1
            while not names_a_year(raws[said].spec) and links[said : said + 1] == ["range"]:
                said += 1
            if names_another_year(raws[said].spec):
                carry(k, -1, _years_on(raws[said].spec, -1))
    for k in turns:
        if earlier[k] and not later[k] and names_another_year(raws[k].spec):
            carry(k + 1, 1, _years_on(raws[k].spec, 1))


#: Where one year's list goes on into the next: from the last month or quarter to the first.
_YEAR_TURNS = ((("month", 12), ("month", 1)), (("quarter", 4), ("quarter", 1)))


def _place_in_year(spec: Spec) -> tuple[str, int] | None:
    if spec.kind in (Kind.ABS_MONTH, Kind.ABS_DAY) and spec.basis is not Basis.FISCAL:
        return None if spec.month is None else ("month", spec.month)
    if spec.kind is Kind.ABS_QUARTER and spec.index is not None:
        return "quarter", spec.index
    return None


def _years_on(spec: Spec, years: int) -> Spec:
    if spec.year is not None:
        return spec.with_(year=spec.year + years)
    return spec.with_(year_offset=(spec.year_offset or 0) + years)


def _is_listed(raws: list[_Raw], links: Sequence[str | None], text: str, k: int) -> bool:
    """Whether what follows ``raws[k]`` is the next of a list: after a comma or "and", even
    in "compare Q1 and Q2 last year"."""
    return links[k] in ("and", "list") or (
        links[k] == "compare"
        and _WEAK_LINK.match(text[raws[k].end : raws[k + 1].start]) is not None
    )


def names_a_year(spec: Spec) -> bool:
    """Whether ``spec`` says which year it is in: "Q1 2024", or "Q1 last year"."""
    return spec.year is not None or spec.year_offset is not None


def names_another_year(spec: Spec) -> bool:
    """The same, but for "this year", which says no more than leaving the year out does."""
    return spec.year is not None or bool(spec.year_offset)


#: A year that counts from the one named beside it, where "last year" counts from today.
_FROM_THE_ONE_NAMED = re.compile(
    r"\b(?:previous|prior|preceding|following)\s+(?:\w+\s+)?(?:year|[fc]\.?y)\b", re.IGNORECASE
)


def _years_from_the_one_named(
    raws: list[_Raw], links: list[str | None], text: str
) -> None:
    """Count "the previous year" from the year written beside it: "Q1 2024 vs Q1 the previous
    year" is 2024 and 2023, and "Q1 2024 vs previous year's Q1" too. "Q1 last year" is last
    year's beside any other. REGRESSION: "Q1 last year vs Q1 2024" was 2023 and 2024."""
    if not any(r.spec.year_offset for r in raws):
        return
    for lo, hi in _runs(links, lambda k: k is not None):
        run = raws[lo : hi + 1]
        # The year written before it, or else the first after.
        named = next((r.spec for r in run if r.spec.year is not None), None)
        if named is None:
            continue
        for r in run:
            spec = r.spec
            if spec.year is not None:
                named = spec
            elif (
                spec.year_offset and not spec.is_relative
                and _FROM_THE_ONE_NAMED.search(text[r.start : r.end])
            ):
                basis = spec.basis if spec.basis is not None else named.basis
                r.spec = spec.with_(year=named.year, basis=basis)


def _share_a_year_from_now(raws: list[_Raw], links: list[str | None], text: str) -> None:
    """Share a year counted from this one across the list it ends: "January and March last
    year" is two months of last year, as "January and March 2024" is of 2024. And across the
    list it opens: "last year's Q1 and Q3".

    REGRESSION: only the period beside it took it, and the rest were this year's.

    Only that way round, where a written year goes both: "December last year and January" is
    this January. Nor over a "vs", which as often sets this year against last -- "Q2 vs Q1
    last year" -- though "compare Q1 and Q2 last year" is a list. Nor to a list that names the
    same period twice, which is this year's and last year's: "Q1 and Q1 last year".
    """
    given = [(i, r) for i, r in enumerate(raws) if r.spec.year_offset is not None]
    for i, source in given:
        if source.spec.is_relative:
            continue
        step = 1 if source.rule == "year_first" else -1
        taking: list[_Raw] = []
        k = i
        while 0 <= k + step < len(raws):
            link = min(k, k + step)
            if links[link] != "range" and not _is_listed(raws, links, text, link):
                break
            k += step
            member = raws[k].spec
            if member.is_relative or names_a_year(member):
                break
            # The start of a span takes its year from its end, in the range step.
            opens = k < len(links) and links[k] == "range"
            if not opens and not (step == 1 and links[link] == "range" and link == i):
                taking.append(raws[k])
        bare = _yearless([source])
        if any(_yearless([r]) == bare for r in taking):
            continue
        for r in taking:
            basis = r.spec.basis if r.spec.basis is not None else source.spec.basis
            # With the year it counts from, where that is written: "the previous year".
            r.spec = r.spec.with_(
                year=source.spec.year, year_offset=source.spec.year_offset, basis=basis
            )


def _iso_weeks_together(raws: list[_Raw], links: list[str | None]) -> None:
    """Number every week of a span, list or comparison the ISO way where one of them says
    ISO: in "2026-W10 to W12" so is W12. (Under ``week_numbering`` ISO they all are.)"""
    if not any(r.spec.kind is Kind.NUMBERED_WEEK for r in raws):
        return
    for lo, hi in _runs(links, lambda k: k is not None):
        run = raws[lo : hi + 1]
        if any(r.spec.kind is Kind.ISO_WEEK for r in run):
            for r in run:
                if r.spec.kind is Kind.NUMBERED_WEEK:
                    r.spec = r.spec.with_(kind=Kind.ISO_WEEK)


def _pairs_apart(raws: list[_Raw], links: list[str | None]) -> list[str | None]:
    """``links`` with the "and" between two comparisons taken out: "Q1 vs Q1 2024 and Q2 vs
    Q2 2024" compares each quarter with its own twin. REGRESSION: the "and" made one side of
    "Q1 2024 and Q2", so every quarter was 2024's, compared with itself."""
    compared: list[tuple[int, int]] = []  # the first and last match of each
    for k, link in enumerate(links):
        if link != "compare":
            continue
        lo, hi = k, k + 1
        while lo > 0 and links[lo - 1] == "range":
            lo -= 1
        while hi < len(links) and links[hi] == "range":
            hi += 1
        if _twins(raws[lo : k + 1], raws[k + 1 : hi + 1]):
            compared.append((lo, hi))
    out = list(links)
    for (_, end), (start, _) in zip(compared, compared[1:], strict=False):
        if start == end + 1 and links[end] in ("and", "list"):
            out[end] = None
    return out


def _twins(a: list[_Raw], b: list[_Raw]) -> bool:
    """Whether two periods are the same but for the year, which only one of them has."""
    dated = [any(r.spec.year is not None for r in period) for period in (a, b)]
    return dated[0] != dated[1] and _yearless(a) == _yearless(b)


def _yearless(period: list[_Raw]) -> list[Spec]:
    return [r.spec.with_(year=None, year_offset=None, basis=None) for r in period]


def _alike_but_for_the_year(
    raws: list[_Raw], links: list[str | None], lo: int, hi: int
) -> set[int]:
    """The matches, by identity, of each side with no year that names a period another side
    does but for the year: "Q1 vs Q1 2024", "Q1 and Q2 vs Q1 2024". Given the 2024 it would
    be compared with itself, so it stays the one in progress, on the other's basis: "Q1 vs
    Q1 FY25" is two fiscal quarters. REGRESSION: both sides were 2024."""
    # Each side a list of periods, and each period the matches of a span, or one.
    sides: list[list[list[_Raw]]] = [[[raws[lo]]]]
    for k in range(lo, hi):
        if links[k] == "range":
            sides[-1][-1].append(raws[k + 1])
        elif links[k] == "compare":
            sides.append([[raws[k + 1]]])
        else:
            sides[-1].append([raws[k + 1]])
    # The first period with a year of each name, looked up rather than compared pair by pair:
    # "over 3 days ago over 3 days ago ..." is a comparison of thousands.
    dated: dict[tuple[Spec, ...], tuple[int, list[_Raw]]] = {}
    for period in (period for side in sides for period in side):
        if any(r.spec.year is not None for r in period):
            dated.setdefault(tuple(_yearless(period)), (len(dated), period))
    alike: set[int] = set()
    if not dated:
        return alike
    for side in sides:
        members = [r for period in side for r in period]
        if any(r.spec.year is not None for r in members):
            continue
        found = [dated[key] for key in (tuple(_yearless(p)) for p in side) if key in dated]
        if not found:
            continue
        twin = min(found, key=lambda first: first[0])[1]
        alike.update(id(r) for r in members)
        basis = next((r.spec.basis for r in twin if r.spec.basis is not None), None)
        for r in members:
            # A month or a day is the same on either basis.
            if r.spec.basis is None and r.spec.kind in (Kind.ABS_QUARTER, Kind.ABS_HALF):
                r.spec = r.spec.with_(basis=basis)
    return alike


def _spans_with_a_year(raws: list[_Raw], links: list[str | None]) -> set[int]:
    """The matches of every span that states a year -- "Jan-Mar 2024" -- by identity. The
    range step gives the start that year; a list or comparison around it must not.

    And of every to-date with an end: "YTD to March vs 2024" is this year's against 2024,
    as "YTD March vs 2024" is. REGRESSION: it was 2024's, compared with its own year."""
    own: set[int] = set()
    if "range" not in links:
        return own
    for lo, hi in _runs(links, lambda k: k == "range"):
        span = raws[lo : hi + 1]
        to_date = span[0].spec.kind is Kind.TO_DATE
        if to_date or any(names_a_year(r.spec) for r in span):
            own.update(id(r) for r in span)
    return own


def _runs(
    links: list[str | None], linked: Callable[[str | None], bool]
) -> Iterator[tuple[int, int]]:
    """Each maximal run of links passing ``linked``, as ``(first, past_last)`` link indices;
    the run joins the matches ``first`` to ``past_last`` inclusive."""
    i = 0
    while i < len(links):
        if not linked(links[i]):
            i += 1
            continue
        j = i
        while j < len(links) and linked(links[j]):
            j += 1
        yield i, j
        i = j


#: A period with its year first: "2024 Q1", "FY24 June".
_YEAR_FIRST = re.compile(r"(?:(?:19|20)\d{2}|[fc]\.?y\.?\s*'?\d{2,4})\b(?![-/.]\d)", re.IGNORECASE)


def _share_year(
    members: list[_Raw], links: list[str | None], own: set[int], text: str
) -> None:
    """Give each of ``members`` with no year the next one stated after it, or else the last
    before it, and its basis -- but not a span's start whose span states a year of its own
    (``own``). REGRESSION: each took the last stated of all, and "Nov and Dec 2026 and Jan
    2027" had a November of 2027.

    A span with none takes it at its end only, as if written there: the range step then
    gives it to the start, and moves the start back a year if the span would run
    backwards. "Dec to Feb and Jul 2024" is December 2023 to February 2024, as "Dec to Feb
    2024" is. REGRESSION: every month of the span took the year, as written, and the range
    step will not move a written year, so it refused the span and gave two months.
    """
    stated = [r.spec for r in members if r.spec.year is not None]
    if not stated:
        return
    # Where years are written first, "2024 Q1, Q2, 2025 Q1, Q2", the one before is its own.
    led: list[Spec | None] = []
    for r in members:
        if r.spec.year is None:
            led.append(led[-1] if led else None)
        else:
            led.append(r.spec if _YEAR_FIRST.match(text, r.start) else None)
    source, first = stated[-1], False
    for i in range(len(members) - 1, -1, -1):
        r = members[i]
        if r.spec.year is not None:
            source, first = r.spec, led[i] is not None
            continue
        if i < len(links) and links[i] == "range":
            continue
        if not names_a_year(r.spec) and not r.spec.is_relative and id(r) not in own:
            given = led[i] if first and led[i] is not None else source
            assert given is not None
            basis = r.spec.basis if r.spec.basis is not None else given.basis
            r.spec = r.spec.with_(year=given.year, basis=basis)


def _unify(a: Spec, b: Spec, *, year_first: bool = False) -> tuple[Spec, Spec]:
    """Make both endpoints agree on year and basis before resolving.

    Otherwise "Q1 to Q2 of 2024" resolves one end fiscally, the other on the calendar.

    A month or day with a plain year of its own keeps the calendar: "March 2024" is March
    2024, and joining it to "FY24" must not turn it into the March of fiscal 2024.

    A year counted from this one reaches back from the end -- "Q1 to Q3 last year" -- and on
    from the start only where it is written first, ``year_first``: "last year's Q1 to Q3".
    "March last year to May" may well run to this May. REGRESSION: "Q1 to Q3 last year" was
    this year's.
    """
    a_dated, b_dated = _is_dated_month(a), _is_dated_month(b)
    if not a.is_relative and not b.is_relative:
        if b.year is not None and not names_a_year(a):
            a = a.with_(year=b.year)
        elif a.year is not None and not names_a_year(b):
            b = b.with_(year=a.year)
        if b.year_offset is not None and not names_a_year(a):
            a = a.with_(year_offset=b.year_offset)
        elif year_first and not names_a_year(b):
            b = b.with_(year_offset=a.year_offset)
    basis = a.basis if a.basis is not None else b.basis
    if basis is not None:
        if a.basis is None and not a_dated:
            a = a.with_(basis=basis)
        if b.basis is None and not b_dated:
            b = b.with_(basis=basis)
    return a, b


def _is_dated_month(spec: Spec) -> bool:
    """A month or day that names its own year: a calendar fact, whatever it is joined to."""
    return spec.kind in (Kind.ABS_MONTH, Kind.ABS_DAY) and spec.year is not None


def _is_dated_day(spec: Spec) -> bool:
    return spec.kind is Kind.ABS_DAY and spec.year is not None


# ---------------------------------------------------------------------------
# Modifiers
# ---------------------------------------------------------------------------


#: Enough for "one hundred and seventy-seven business days following".
_COUNT_REACH = 64


def _counted_on(raw: _Raw, text: str, floor: int) -> _Raw | None:
    """The date moved by a count written around it: "two weeks from 1 April", "1 April +
    2 weeks", "15 March minus 3 days". None when there is no such count."""
    spec = raw.spec
    if spec.shift is not None or spec.mod is not None:
        return None
    if spec.is_relative and not _a_day_from_today(spec):
        return None
    window = max(floor, raw.start - _COUNT_REACH)
    # The patterns only where they could match: most dates have neither.
    tail = text[raw.end : raw.end + _COUNT_REACH]
    after = _PLUS_COUNT.match(tail) if tail.lstrip()[:1] in _PLUS_STARTS else None
    if after is not None:
        sign, count_word, unit_word = after.groups()
        start, end = raw.start, raw.end + after.end()
    else:
        # Counted on from a single day only: "two weeks from 1 April" is the 15th, but "a
        # year from March" may as well be the twelve months starting in March, and is
        # left flagged as unread rather than guessed.
        head = text[window : raw.start]
        before = (
            _COUNT_ON.search(head)
            if _names_a_day(spec) and _COUNT_ON_HINT.search(head) is not None
            else None
        )
        if before is None:
            return None
        sign, (count_word, unit_word) = "plus", before.groups()
        start, end = window + before.start(), raw.end
    count = 1 if count_word.lower() in ("a", "an") else word_to_int(count_word)
    if count is None:
        return None
    # A unit that is not one is a business day's: the patterns take nothing else.
    name = UNIT_WORDS.get(unit_word.lower())
    if name is None and not _names_a_day(spec):
        return None  # "March 2024 + 3 business days": from which day of it?
    n = count * UNIT_SCALE.get(unit_word.lower(), 1) * (-1 if sign.lower() == "minus" else 1)
    unit = Grain.DAY if name is None else Grain[name]
    moved = spec.with_(shift=(n, unit), business=name is None)
    return _Raw(raw.rule, moved, start, end)


def _apply_modifier(raw: _Raw, text: str, floor: int = 0) -> _Raw:
    """Attach a leading or trailing modifier, extending the span over it.

    ``floor`` is where the previous match ended. A prefix may not reach back past it, or
    two matches end up claiming the same words: in "0 MONTH BEFORE 1Q" the "before"
    belongs to the count on its left, and 1Q must not swallow it as a modifier.
    """
    moved = _counted_on(raw, text, floor)
    if moved is not None:
        return moved
    after = text[raw.end : raw.end + 24]
    for pattern, mod in _MOD_SUFFIXES if after else ():
        m = pattern.match(after) if mod is not None else None
        if m is not None:
            return _Raw(raw.rule, raw.spec.with_(mod=mod), raw.start, raw.end + m.end())
    window = max(floor, raw.start - 28)
    before = text[window : raw.start]
    # Past a "the": "since the last quarter" is open-ended. REGRESSION: the article hid the
    # prefix, and the answer was the closed quarter at full confidence.
    article = _ARTICLE.search(before) if "the" in before.lower() else None
    if article is not None:
        before = before[: article.start()]
    operator = _operator_before(before)
    if operator is not None and not raw.spec.through_today:
        spec = raw.spec.with_(mod=_OPERATOR_MOD[operator.group(1)])
        return _Raw(raw.rule, spec, window + operator.start(1), raw.end)
    m = _prefix_mod(before)
    if m is not None and m.lastgroup is not None:
        mod = _MOD_PREFIXES[int(m.lastgroup[1:])][1]
        # "since 1 June 2018 till date" says where it ends: today.
        if not (mod is Mod.SINCE and raw.spec.through_today):
            # "since" alone points to the past; "from", "starting", "on or after" may not.
            since = mod is Mod.SINCE and m.group().lower().lstrip().startswith("since")
            spec = raw.spec.with_(mod=mod, since=since)
            # "before / by / until the end of March" means by the close of March. Read
            # literally it was "before the last third of March", which ended on the 20th.
            if (
                mod in (Mod.BEFORE, Mod.UNTIL)
                and spec.part is Part.LATE
                and _END_OF.match(text[raw.start : raw.end])
            ):
                spec = spec.with_(part=None, mod=Mod.UNTIL)
            return _Raw(raw.rule, spec, window + m.start(), raw.end)
    # "from 15 March" runs onwards -- unless it says where it stops. REGRESSION: "from
    # 01/06/2018 till date" was open-ended, its end dropped, where "from 2012 to date" and
    # "01/06/2018 till date" both ended today.
    m = _FROM_PREFIX.search(before)
    on = _FROM_FORWARD.match(after) if m else None
    if m and on and raw.spec.mod is None and not raw.spec.through_today:
        spec = raw.spec.with_(mod=Mod.SINCE)
        return _Raw(raw.rule, spec, window + m.start(), raw.end + on.end())
    if (
        m
        and _names_a_day(raw.spec)
        and raw.spec.mod is None
        and not raw.spec.through_today
        and not _DURATION_FROM.search(before)
    ):
        return _Raw(raw.rule, raw.spec.with_(mod=Mod.SINCE), window + m.start(), raw.end)
    return raw
