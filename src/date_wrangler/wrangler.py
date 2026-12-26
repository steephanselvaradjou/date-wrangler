"""Finding dates in text.

    prefilter -> normalise -> scan -> link -> merge ranges -> modifiers -> resolve

Ranges are assembled after scanning rather than during it, by looking at the gap between
two matches. That keeps the scanning pattern small, makes a new connector a one-line
addition, and lets an explicit year on one endpoint reach the other before either is
resolved.
"""

from __future__ import annotations

import re
from collections.abc import Callable, Iterator
from datetime import date, datetime, tzinfo
from typing import Any

# A name imported "as" itself is kept importable from here, as it was before this
# module was split: the tests and the package's other modules import it from here.
from ._connectors import _WEAK_RULES, Diagnostic, _looks_like_a_person, _Raw as _Raw
from ._linking import _demote_lists, _link_kinds, _month_years_at_the_end, _propagate_year
from ._pipeline import (
    _JOINED_BY,
    YEAR_GUESSED,
    _anchors,
    _diagnostics_to_original,
    _flag_unread_qualifiers,
    _is_same_period,
    _merge,
    _number_groups,
    _periods_moved_back,
    _short_years_back,
    _single,
    _take_article,
    _to_dates_with_an_end,
)
from ._prefilter import (
    _ORDER as _ORDER,
    _might_hold_a_date,
    _next_rule as _next_rule,
    _scan_pattern,
    _scanner,
)
from ._qualifiers import (
    counts_from_something_unread,
    is_a_part_number,
    is_someones_age,
    years_from_what_is_beside,
)
from ._scanning import (
    _MAX_CONFIGS as _MAX_CONFIGS,
    _MAX_READINGS as _MAX_READINGS,
    _READINGS as _READINGS,
    _join_one_date,
    _ordinal_lists,
    _passes_strictness,
    _read_match as _read_match,
    _scan,
)
from .config import DEFAULT_CONFIG, WranglerConfig
from .normalize import normalize
from .types import DateMatch, DateRange

__all__ = ["parse", "parse_one", "substitute", "diagnose", "Diagnostic", "YEAR_GUESSED"]


#: The scanners by name, as the tests hold them to the rules: compiled when asked for.
_SCANNER_NAMES = {
    "_SCANNER": (False, False),
    "_SCANNER_CS": (True, False),
    "_HOP_SCANNER": (False, True),
    "_HOP_SCANNER_CS": (True, True),
}


def __getattr__(name: str) -> Any:
    if name in _SCANNER_NAMES:
        cased, hop = _SCANNER_NAMES[name]
        return _scanner(cased=cased, hop=hop)
    if name == "_SCAN_PATTERN":
        return _scan_pattern()
    raise AttributeError(f"module {__name__!r} has no attribute {name!r}")


# ---------------------------------------------------------------------------
# Public API
# ---------------------------------------------------------------------------


def _resolve_today(today: date | datetime | None, tz: tzinfo | None) -> date:
    """Work out which day "today" is.

    Every relative phrase is measured from one day, so getting it wrong is wrong
    everywhere at once -- a UTC server answering a reader in Asia/Kolkata just after local
    midnight is still on yesterday, and "this month" quietly returns last month.

    Three ways to say it, least to most left to chance: an explicit ``today``, a ``tz``
    (the date *there*), or neither (this machine's local date). A ``datetime`` works
    wherever a ``date`` does, and with ``tz`` it converts first.
    """
    if today is None:
        # datetime.now(None) is the naive local clock.
        return datetime.now(tz).date()
    # datetime subclasses date, so test it first.
    if isinstance(today, datetime):
        if tz is not None:
            if today.tzinfo is None:
                raise ValueError(
                    "cannot convert a naive datetime to tz; attach a tzinfo to `today` "
                    "or pass a plain date"
                )
            today = today.astimezone(tz)
        return today.date()
    if isinstance(today, date):
        return today
    raise TypeError(f"today must be a date, datetime or None, got {type(today).__name__}")


