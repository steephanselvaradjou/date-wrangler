"""Scanning text for date fragments, and joining fragments that are one date: "March" and
"2024", "3 days before" and "15 March".
"""

from __future__ import annotations

import re
from typing import Any

from ._connectors import (
    _CUE,
    _ENDS_ONLY,
    _MOD_SUFFIXES,
    _TRAILING_CUE,
    _VERSION_LEAD,
    _WEAK_RULES,
    Diagnostic,
    _a_day_from_today,
    _looks_like_a_person,
    _names_a_day,
    _operator_before,
    _prefix_mod,
    _Raw,
)
from ._prefilter import _ORDER, _RULES_BY_NAME, _lowered, _next_rule
from ._qualifiers import REACH, leaves_some_out
from ._rule_parts import _ENDS_THERE, _GO_WITH_A_YEAR, _MARKED_YEAR, _REL_YEAR
from ._rules_relative import _NTH_STRICT
from .config import WeekNumbering, WranglerConfig
from .rules import Rule
from .spec import Kind, Spec
from .tokens import Reader
from .types import Anchor, Basis, Grain
from .vocab import (
    MONTH_DISPLAY,
    WEEKDAY_NAMES,
    alt,
)

# ---------------------------------------------------------------------------
# Scanning
# ---------------------------------------------------------------------------


def _scan(text: str, cfg: WranglerConfig, diags: list[Diagnostic] | None) -> list[_Raw]:
    """Find every date fragment in ``text``, left to right.

    Two readers take turns: the rules that have a pattern, and the token reader
    (tokens.py) for the dates written with month names. Whichever finds the next date
    first takes it, and of two starting at the same place the one whose rule comes first
    in RULES -- exactly what one alternation over every rule does.

    The text is lowered once, and at each word only the rules that can open the way it does
    are tried: see :func:`_next_rule`. The *fragment* is sliced from the original, so the
    rules still see the writer's capitals.

    The rules stop where a date read from tokens opens and no rule matches there, rather
    than working on through it: a hop. It means no rule matches before that date, so the
    date comes first: it is taken, and scanning resumes after it.
    """
    reader = Reader(text, cfg)
    target = _lowered(text)
    beyond = len(target) + 1  # no date of the reader's to stop at
    out: list[_Raw] = []
    pos = 0
    d = reader.next_date(pos)
    m = _next_rule(target, pos, beyond if d is None else d[2])
    while m is not None or d is not None:
        if d is not None and (
            m is None
            or d[2] < m[0]
            or (d[2] == m[0] and (m[2] == "_hop" or _ORDER[d[0]] < _ORDER[m[2]]))
        ):
            name, spec, lo, hi, reason = d
            if isinstance(spec, list):
                out.extend(_Raw(name, s, s_lo, s_hi) for s, s_lo, s_hi in spec)
            elif spec is not None:
                out.append(_Raw(name, spec, lo, hi))
            elif diags is not None:
                diags.append(Diagnostic(text[lo:hi], (lo, hi), name, reason or ""))
            pos = hi
        else:
            assert m is not None
            pos = m[1]
            _read_match(m[2], m[0], m[1], text, cfg, out, diags)
        if d is not None and d[2] < pos:
            d = reader.next_date(pos)
        if m is not None and m[0] < pos:
            m = _next_rule(target, pos, beyond if d is None else d[2])
    return out


#: A unit or weekday an ordinal counts: what follows the "3rd" of "3rd weeks of January".
_COUNTED_UNIT = (
    r"(?:days?|weeks?|wks?|fortnights?|months?|mths?|mnths?|quarters?|qtrs?|halves|halfs?"
    rf"|weekends?|wknds?|{alt(WEEKDAY_NAMES)}s?)"
)
#: A match that opens with an ordinal and its unit: "3rd weeks of January", "the second
#: quarter of 2024", "last Mondays of March". The ordinal's place, and what follows it.
_ORDINAL_LED = re.compile(
    rf"(?:the\s+)?({_NTH_STRICT})(\s+({_COUNTED_UNIT})\b.*)$", re.IGNORECASE | re.DOTALL
)
#: An ordinal listed just before one: "the 2nd and ", "first, ", "the 2nd week and the ",
#: "the 2nd to ".
_ORDINAL_BEFORE = re.compile(
    rf"(?<!\w)(?:the\s+)?({_NTH_STRICT})(?:\s+({_COUNTED_UNIT}))?"
    r"(\s*(?:,\s*(?:and\s+|&\s*)?|and\s+|&\s*|-\s*|(?:to|through|thru|till|until)\s+)"
    r"(?:the\s+)?)$",
    re.IGNORECASE,
)


def _ordinal_lists(raws: list[_Raw], text: str, cfg: WranglerConfig) -> list[_Raw]:
    """Ordinals listed or run before one that names its unit: "the 2nd and 3rd weeks of
    January", "the first, second and third quarters of 2024", "the 2nd to 4th weeks of
    January", "the 2nd week and the 3rd week of January", "the 2nd and 3rd Mondays of
    March".

    Each is read exactly as its own phrase would be -- "the 2nd weeks of January" -- by
    reading those words, and then joins its neighbours as any two dates do: a list after
    "and" or a comma, a span after "to". REGRESSION: only the last was read, "3rd weeks of
    January", confidently and with nothing to say the 2nd had been dropped.
    """
    out: list[_Raw] = []
    for raw in raws:
        led = _ORDINAL_LED.match(text, raw.start, raw.end)
        if led is None or led.end() != raw.end:
            out.append(raw)
            continue
        rest = led.group(2)  # " weeks of January"
        # Never over a date already read -- except an ordinal taken for a day of the month,
        # the "2nd" of "the 2nd, 3rd and 4th weeks", which is this list's.
        keep = len(out)
        while keep and out[keep - 1].rule == "ordinal_day" and out[keep - 1].end > raw.start - 48:
            keep -= 1
        floor = out[keep - 1].end if keep else 0
        before: list[_Raw] = []
        pos = raw.start
        while True:
            m = _ORDINAL_BEFORE.search(text, max(floor, pos - 48), pos)
            if m is None or m.end() != pos or m.start() < floor:
                break
            # With its own unit when it says one: "the 2nd Monday and the 3rd week of March"
            # is the 2nd Monday of March.
            own = m.group(2)
            phrase = f"the {m.group(1)}" + (f" {own}{text[led.end(3) : raw.end]}" if own else rest)
            alone = _scan(phrase, cfg, None)
            # Read whole, with "the" or from the ordinal: "the 2nd week of January" is read
            # with it, "first quarter of 2024" without.
            if len(alone) != 1 or alone[0].end != len(phrase) or alone[0].start not in (0, 4):
                break
            # The ordinal, and its unit when it says one: "the 2nd", "the 2nd week".
            start = m.start() if alone[0].start == 0 else m.start(1)
            before.append(_Raw(alone[0].rule, alone[0].spec, start, m.start(3)))
            pos = m.start()
        if before:
            first = before[-1].start
            out[keep:] = [r for r in out[keep:] if r.end <= first]
        out.extend(reversed(before))
        out.append(raw)
    return out


#: What a rule read from a fragment: (True, what it read), or (False, why it refused).
_Reading = tuple[bool, Any]
#: Readings already made, per configuration. "Q1", "FY24" and "Q3 2024" recur from text to
#: text, and reading one again cost as much as the first time: a seventh to a quarter of
#: parse(). Keyed on the configuration's settings, not the object: a caller that builds one
#: per request, with the same settings each time, shares one memory. Bounded both ways,
#: since a caller may make a different configuration per request; when full, an entry is
#: emptied rather than grown.
_Memory = dict[tuple[str, str], _Reading]