def parse(
    text: str,
    *,
    today: date | datetime | None = None,
    tz: tzinfo | None = None,
    config: WranglerConfig | None = DEFAULT_CONFIG,
    diagnostics: list[Diagnostic] | None = None,
) -> list[DateMatch]:
    """Find every date expression in ``text``.

    Spans index ``text`` as given, so you can highlight or replace without searching
    again. Pass a list as ``diagnostics`` to collect fragments that looked like dates but
    would not resolve -- that is what tells "nothing there" from "could not read it".
    """
    if not isinstance(text, str):
        raise TypeError(f"text must be a str, got {type(text).__name__}")
    if config is None:
        config = DEFAULT_CONFIG
    elif not isinstance(config, WranglerConfig):
        # Checked here, not deep inside a rule as "'dict' object has no attribute".
        raise TypeError(f"config must be a WranglerConfig, got {type(config).__name__}")
    if not text or not _might_hold_a_date(text):
        return []

    day = _resolve_today(today, tz)
    norm = normalize(text)
    body = norm.text

    mark = len(diagnostics) if diagnostics is not None else 0
    raws = _join_one_date(
        _ordinal_lists(_scan(body, config, diagnostics), body, config), body, config
    )
    if not raws:
        _diagnostics_to_original(diagnostics, mark, norm)
        return []
    raws = _short_years_back(raws, body)

    links = _demote_lists(_link_kinds(raws, body))
    _to_dates_with_an_end(raws, links, body, day, config)
    _month_years_at_the_end(raws, links, body, config)
    years_from_what_is_beside(
        raws, body, lambda raw: _passes_strictness(raw, body, config, raw.start, raw.end)
    )
    _propagate_year(raws, links)
    moved_back = _periods_moved_back(raws, links, body)
    anchors = _anchors(raws, links, body, day, config, moved_back)
    raws_ok = []
    for idx, raw in enumerate(raws):
        not_a_date = (
            "somebody's age, not a date" if is_someones_age(raw, body)
            else "a part number, not a period" if is_a_part_number(raw, body)
            else None
        )
        if not_a_date is not None:
            if diagnostics is not None:
                diagnostics.append(
                    Diagnostic(
                        body[raw.start : raw.end], (raw.start, raw.end), raw.rule,
                        f"{body[raw.start : raw.end]!r} may be {not_a_date}",
                    )
                )
            raws_ok.append(False)
            continue
        if (raw.rule == "unit_before" and idx not in anchors) or counts_from_something_unread(
            raw, body
        ):
            # "the year before the merger", "2 days before the launch": a date not given.
            if diagnostics is not None:
                diagnostics.append(
                    Diagnostic(
                        body[raw.start : raw.end], (raw.start, raw.end), raw.rule,
                        f"{body[raw.start : raw.end]!r} counts from a date, and none is "
                        "given beside it",
                    )
                )
            raws_ok.append(False)
        elif raw.rule == "same_period" and idx not in moved_back and _is_same_period(raw.spec):
            # "the same period last year" on its own: the same as which period?
            if diagnostics is not None:
                diagnostics.append(
                    Diagnostic(
                        body[raw.start : raw.end], (raw.start, raw.end), raw.rule,
                        f"{body[raw.start : raw.end]!r} is the period it is compared with, "
                        "a year back, and none is given beside it",
                    )
                )
            raws_ok.append(False)
        else:
            raws_ok.append(True)

    # Group linked matches into chains, so strictness judges the chain as a whole. A chain
    # is also what the caller sees as a group: the dates named together.
    chain_of: dict[int, tuple[int, int]] = {}
    run_of: dict[int, int] = {}
    i = 0
    while i < len(raws):
        j = i
        while j < len(links) and links[j] is not None:
            j += 1
        for k in range(i, j + 1):
            chain_of[k] = (raws[i].start, raws[j].end)
            run_of[k] = i
        i = j + 1

    kept = {
        idx
        for idx, raw in enumerate(raws)
        if raws_ok[idx] and _passes_strictness(raw, body, config, *chain_of[idx])
    }
    # A weak date inside a span, between two dates that stand -- the March of "Q1 to March
    # to Q3" -- is no more on its own than the span is. REGRESSION (found by Hypothesis):
    # dropped for want of a cue, or by strict mode, it cut the span in two, and strictness
    # found more dates than greedy did. A name stays dropped: it is not a date at all.
    for lo in sorted(kept):
        hi = lo + 1
        while (
            hi < len(raws)
            and hi not in kept
            and links[hi - 1] == "range"
            and raws_ok[hi]
            and raws[hi].rule in _WEAK_RULES
            and not (
                raws[hi].rule == "month"
                and _looks_like_a_person(body, raws[hi].start, raws[hi].end)
            )
        ):
            hi += 1
        if hi > lo + 1 and hi in kept and links[hi - 1] == "range":
            kept.update(range(lo + 1, hi))

    matches: list[DateMatch] = []
    floor = 0  # where the previous match ended, so modifiers cannot reach back over it
    started: set[int] = set()  # groups that have a match already
    groups: list[tuple[int, str | None]] = []  # each match's group, and its link back

    def placed(m: DateMatch, i: int) -> DateMatch:
        run = run_of[i]
        link = links[i - 1] if i else None
        groups.append((run, _JOINED_BY.get(link) if run in started and link else None))
        started.add(run)
        return m

    i = 0
    while i < len(raws):
        if i not in kept:
            if not raws_ok[i]:
                # "3 weeks after last month": the "after" is the count's, not last month's.
                floor = max(floor, raws[i].end)
            i += 1
            continue
        j = i
        while j < len(links) and links[j] == "range" and (j + 1) in kept:
            j += 1
        if j > i:
            merged = _merge(raws[i : j + 1], day, config, body, norm, diagnostics, floor)
            if merged is not None:
                matches.append(placed(merged, i))
                floor = raws[j].end
                i = j + 1
                continue
        single = _single(raws[i], anchors.get(i, day), config, body, norm, diagnostics, floor)
        if single is not None:
            matches.append(placed(single, i))
            floor = max(floor, raws[i].end)
        i += 1
    _diagnostics_to_original(diagnostics, mark, norm)
    found = _take_article(_flag_unread_qualifiers(matches, body, norm, diagnostics), norm.original)
    return _number_groups(found, groups)