class _Readings(dict[WranglerConfig, _Memory]):
    """The memories by configuration, remembering which was used last. Hashing a
    configuration hashes every setting, about ten times the cost of finding the object
    itself, and a parse looks its memory up once per fragment: the same object, asked again,
    skips the hash. Emptying the whole forgets the last one too, so a memory thrown away is
    never handed back."""

    __slots__ = ("last",)

    def __init__(self) -> None:
        super().__init__()
        self.last: tuple[WranglerConfig, _Memory] | None = None

    def clear(self) -> None:
        self.last = None
        super().clear()

    def of(self, cfg: WranglerConfig) -> _Memory:
        if self.last is not None and self.last[0] is cfg:
            return self.last[1]
        memory = self.get(cfg)
        if memory is None:
            if len(self) >= _MAX_CONFIGS:
                self.clear()
            memory = self[cfg] = {}
        self.last = (cfg, memory)
        return memory


_READINGS = _Readings()
_MAX_CONFIGS = 8
_MAX_READINGS = 4096


def _reading(rule: Rule, fragment: str, cfg: WranglerConfig) -> _Reading:
    """``rule``'s reading of ``fragment``, made once per configuration."""
    readings = _READINGS.of(cfg)
    key = (rule.name, fragment)
    found = readings.get(key)
    if found is None:
        assert rule.parse is not None
        try:
            found = (True, rule.parse(fragment, cfg))
        except (ValueError, KeyError) as exc:
            found = (False, str(exc))
        if len(readings) >= _MAX_READINGS:
            readings.clear()
        readings[key] = found
    return found


#: "ISO week 10", "ISO 8601 week 10": said just before the match, which opens at "week".
_SAYS_ISO = re.compile(r"\biso(?:[\s-]*8601)?[\s-]+$", re.IGNORECASE)
#: "week 10 (ISO)", "week 10 ISO" and no more; "week 10 ISO 27001 audit" is not one.
_THEN_ISO = re.compile(r"\s*(?:\(\s*)?iso(?:[\s-]*8601)?\s*(?:[).,;:?!]|$)", re.IGNORECASE)


def _as_iso(spec: Spec) -> Spec:
    return spec.with_(kind=Kind.ISO_WEEK) if spec.kind is Kind.NUMBERED_WEEK else spec


def _read_match(
    name: str,
    start: int,
    end: int,
    text: str,
    cfg: WranglerConfig,
    out: list[_Raw],
    diags: list[Diagnostic] | None,
) -> None:
    """Hand one rule's match, ``text[start:end]``, to the rule, and keep what it reads."""
    rule = _RULES_BY_NAME.get(name)
    if rule is None or rule.parse is None:
        return
    fragment = text[start:end]
    read, spec = _reading(rule, fragment, cfg)
    if not read:
        # The rule said why; that reason alone, not a second, vaguer one beside it.
        if diags is not None:
            diags.append(Diagnostic(fragment, (start, end), name, spec))
        return
    if spec is None:
        if diags is not None:
            diags.append(
                Diagnostic(fragment, (start, end), name, "matched but could not be read")
            )
        return
    if cfg.week_numbering is not WeekNumbering.ISO and (
        _SAYS_ISO.search(text[max(0, start - 16) : start]) or _THEN_ISO.match(text, end)
    ):
        spec = (
            [(_as_iso(s), lo, hi) for s, lo, hi in spec] if isinstance(spec, list)
            else _as_iso(spec)
        )  # fmt: skip
    if isinstance(spec, list):
        # Several dates in one fragment -- "1st and 15th March" -- each with its own span,
        # so they link as a list like any other.
        out.extend(_Raw(name, s, start + lo, start + hi) for s, lo, hi in spec)
        return
    out.append(_Raw(name, spec, start, end))


def _opens_a_line(before: str, start: int) -> bool:
    """Whether nothing but blanks stands between ``start`` and the start of its line.
    ``before`` is the text just ahead of it."""
    said = before.rstrip(" \t")
    return said[-1] == "\n" if said else start == len(before)