def parse_one(
    text: str,
    *,
    today: date | datetime | None = None,
    tz: tzinfo | None = None,
    config: WranglerConfig = DEFAULT_CONFIG,
) -> DateMatch | None:
    """The first date expression in ``text``, or None."""
    found = parse(text, today=today, tz=tz, config=config)
    return found[0] if found else None


def diagnose(
    text: str,
    *,
    today: date | datetime | None = None,
    tz: tzinfo | None = None,
    config: WranglerConfig = DEFAULT_CONFIG,
) -> tuple[list[DateMatch], list[Diagnostic]]:
    """:func:`parse`, with the unresolvable fragments alongside the matches."""
    diags: list[Diagnostic] = []
    found = parse(text, today=today, tz=tz, config=config, diagnostics=diags)
    return found, diags


def substitute(
    text: str,
    *,
    today: date | datetime | None = None,
    tz: tzinfo | None = None,
    config: WranglerConfig = DEFAULT_CONFIG,
    formatter: Callable[[DateRange], str] | None = None,
    min_confidence: float = 0.6,
    keep_text: bool = False,
) -> str:
    """Rewrite every date expression in ``text``. Only the matched phrase changes.

    By default the phrase is replaced by its dates. ``keep_text=True`` keeps the phrase and
    puts the dates after it in brackets, so the label survives for whoever reads on and the
    reading is there to check:

        >>> substitute("sales of Q4", today=today)
        'sales of October 2026 to December 2026'
        >>> substitute("sales of Q4", today=today, keep_text=True)
        'sales of Q4 (October 2026 to December 2026)'

    With ``keep_text`` a phrase that already says what the brackets would -- "March 2024" --
    is left alone, and so is one already followed by dates in brackets, whoever wrote them:
    running it again on its own output adds nothing. ``formatter`` decides how the dates
    look either way.

    ``min_confidence`` leaves anything below it exactly as the writer typed it. This is the
    one function that turns a guess into a confident sentence, so by default it declines
    the guesses: a match flagged at 0.5 -- read only in part, or a span that ends inside
    its own start -- stays as typed, while 0.7 and up (a month with no year, a bare "2024",
    an all-numeric date) is rewritten:

        >>> substitute("calls tomorrow morning", today=today)
        'calls tomorrow morning'                       # flagged: "morning" was not read
        >>> substitute("calls tomorrow morning", today=today, min_confidence=0)
        'calls 10 October 2026 morning'

    A list is not a guess: "revenue Q1 and Q3" comes back as its two quarters, each
    rewritten on its own.

    :func:`diagnose` returns that phrase at 0.5 with an explanation. Rewriting it discards
    the explanation and leaves prose that reads as settled, which is worse than leaving the
    original words alone. Pass ``min_confidence=0`` to rewrite everything, as before 1.0;
    0.75 to leave a period with no year as typed -- on historic data today's year is the
    wrong one -- or 0.9 to keep bare years as typed as well.
    """
    from .format import format_range

    render = formatter or format_range
    if keep_text:
        # One day for every read, so a call that straddles midnight cannot mix two.
        day = _resolve_today(today, tz)
        return _annotate(text, render, min_confidence, lambda s: parse(s, today=day, config=config))
    found = parse(text, today=today, tz=tz, config=config)
    out = text
    for match in reversed(found):
        if match.confidence < min_confidence:
            continue
        lo, hi = match.span
        out = out[:lo] + render(match.range) + out[hi:]
    return out