def _passes_strictness(
    raw: _Raw, text: str, cfg: WranglerConfig, chain_start: int, chain_end: int
) -> bool:
    """Whether a weak match survives the configured strictness.

    Bare month names in prose -- "the march on Washington" -- are the dominant false
    positive here, and no amount of extra patterns fixes it; a nearby cue does.

    The cue is looked for before the whole chain so "from Jan to Mar" passes on its
    "from". Being joined is not enough on its own: "a may-december romance" is two month
    names either side of a dash.

    A name beats every cue. "sales by June Patel" has a perfectly good cue in "by", and is
    still a person, so :func:`_looks_like_a_person` is checked first and vetoes outright.
    """
    if raw.rule == "numeric" and _VERSION_LEAD.search(text[max(0, raw.start - 16) : raw.start]):
        return False
    if cfg.strictness == "greedy" or raw.rule not in _WEAK_RULES:
        return True
    if cfg.strictness == "strict":
        return False
    if raw.rule == "month" and _looks_like_a_person(text, raw.start, raw.end):
        return False
    if chain_start == 0 and chain_end >= len(text.rstrip()):
        return True  # the whole input is the date
    before = text[max(0, chain_start - 32) : chain_start]
    if _CUE.search(before):
        return True
    if _opens_a_line(before, chain_start) and leaves_some_out(
        text[chain_end : chain_end + REACH]
    ):
        return True  # "2026 except Q1", but not "we sold 2000 except in March"
    # A word that bounds the period is a cue too: "prior to 2012", "2012 onwards".
    # REGRESSION: both were read, then dropped, because a bare year needs a cue.
    if (
        _prefix_mod(before) is not None
        or _operator_before(before) is not None
        or any(
            mod is not None and p.match(text[chain_end : chain_end + 24])
            for p, mod in _MOD_SUFFIXES
        )
    ):
        return True
    # "the March figures", "the 1998's figures" -- no cue in front, but the noun behind
    # settles it. Capitalised only, so "it may report a loss" stays a modal verb.
    first = text[chain_start]
    return bool((first.isupper() or first.isdigit()) and _TRAILING_CUE.match(text[chain_end:]))


# ---------------------------------------------------------------------------
# Fragments that are one date
# ---------------------------------------------------------------------------

#: Between a period and the year that is its own: "June, 2013", "Q1, 2024".
_COMMA_GAP = re.compile(r"^\s*,\s*$")
#: Between a weekday and the date it names: "Friday, 15 March", "Friday 15 March".
_WEEKDAY_GAP = re.compile(r"^\s*(?:,\s*)?$")
#: Before "till date", "to present": "01/06/2018 to till date", "10th June 2018-to till date".
_TILL_GAP = re.compile(r"^\s*(?:onwards\s+)?(?:-\s*)?(?:to\s*)?$", re.IGNORECASE)
#: Between a count and the date it counts from: "3 days before 15 March", "prior to",
#: "earlier than", "later than", "ahead of".
_FROM_DATE_GAP = re.compile(r"^\s*(?:(?:to|than|of)\s+)?$", re.IGNORECASE)
#: A count that points at a date after it: "3 days before", "a year after", "two weeks
#: later than". REGRESSION: "3 days earlier than 15 March" and "two weeks later than 1
#: April" counted from today, the date beside them a second answer.
_COUNTS_FROM = re.compile(r"\b(?:before|after|prior|earlier|later|ahead)\s*$", re.IGNORECASE)
#: A count back that names the day it counts from straight after: "a week ago today".
_AGO_DAY = re.compile(r"\bago\s*$", re.IGNORECASE)
#: "3 days ahead of 15 March" is three days before it, whatever "3 days ahead" means alone.
_AHEAD_OF = re.compile(r"\bahead\s*$", re.IGNORECASE)
_OF_GAP = re.compile(r"^\s+of\s+(?:the\s+)?$", re.IGNORECASE)
_TILL_RULES = frozenset({"till_now", "to_now"})
#: Between a quarter, half or month and the year after it: "Q3 in 2024", "H1-FY25",
#: "Q3/FY24", "June/2024". A dash or slash only touching both: "June - FY25" is how a range
#: is written, from June to the end of FY25.
_LABEL_YEAR_GAP = re.compile(r"^(?:[-/]|\s*|\s+(?:in|of)\s+(?:the\s+)?)$", re.IGNORECASE)
#: Between a year and the quarter, half or month after it: "FY 2024 Qtr 3", "2024 - third
#: quarter", "2024 March". Not a comma, which may list them: "2023, Q3 and Q4".
_YEAR_LABEL_GAP = re.compile(r"^\s*(?:[-/]\s*)?$")
#: Between a weekday and its week: "Fri. last week", "Fri. of last week".
_WEEKDAY_WEEK_GAP = re.compile(r"^\.?\s+(?:of\s+)?(?:the\s+)?$", re.IGNORECASE)
#: Between a week and its weekday: "last week Friday", "last week's Friday", "this week on
#: Monday".
_WEEK_WEEKDAY_GAP = re.compile(r"^(?:'s)?\s+(?:on\s+)?$", re.IGNORECASE)
_FULL_MONTH_NAMES = frozenset(name.lower() for name in MONTH_DISPLAY)