def _annotate(
    text: str,
    render: Callable[[DateRange], str],
    min_confidence: float,
    read: Callable[[str], list[DateMatch]],
) -> str:
    """``substitute(keep_text=True)``: put each phrase's dates after it, in brackets.

    Brackets that already hold a phrase's dates -- from an earlier pass, on any day and
    with any formatter, or from the writer -- are set aside and the rest is read without
    them. Reading only what the first pass read is what makes a second pass add nothing:
    leaving the brackets in would change the text around *other* phrases, and a bare year
    that had no cue the first time could pick one up from the inserted dates.

    The brackets are found first, from a few words each, so the whole text is read once.
    """
    removed = _annotations_in(text, render, read)
    found = read(_without(text, removed))
    annotated = {_to_bare(lo, removed) for lo, _ in removed}
    inserts: list[tuple[int, str]] = []
    for match in found:
        # "week 2," takes its comma, and the brackets went before it.
        hi = match.span[1] - (len(match.text) - len(match.text.rstrip(" \t,")))
        if hi in annotated or match.confidence < min_confidence:
            continue
        dates = render(match.range)
        if _same_words(match.text, dates):
            continue
        inserts.append((_to_text(hi, removed, end=True), f" ({dates})"))
    out = text
    for at, piece in reversed(inserts):
        out = out[:at] + piece + out[at:]
    return out


#: Starting only where a run of blanks starts: from inside one, every position scanned
#: to its end for a "(", and a long run took quadratic time.
_BRACKETS = re.compile(r"(?<![ \t])[ \t]*\([ \t]*([^()]*?)[ \t]*\)")


#: How many words back to look for the date a pair of brackets annotates.
_WORDS_BACK = 6