def _join_one_date(raws: list[_Raw], text: str, cfg: WranglerConfig) -> list[_Raw]:
    """Join fragments the scanner found apart that name one date between them.

    - A year after a comma is the year of the period before it: "June, 2013", "Q1, 2024".
      REGRESSION: the year came back as a second period, so "in June, 2013" was June 2013
      *and* all of 2013, and a question about one month became a comparison of two.
    - A quarter, half or month and a year beside it are one period: "Q3 in 2024", "1H-FY24",
      "Q3/FY24", "FY 2024 Qtr 3", "2024 - third quarter", "June/2024", "Mar. FY24", "2024
      March". The scanner finds both; they came back as two periods, or as a span from
      this year's quarter to the whole year. A spaced dash after the label is still a
      span -- "June - FY25" -- and one before it is not: "FY24 - Q3" is a label.
    - So are a period and a year counted from this one: "last year's Q1", "Q1 two years ago".
    - A weekday belongs to the date it introduces: "Friday, 15 March 2024". It was read as
      this week's Friday, a second and wrong date.
    - "till date", "to present" end the date before them: "01/06/2018 to till date".
    - A count before a date counts from it: "3 days before 15 March", not from today.
    """
    out: list[_Raw] = []
    for raw in raws:
        joined = _joined(out[-1], raw, text, cfg) if out else None
        if joined is not None:
            out[-1] = joined
        else:
            out.append(raw)
    kept: list[_Raw] = []
    for raw in out:
        if raw.rule in _ENDS_ONLY:
            continue  # "to present" with no date before it: "we want to present the results"
        if raw.rule == "quoted_year":
            raw = _Raw(raw.rule, raw.spec, raw.start - 1, raw.end)  # take the apostrophe
        kept.append(raw)
    return kept


def _joined(prev: _Raw, raw: _Raw, text: str, cfg: WranglerConfig) -> _Raw | None:
    """``prev`` and ``raw`` as one fragment, or None if they are two."""
    a, b = prev.spec, raw.spec
    gap = text[prev.end : raw.start]
    if gap.startswith(".") and _is_abbreviated_month(prev, text):
        gap = gap[1:]  # "Mar. FY24", "Mar., FY24"; but "in March. 2024 was" is two sentences
    if _COMMA_GAP.match(gap) and _takes_a_year(a) and _is_a_year(b):
        basis = a.basis if a.basis is not None else b.basis
        return _Raw("comma_year", a.with_(year=b.year, basis=basis), prev.start, raw.end)
    # A year cut in two on a calendar basis -- "2024-25" as 2024 to 2025 -- is not one year.
    if prev.rule != "split_year" and raw.rule != "split_year":
        if _is_a_label(prev, text) and _is_a_year(b) and _LABEL_YEAR_GAP.match(gap):
            basis = a.basis if a.basis is not None else b.basis
            # "Q1 in 2024" reads as "Q1 of 2024". Not a month: a plain year beside one is
            # the calendar year it falls in, whatever the basis -- "June in 2025" is June 2025.
            if basis is None and a.kind is not Kind.ABS_MONTH and gap.strip()[:2].lower() in (
                "in", "of"
            ):
                basis = cfg.effective_of_year_basis
            return _Raw("label_year", a.with_(year=b.year, basis=basis), prev.start, raw.end)
        if _is_a_year(a) and _is_a_label(raw, text) and _YEAR_LABEL_GAP.match(gap):
            basis = b.basis if b.basis is not None else a.basis
            return _Raw("label_year", b.with_(year=a.year, basis=basis), prev.start, raw.end)
    if (beside := _with_a_year_from_now(prev, raw, gap, text)) is not None:
        return beside
    # A weekday and the week it falls in, either way round. "Friday last week" is one
    # rule's; written the other way, or with "Fri.", the week came back alone, the day lost.
    if prev.rule == "weekday" and _is_one_week(raw) and _WEEKDAY_WEEK_GAP.match(gap):
        return _Raw("weekday_of_week", _on_weekday(b, a), prev.start, raw.end)
    if raw.rule == "weekday" and _is_one_week(prev) and _WEEK_WEEKDAY_GAP.match(gap):
        return _Raw("weekday_of_week", _on_weekday(a, b), prev.start, raw.end)
    if (
        a.kind is Kind.WEEKDAY
        and a.weekday_span is None
        and a.count is None
        and _WEEKDAY_GAP.match(gap)
        and _names_a_day(b)
        and not b.is_relative
    ):
        return _Raw(raw.rule, b.with_(weekday=a.index), prev.start, raw.end)
    if raw.rule in _TILL_RULES and prev.rule not in _TILL_RULES and _TILL_GAP.match(gap):
        return _Raw(prev.rule, a.with_(through_today=True), prev.start, raw.end)
    if (
        prev.rule == "in_future"
        and text[prev.start : prev.end].lower().startswith("within")
        and _OF_GAP.match(gap)
        and not b.is_relative
    ):
        # "within 30 days of 15 March": either side of the date, or only after it? Kept as
        # the date, flagged -- and not as thirty days from today.
        return _Raw("within_of", b, prev.start, raw.end)
    if (
        a.kind is Kind.AGO
        and a.unit is not None
        and not a.business
        and b.kind is Kind.DAY_KEYWORD
        and _AGO_DAY.search(text[prev.start : prev.end])
        and not gap.strip()
    ):
        # "a week ago today", "a year ago yesterday": the day, counted back. REGRESSION: it
        # was the whole week a week back, with today a second answer beside it.
        shift = (-(a.count or 1), a.unit)
        return _Raw("shift", b.with_(shift=shift), prev.start, raw.end)
    if (
        a.kind is Kind.AGO
        and a.unit is not None
        and (not a.business or _names_a_day(b))
        and _FROM_DATE_GAP.match(gap)
        and (counted := _COUNTS_FROM.search(text[prev.start : prev.end])) is not None
        and (not b.is_relative or _a_day_from_today(b))
    ):
        # Each word takes only its own gap: "prior to", "earlier/later than", "ahead of".
        word = counted.group(0).strip().lower()
        joiner = gap.strip().lower()
        if joiner and joiner != {"prior": "to", "earlier": "than", "later": "than"}.get(
            word, "of" if word == "ahead" else ""
        ):
            return None
        direction = -1 if _AHEAD_OF.search(text[prev.start : prev.end]) else a.direction
        rule = "shift_the" if prev.rule == "unit_before" else "shift"
        shift = (direction * (a.count or 1), a.unit)
        # "3 business days before 15 March" steps over weekends and holidays.
        return _Raw(rule, b.with_(shift=shift, business=a.business), prev.start, raw.end)
    return None