def _annotations_in(
    text: str, render: Callable[[DateRange], str], read: Callable[[str], list[DateMatch]]
) -> list[tuple[int, int]]:
    """Brackets that already annotate a date, as sorted spans of ``text``.

    That is: a date ends right before them, and they hold dates and nothing else -- or
    exactly what ``render`` writes for that date, for output that does not read back as
    one. All of it is judged on those few words alone, never in context, so inserting
    brackets elsewhere cannot change the verdict; that is what makes a second pass find
    exactly the brackets the first one wrote. "revenue (Q1 2024) grew" is not one:
    "revenue" is not a date.
    """
    seen: dict[str, list[DateMatch]] = {}

    def once(s: str) -> list[DateMatch]:
        # A document repeats its phrases -- "last quarter", the same dates -- so each few
        # words are read once however often they come round.
        if s not in seen:
            seen[s] = read(s)
        return seen[s]

    out: list[tuple[int, int]] = []
    for m in _BRACKETS.finditer(text):
        inner = m.group(1)
        if not inner:
            continue
        before = _dates_ending_at(_words_before(text, m.start(), out), once)
        if _only_dates(inner, once):
            if next(before, None) is not None:
                out.append(m.span())
        # The fallback reads every window, so only for something a formatter could have
        # written: a date that does not read back still has a number in it.
        elif any(ch.isdigit() for ch in inner) and any(
            _same_words(inner, render(d.range)) for d in before
        ):
            out.append(m.span())
    return out


#: Words a formatter may put between or around dates: "1 April to 30 June", "up to ...".
_DATE_GLUE = re.compile(
    r"\b(?:to|and|through|until|till|from|since|onwards|before|after|as\s+of|up\s+to)\b",
    re.IGNORECASE,
)


def _only_dates(s: str, read: Callable[[str], list[DateMatch]]) -> bool:
    """Whether ``s`` is dates and the words and marks that join them, and nothing else."""
    found = read(s)
    if not found:
        return False
    rest = list(s)
    for m in found:
        lo, hi = m.span
        rest[lo:hi] = " " * (hi - lo)
    leftover = _DATE_GLUE.sub(" ", "".join(rest))
    return not any(ch.isalnum() for ch in leftover)


def _words_before(text: str, at: int, removed: list[tuple[int, int]]) -> str:
    """The words before ``at``, without the brackets already set aside. "the quarter before"
    is only a date beside the one it counts from, and in "Q1 (January 2025 to March 2025)
    vs the quarter before (...)" a bracket is between them. REGRESSION: its own bracket was
    not seen, and every pass added another."""
    start = max(0, at - 400)
    near: list[tuple[int, int]] = []
    for lo, hi in reversed(removed):
        if hi <= start:
            break
        near.append((max(lo - start, 0), hi - start))
    return _without(text[start:at], near[::-1])[-200:]


def _dates_ending_at(
    head: str, read: Callable[[str], list[DateMatch]]
) -> Iterator[DateMatch]:
    """The dates the last few words of ``head`` end in, each read on its own, the
    shortest first -- lazily, because one is usually all that is asked for."""
    for start in reversed([w.start() for w in re.finditer(r"\S+", head)][-_WORDS_BACK:]):
        words = head[start:]
        found = read(words)
        if found and found[-1].span[1] == len(words):
            yield found[-1]


def _without(text: str, removed: list[tuple[int, int]]) -> str:
    """``text`` with the sorted, disjoint ``removed`` spans taken out."""
    pieces, at = [], 0
    for lo, hi in removed:
        pieces.append(text[at:lo])
        at = hi
    pieces.append(text[at:])
    return "".join(pieces)


def _to_bare(pos: int, removed: list[tuple[int, int]]) -> int:
    """A position in the text, as a position in the text with ``removed`` taken out."""
    return pos - sum(hi - lo for lo, hi in removed if hi <= pos)


def _to_text(pos: int, removed: list[tuple[int, int]], *, end: bool) -> int:
    """A position in the text with ``removed`` taken out, back in the text.

    Where a removed span sat exactly at ``pos``, ``end`` puts the result before it -- the
    end of the phrase it follows -- and otherwise after it.
    """
    shift = 0
    for lo, hi in removed:
        at = lo - shift  # where this span sat in the shorter text
        if at < pos or (at == pos and not end):
            shift += hi - lo
        else:
            break
    return pos + shift


def _same_words(typed: str, dates: str) -> bool:
    """Whether the brackets would only repeat the phrase: "March 2024 (March 2024)"."""
    return " ".join(typed.split()).casefold() == " ".join(dates.split()).casefold()