#: Between a year counted from this one and a period of it: "last year's Q1". Never over a
#: line's end, which parts them: "Plans for last year", and under it "Q1 targets".
_YEARS_OWN = re.compile(r"^'s[ \t]+$", re.IGNORECASE)
_BLANKS = re.compile(r"^[ \t]+$")
#: Between a period and "two years ago": "Q1 two years ago", "Q1 of the year before last".
_THEN_YEARS_AGO = re.compile(r"^[ \t]+(?:of[ \t]+)?$", re.IGNORECASE)
#: Before "last year Q1", words that take the year alone: "compared to last year Q1 is up",
#: "in the past year Q1 was our best".
_TAKES_THE_YEAR = re.compile(rf"\b(?:{'|'.join(_GO_WITH_A_YEAR)}|vs\.)\s+$", re.IGNORECASE)
_AFTER_THE = re.compile(r"\bthe\s+$", re.IGNORECASE)
_NOTHING_NEXT = re.compile(_ENDS_THERE, re.IGNORECASE)
#: Before "last year Q1 sales", the same kind of period set against it: "this year Q1 vs".
_A_QUARTER = r"(?:q\s*[1-4]|[1-4]\s*q|h\s*[12]|[12]\s*h|(?:1st|2nd|3rd|4th)\s+(?:quarter|half))"
_SET_AGAINST = re.compile(
    rf"\b(?:(?:{_REL_YEAR}|{_MARKED_YEAR}|(?:19|20)\d{{2}})(?:'s)?\s+{_A_QUARTER}"
    rf"|{_A_QUARTER}\s+(?:of\s+)?(?:{_REL_YEAR}|{_MARKED_YEAR}|(?:19|20)\d{{2}}))"
    r"(?:\s+[a-z]+){0,3}\s+(?:vs\.?|versus|against|over|than|to|with)\s+$",
    re.IGNORECASE,
)
_THE_OR_PAST = re.compile(r"(?:the|past)\b", re.IGNORECASE)
#: "last year's march on the capital" is a protest.
_A_MARCH = re.compile(r"march\s+(?:on|against|for|through|past)\b")
#: Before "march" or "may" in small letters, a word that makes it the month: "in march two
#: years ago", but not "they began to march two years ago".
_IN_A_MONTH = re.compile(r"\b(?:in|during|since|of|for|until|till)\s+$", re.IGNORECASE)


def _with_a_year_from_now(prev: _Raw, raw: _Raw, gap: str, text: str) -> _Raw | None:
    """A period and the year beside it, counted from this one, as one period: "last year's
    Q1", "last year Q1", "Q1 two years ago". ("Q1 last year" is one rule's.)

    REGRESSION: they were two, so "last year's Q1" was all of last year, at full confidence,
    and this year's Q1.

    With no "'s", only a quarter or a half: "Last year May joined us" is somebody's name, or
    a verb, as often as a month.
    """
    if prev.spec.kind in (Kind.RELATIVE, Kind.THIS_PERIOD):
        year = _year_from_now(prev.spec)
        if year is None:
            return None
        if _YEARS_OWN.match(gap):
            joins = _takes_a_year_from_now(raw, text) and not _A_MARCH.match(text, raw.start)
        else:
            joins = (
                _BLANKS.match(gap) is not None
                and raw.spec.kind in (Kind.ABS_QUARTER, Kind.ABS_HALF)
                and _takes_a_year(raw.spec)
                and not _THE_OR_PAST.match(text, prev.start)
                and not _AFTER_THE.search(text[max(0, prev.start - 16) : prev.start])
                and not (
                    _TAKES_THE_YEAR.search(text[max(0, prev.start - 16) : prev.start])
                    and not _NOTHING_NEXT.match(text, raw.end)
                    and not _SET_AGAINST.search(text[max(0, prev.start - 60) : prev.start])
                )
            )
        if not joins:
            return None
        return _Raw("year_first", _in_a_year(raw.spec, *year), prev.start, raw.end)
    if raw.rule not in ("ago", "unit_before_last") or not _THEN_YEARS_AGO.match(gap):
        return None
    # "a year earlier" counts from whatever was named before it, not from today.
    if not text[raw.start : raw.end].lower().endswith(("ago", "last")):
        return None
    year = _year_from_now(raw.spec)
    if year is None or not (
        _IN_A_MONTH.search(text[max(0, prev.start - 16) : prev.start])
        if text[prev.start : prev.end] in ("march", "may")
        else _takes_a_year_from_now(prev, text)
    ):
        return None
    return _Raw("label_year", _in_a_year(prev.spec, *year), prev.start, raw.end)


def _in_a_year(spec: Spec, offset: int, basis: Basis | None) -> Spec:
    return spec.with_(year_offset=offset, basis=spec.basis if spec.basis is not None else basis)


def _year_from_now(spec: Spec) -> tuple[int, Basis | None] | None:
    """How many years from this one "last year", "this fiscal year" or "two years ago" is,
    and its basis; None for anything else, and for a run of years."""
    plain = spec.with_(count=None, basis=None, direction=-1)
    if plain not in (Spec(kind, unit=Grain.YEAR) for kind in _YEARS_FROM_NOW):
        return None
    count = 1 if spec.count is None else spec.count
    if spec.kind is Kind.THIS_PERIOD:
        return 0, spec.basis
    if spec.kind is Kind.RELATIVE and count != 1:
        return None
    return count * spec.direction, spec.basis


_YEARS_FROM_NOW = (Kind.RELATIVE, Kind.AGO, Kind.THIS_PERIOD)


def _takes_a_year_from_now(raw: _Raw, text: str) -> bool:
    spec = raw.spec
    if spec.kind in (Kind.ISO_WEEK, Kind.NUMBERED_WEEK):
        return spec.year is None and spec.year_offset is None
    return _is_a_label(raw, text) if spec.kind is Kind.ABS_MONTH else _takes_a_year(spec)


def _takes_a_year(spec: Spec) -> bool:
    """A period that names no year and could have one: "June", "Q1", "the end of March"."""
    return (
        spec.year is None
        and spec.year_offset is None
        and not spec.is_relative
        and spec.kind
        in (Kind.ABS_DAY, Kind.ABS_MONTH, Kind.ABS_QUARTER, Kind.ABS_HALF, Kind.PERIOD_ENDING)
    )


def _is_a_label(raw: _Raw, text: str) -> bool:
    """A quarter, half or month that names no year: "Q3", "1H", "fiscal Q3", "March". Not
    a lower-case "may", which is the verb: "2024 may see growth"."""
    spec = raw.spec
    if spec.kind is Kind.ABS_MONTH:
        return _takes_a_year(spec) and text[raw.start : raw.end] != "may"
    return spec.kind in (Kind.ABS_QUARTER, Kind.ABS_HALF) and _takes_a_year(spec)


def _is_one_week(raw: _Raw) -> bool:
    """"last week", "this week", "next week": one whole week, nothing more said of it."""
    spec = raw.spec
    return (
        raw.rule in ("relative", "this_period")
        and spec.unit is Grain.WEEK
        and spec.kind in (Kind.RELATIVE, Kind.THIS_PERIOD)
        and (spec.count or 1) == 1
        and spec.weekday_span is None
        and not spec.business
        and not spec.through_today
    )


def _on_weekday(week: Spec, weekday: Spec) -> Spec:
    """The day of ``week`` that ``weekday`` names, as "Friday last week" reads: the week
    taken whole, Monday to Sunday, whatever anchoring is configured."""
    assert weekday.index is not None
    anchor = Anchor.ANCHORED if week.kind is Kind.RELATIVE else week.anchor
    return week.with_(weekday_span=(weekday.index, weekday.index), anchor=anchor)


def _is_abbreviated_month(raw: _Raw, text: str) -> bool:
    """A month written short, so a full stop after it is the abbreviation's: "Mar.", "Sept."."""
    word = text[raw.start : raw.end].lower()
    return raw.spec.kind is Kind.ABS_MONTH and word not in _FULL_MONTH_NAMES and word.isalpha()


def _is_a_year(spec: Spec) -> bool:
    """A year and nothing more: "2013", "FY25", "CY2024"."""
    return (
        spec.kind is Kind.ABS_YEAR
        and spec.year is not None
        and spec.part is None
        and spec.sub_period is None
        and spec.day_of_period is None
        and spec.nth_weekday is None
        and spec.within is None
        and not spec.through_today
    )
