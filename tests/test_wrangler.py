"""Wrangler tests.

``today`` is pinned to 2025-09-04 throughout. With an April fiscal start that day sits in
FY2026 (Apr 2025 - Mar 2026) and in the *second* fiscal quarter, which is what makes it a
useful anchor: a bare "Q1" resolving to April 2025 proves the current fiscal year is used,
and "this quarter" resolving to July proves the quarter grid independently.

The library reads bare periods on the calendar by default. Most tests here read them on
the fiscal calendar instead (``CFG``), because that is the case with the most to get wrong.

Cases marked REGRESSION reproduce a specific defect in the predecessor module.
"""

from __future__ import annotations

from datetime import date

import pytest

from date_wrangler import (
    Basis,
    DateOrder,
    FiscalCalendar,
    Grain,
    Mod,
    WranglerConfig,
    diagnose,
    parse,
    parse_one,
    substitute,
)

TODAY = date(2025, 9, 4)
CFG = WranglerConfig(bare_period_basis=Basis.FISCAL)  # April fiscal start, bare periods fiscal


def rng(text: str, cfg: WranglerConfig = CFG):
    """The single range parsed from ``text``, as a (start, end) tuple."""
    matches = parse(text, today=TODAY, config=cfg)
    assert len(matches) == 1, f"expected exactly one match in {text!r}, got {len(matches)}"
    r = matches[0].range
    return r.start, r.end


def ranges(text: str, cfg: WranglerConfig = CFG):
    return [(m.range.start, m.range.end) for m in parse(text, today=TODAY, config=cfg)]


# ---------------------------------------------------------------------------
# Fiscal periods
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    "text,expected",
    [
        ("Q1 FY25", (date(2024, 4, 1), date(2024, 7, 1))),
        ("Q1 2024", (date(2023, 4, 1), date(2023, 7, 1))),
        ("H1 FY25", (date(2024, 4, 1), date(2024, 10, 1))),
        ("FY24", (date(2023, 4, 1), date(2024, 4, 1))),
        ("FY2024-25", (date(2024, 4, 1), date(2025, 4, 1))),
        ("third month of fy24", (date(2023, 6, 1), date(2023, 7, 1))),
    ],
)
def test_fiscal_periods(text, expected):
    assert rng(text) == expected


def test_bare_quarter_uses_the_current_fiscal_year():
    """REGRESSION: a bare Q1 defaulted to today.year read as a fiscal label, so from
    April to December it named the fiscal year that had already ended."""
    assert rng("Q1") == (date(2025, 4, 1), date(2025, 7, 1))
    assert rng("H1") == (date(2025, 4, 1), date(2025, 10, 1))
    assert rng("twelfth month") == (date(2026, 3, 1), date(2026, 4, 1))


def test_cy_marker_forces_the_calendar_basis():
    """REGRESSION: the fy/cy test required a trailing word boundary, which "cy2024" has
    not, so every CY token silently fell through to the fiscal default."""
    assert rng("CY2024") == (date(2024, 1, 1), date(2025, 1, 1))
    assert parse("CY2024", today=TODAY)[0].range.basis is Basis.CALENDAR


def test_quarter_index_is_not_taken_from_the_year():
    """REGRESSION: ``q(?:tr)?\\s*(\\d)`` matched the "2" of "qtr 2024", so "1st qtr 2024"
    and "3rd qtr 2019" both resolved to Q2."""
    assert rng("1st qtr 2024") == (date(2023, 4, 1), date(2023, 7, 1))
    assert rng("first qtr 2024") == (date(2023, 4, 1), date(2023, 7, 1))
    assert rng("3rd qtr 2019") == (date(2018, 10, 1), date(2019, 1, 1))


def test_two_digit_years_use_the_pivot():
    """REGRESSION: every two-digit year mapped to 20xx, so FY99 meant 2099."""
    assert rng("fy99") == (date(1998, 4, 1), date(1999, 4, 1))
    assert rng("fy24") == (date(2023, 4, 1), date(2024, 4, 1))


def test_bare_year_follows_year_basis():
    """No FY or CY on it, so year_basis decides -- calendar by default, fiscal on request."""
    assert rng("2024", WranglerConfig()) == (date(2024, 1, 1), date(2025, 1, 1))
    assert rng("2024", WranglerConfig(year_basis=Basis.FISCAL)) == (
        date(2023, 4, 1),
        date(2024, 4, 1),
    )


# ---------------------------------------------------------------------------
# Relative periods
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    "text,expected",
    [
        ("this month", (date(2025, 9, 1), date(2025, 10, 1))),
        ("this quarter", (date(2025, 7, 1), date(2025, 10, 1))),
        ("this year", (date(2025, 4, 1), date(2026, 4, 1))),
        ("last month", (date(2025, 8, 1), date(2025, 9, 1))),
        ("last 3 months", (date(2025, 6, 1), date(2025, 9, 1))),
        ("next 2 quarters", (date(2025, 10, 1), date(2026, 4, 1))),
        ("last year", (date(2024, 4, 1), date(2025, 4, 1))),
        ("next cy", (date(2026, 1, 1), date(2027, 1, 1))),
        ("this week", (date(2025, 9, 1), date(2025, 9, 8))),
        ("last week", (date(2025, 8, 25), date(2025, 9, 1))),
        ("last 7 days", (date(2025, 8, 28), date(2025, 9, 4))),
        ("yesterday", (date(2025, 9, 3), date(2025, 9, 4))),
        ("today", (date(2025, 9, 4), date(2025, 9, 5))),
        ("tomorrow", (date(2025, 9, 5), date(2025, 9, 6))),
    ],
)
def test_relative_periods(text, expected):
    assert rng(text) == expected


def test_ago_names_one_period_not_a_span():
    """REGRESSION: "N units ago" was routed through the "last N units" handler, so
    "3 months ago" returned a three month span and "eleven months ago" returned a year."""
    assert rng("3 months ago") == (date(2025, 6, 1), date(2025, 7, 1))
    assert rng("eleven months ago") == (date(2024, 10, 1), date(2024, 11, 1))


def test_twelve_is_a_cardinal():
    """REGRESSION: NUMBER_WORDS held 'twelfth' (an ordinal) and lacked 'twelve'."""
    assert rng("twelve months ago") == (date(2024, 9, 1), date(2024, 10, 1))


def test_zero_count_is_reported_not_inverted():
    """REGRESSION: "last 0 months" produced a range whose end preceded its start."""
    matches, diags = diagnose("last 0 months", today=TODAY)
    assert matches == []
    assert any("at least 1" in d.reason for d in diags)


@pytest.mark.parametrize(
    "text", ["¼q", "x½q", "½ calls tomorrow morning", "Q1 – Q3 ¼ and calls tomorrow morning"]
)
def test_diagnostic_spans_index_the_text_as_given(text):
    """REGRESSION: diagnostics kept offsets into the normalised text, where "¼" is three
    characters, so a span could run past the end of the caller's string."""
    _, diags = diagnose(text, today=TODAY, config=CFG)
    assert diags
    for d in diags:
        lo, hi = d.span
        assert 0 <= lo <= hi <= len(text)
        assert text[lo:hi] == d.text


# ---------------------------------------------------------------------------
# To-date
# ---------------------------------------------------------------------------


def test_to_date_includes_today():
    assert rng("ytd") == (date(2025, 4, 1), date(2025, 9, 5))
    assert rng("mtd") == (date(2025, 9, 1), date(2025, 9, 5))
    assert rng("qtd") == (date(2025, 7, 1), date(2025, 9, 5))


def test_last_ytd_is_the_same_window_a_year_earlier():
    """REGRESSION: "last YTD" returned the whole prior fiscal year, so a five month
    year-to-date figure was compared against a twelve month one."""
    assert rng("last ytd") == (date(2024, 4, 1), date(2024, 9, 5))


# ---------------------------------------------------------------------------
# Absolute dates
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    "text,expected",
    [
        ("2024-03-15", date(2024, 3, 15)),
        ("15 January 2024", date(2024, 1, 15)),
        ("15 jan 2024", date(2024, 1, 15)),
        ("31 March 2024", date(2024, 3, 31)),
    ],
)
def test_absolute_dates(text, expected):
    assert rng(text) == (expected, date.fromordinal(expected.toordinal() + 1))


def test_day_of_month_is_not_read_as_a_year():
    """REGRESSION: the year pattern accepted any 2-4 digit run, so "january 15, 2024"
    resolved to January 2015."""
    start, end = rng("january 15, 2024")
    assert start == date(2024, 1, 15)
    assert end == date(2024, 1, 16)


def test_numeric_date_order_is_configurable():
    dmy = WranglerConfig(date_order=DateOrder.DMY)
    mdy = WranglerConfig(date_order=DateOrder.MDY)
    assert rng("03/04/2024", dmy)[0] == date(2024, 4, 3)
    assert rng("03/04/2024", mdy)[0] == date(2024, 3, 4)
    # A component above 12 can only be a day, whatever the setting says.
    assert rng("25/04/2024", mdy)[0] == date(2024, 4, 25)


# ---------------------------------------------------------------------------
# Ranges
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    "text,expected",
    [
        ("Q1 to Q2", (date(2025, 4, 1), date(2025, 10, 1))),
        ("Q1 to Q2 FY24", (date(2023, 4, 1), date(2023, 10, 1))),
        ("from Jan 2024 to Mar 2024", (date(2024, 1, 1), date(2024, 4, 1))),
        ("FY24 to FY25", (date(2023, 4, 1), date(2025, 4, 1))),
        ("2023 to 2024", (date(2022, 4, 1), date(2024, 4, 1))),  # FY2023 to FY2024
    ],
)
def test_ranges(text, expected):
    assert rng(text) == expected


@pytest.mark.parametrize(
    "connector", ["to", "through", "thru", "until", "till", "upto", "-", "–", "—"]
)
def test_connector_vocabulary(connector):
    """REGRESSION: only to/and/- were connectors; everything else produced two separate
    matches that read as garbage, and Word turns "-" into an en dash on sight. "and" is
    not one of them: it lists periods rather than spanning them."""
    assert rng(f"Q1 {connector} Q2") == (date(2025, 4, 1), date(2025, 10, 1))


def test_range_endpoints_share_one_basis():
    """REGRESSION: "Q1 to Q2 of 2024" resolved its first endpoint fiscally and its second
    on the calendar, producing a fifteen month span."""
    assert rng("Q1 to Q2 of 2024") == (date(2023, 4, 1), date(2023, 10, 1))


def test_ranges_wrap_across_a_year_boundary():
    assert rng("Nov to Feb") == (date(2025, 11, 1), date(2026, 3, 1))
    assert rng("Q4 to Q1") == (date(2026, 1, 1), date(2026, 7, 1))


def test_between_is_consumed_into_the_match():
    (start, end), = ranges("How much did we book between April and September 2024?")
    assert (start, end) == (date(2024, 4, 1), date(2024, 10, 1))


# ---------------------------------------------------------------------------
# Comparisons and lists must not become ranges
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    "text",
    [
        "compare Q1 2024 to Q1 2025",
        "Q1 2024 vs Q1 2025",
        "Q1 2024 versus Q1 2025",
        "Q1 2024 against Q1 2025",
        "Q1 2024 compared with Q1 2025",
    ],
)
def test_comparisons_stay_two_matches(text):
    """REGRESSION: "compare Q1 2024 to Q1 2025" merged both comparands into one fifteen
    month span -- the most damaging behaviour for an analytics front end."""
    assert len(parse(text, today=TODAY)) == 2


def test_lists_stay_separate_and_share_a_year():
    """REGRESSION: "Q1, Q2 and Q3" read the trailing "and" as a range connector and
    merged the last two; "Jan, Feb, Mar 2024" resolved each month to a different year."""
    assert len(ranges("Q1, Q2 and Q3")) == 3
    assert ranges("Jan, Feb, Mar 2024") == [
        (date(2024, 1, 1), date(2024, 2, 1)),
        (date(2024, 2, 1), date(2024, 3, 1)),
        (date(2024, 3, 1), date(2024, 4, 1)),
    ]


def test_and_lists_a_plain_pair_and_between_spans_it():
    assert ranges("Q1 and Q2") == [
        (date(2025, 4, 1), date(2025, 7, 1)),
        (date(2025, 7, 1), date(2025, 10, 1)),
    ]
    assert rng("between Q1 and Q2") == (date(2025, 4, 1), date(2025, 10, 1))


# ---------------------------------------------------------------------------
# Open-ended ranges and modifiers
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    "text,start,end,mod",
    [
        ("since April 2024", date(2024, 4, 1), None, Mod.SINCE),
        ("from Q1 onwards", date(2025, 4, 1), None, Mod.SINCE),
        ("after FY24", date(2024, 4, 1), None, Mod.AFTER),
        ("up to March 2024", None, date(2024, 4, 1), Mod.UNTIL),
        ("till March 2024", None, date(2024, 4, 1), Mod.UNTIL),
        ("before 2024", None, date(2023, 4, 1), Mod.BEFORE),  # before FY2024 begins
        ("prior to Q3", None, date(2025, 10, 1), Mod.BEFORE),
    ],
)
def test_open_ended_ranges(text, start, end, mod):
    r = parse_one(text, today=TODAY, config=CFG).range
    assert (r.start, r.end, r.mod) == (start, end, mod)
    assert not r.is_bounded


def test_until_includes_the_period_and_before_excludes_it():
    assert parse_one("until March 2024", today=TODAY).range.end == date(2024, 4, 1)
    assert parse_one("before March 2024", today=TODAY).range.end == date(2024, 3, 1)


def test_as_of_is_a_single_day():
    r = parse_one("as of March 2024", today=TODAY).range
    assert (r.start, r.end, r.grain, r.mod) == (
        date(2024, 3, 31), date(2024, 4, 1), Grain.DAY, Mod.AS_OF,
    )


def test_open_end_stays_none_until_the_caller_clamps():
    r = parse_one("since April 2024", today=TODAY).range
    assert r.end is None
    assert r.sql("d") == "d >= '2024-04-01'"
    assert r.clamp(hi=date(2025, 9, 5)).end == date(2025, 9, 5)


# ---------------------------------------------------------------------------
# Precision on running prose
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    "text",
    [
        "the march on Washington",
        "my august colleague",
        "a may-december romance",
        "Augusta and Marchetti",
        "show me the top 5 customers",
        "he said may be so",
    ],
)
def test_prose_does_not_produce_dates(text):
    assert parse(text, today=TODAY) == []


@pytest.mark.parametrize(
    "text", ["sales in March", "revenue for March", "March", "from Jan to Mar"]
)
def test_cued_months_still_parse(text):
    assert parse(text, today=TODAY) != []


def test_strictness_settings():
    greedy = WranglerConfig(strictness="greedy")
    strict = WranglerConfig(strictness="strict")
    assert parse("the march on Washington", today=TODAY, config=greedy) != []
    assert parse("sales in March", today=TODAY, config=strict) == []
    assert parse("sales in Q1", today=TODAY, config=strict) != []


# ---------------------------------------------------------------------------
# Month words used as people's names
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    "text",
    [
        # A title in front.
        "sales for Dr. June Patel",
        "the report of Ms May Chen",
        # A surname behind. These all carry a cue, which a name has to beat.
        "sales by June Patel",
        "revenue for May Chen",
        "the numbers from April Okonkwo",
        # A possessive over a noun no month owns.
        "in June's laptop",
        "for May's handover notes",
        # A verb only people perform.
        "for June said otherwise",
        "of April joined the team",
    ],
)
def test_names_beat_cues(text):
    assert parse(text, today=TODAY) == []


@pytest.mark.parametrize(
    "text",
    [
        # The same shapes, but the noun belongs to a month.
        "March's figures",
        "June's revenue",
        "the June Quarter results",
        # Copulas read fine either way and must not be treated as person verbs.
        "sales in June was strong",
        "revenue for March is up",
        "spend in May will rise",
        # An ordinary cued month, unchanged.
        "sales in March",
        "revenue for June",
    ],
)
def test_months_survive_the_name_heuristic(text):
    assert parse(text, today=TODAY) != []


@pytest.mark.parametrize(
    "text,start",
    [
        ("the March figures", date(2025, 3, 1)),
        ("the June numbers were late", date(2025, 6, 1)),
        ("May results", date(2025, 5, 1)),
        ("April revenue", date(2025, 4, 1)),
    ],
)
def test_trailing_noun_is_a_cue(text, start):
    """REGRESSION: "the March figures" found nothing -- "the" is no cue, but "figures" is."""
    found = parse(text, today=TODAY)
    assert found and found[0].range.start == start


@pytest.mark.parametrize(
    "text",
    [
        "it may report a loss",         # modal verb, not May
        "they may forecast a rise",
        "we march numbers up the hill",  # nonsense, but lowercase and so not a date
    ],
)
def test_trailing_cue_requires_a_capital(text):
    assert parse(text, today=TODAY) == []


def test_greedy_ignores_the_name_heuristic():
    """greedy means "every month name is a date" -- the escape hatch stays absolute."""
    greedy = WranglerConfig(strictness="greedy")
    assert parse("sales by June Patel", today=TODAY, config=greedy) != []


# ---------------------------------------------------------------------------
# Spans, substitution and robustness
# ---------------------------------------------------------------------------


def test_spans_index_the_original_string():
    text = "revenue for Q1 FY25 please"
    m = parse_one(text, today=TODAY)
    assert text[m.span[0] : m.span[1]] == m.text == "Q1 FY25"


@pytest.mark.parametrize(
    "text",
    ["Q1 2024", "q1 ‘24", "Q1 2024​", "café sales in Q1 2024", "Q1 – Q2"],
)
def test_spans_survive_unicode_normalisation(text):
    for m in parse(text, today=TODAY):
        assert text[m.span[0] : m.span[1]] == m.text


def test_substitute_replaces_only_the_matched_phrase():
    """REGRESSION: patterns swallowed neighbouring filler, so "sales report of Q1" came
    back as "sales <range>" with "report" deleted."""
    out = substitute("sales report of Q1", today=TODAY)
    assert "report" in out
    assert "Q1" not in out


def test_substitute_output_does_not_re_match_itself():
    """REGRESSION: the output began "period from ...", which the wrangler then matched in
    its own result, so re-running grew "period period period from ..."."""
    once = substitute("q1 2024", today=TODAY)
    assert substitute(once, today=TODAY) == once


# ---------------------------------------------------------------------------
# substitute(keep_text=True): the phrase, then its dates in brackets
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    "text,expected",
    [
        ("sales of Q4", "sales of Q4 (January 2026 to March 2026)"),
        ("revenue last week", "revenue last week (25 August 2025 to 31 August 2025)"),
        ("since April 2024", "since April 2024 (April 2024 onwards)"),
        ("03/04/2024", "03/04/2024 (3 April 2024)"),  # shows which way it was read
        ("Q1 vs Q2", "Q1 (April 2025 to June 2025) vs Q2 (July 2025 to September 2025)"),
    ],
)
def test_keep_text_puts_the_dates_after_the_phrase(text, expected):
    assert substitute(text, today=TODAY, config=CFG, keep_text=True) == expected


def test_keep_text_is_off_by_default():
    assert substitute("sales of Q4", today=TODAY, config=CFG) == (
        "sales of January 2026 to March 2026"
    )


def test_keep_text_uses_the_formatter_for_the_dates():
    from date_wrangler import make_formatter

    out = substitute(
        "sales of Q4", today=TODAY, config=CFG, keep_text=True,
        formatter=make_formatter(date_format="%b-%Y"),
    )
    assert out == "sales of Q4 (Jan-2026 to Mar-2026)"


@pytest.mark.parametrize("text", ["March 2024", "15 March 2024", "sales for March 2024"])
def test_keep_text_does_not_repeat_a_phrase_that_already_says_it(text):
    """"March 2024 (March 2024)" adds nothing to read."""
    assert substitute(text, today=TODAY, keep_text=True) == text


@pytest.mark.parametrize(
    "text",
    ["sales of Q4", "sales 15 Q1", "compare Q1 2024 to Q1 2025", "Q1 2024 versus Q1 2025",
     "last week vs this week", "revenue Q1 and Q3", "since April 2024", "sales (Q4)"],
)
def test_keep_text_twice_is_keep_text_once(text):
    """A second pass must not stack a second pair of brackets -- not with the same day, and
    not on a later day either, when the phrase would now read differently."""
    once = substitute(text, today=TODAY, config=CFG, keep_text=True)
    assert substitute(once, today=TODAY, config=CFG, keep_text=True) == once
    assert substitute(once, today=date(2027, 5, 1), keep_text=True) == once


def test_keep_text_leaves_the_neighbouring_number_alone():
    """Replacing "Q1" in "sales 15 Q1" can fuse "15" with the inserted month; keeping the
    phrase cannot, because the phrase is still there."""
    assert substitute("sales 15 Q1", today=TODAY, config=CFG, keep_text=True) == (
        "sales 15 Q1 (April 2025 to June 2025)"
    )


def test_keep_text_still_declines_a_flagged_match():
    assert substitute("calls tomorrow morning", today=TODAY, keep_text=True) == (
        "calls tomorrow morning"
    )


def test_keep_text_annotates_each_period_of_a_list():
    assert substitute("revenue Q1 and Q3", today=TODAY, config=CFG, keep_text=True) == (
        "revenue Q1 (April 2025 to June 2025) and Q3 (October 2025 to December 2025)"
    )


def test_a_comparison_does_not_reach_inside_brackets():
    """"compare ... to" makes a plain "to" a comparison, but not one inside brackets: there
    "January 2024 to March 2024" is one span, and a bracket closed before the period does
    not stop a comparison either."""
    found = parse("compare Q1 2024 (January 2024 to March 2024) to Q1 2025", today=TODAY)
    assert [m.text for m in found] == ["Q1 2024", "January 2024 to March 2024", "Q1 2025"]
    assert len(parse("compare sales (net) in Q1 to Q2", today=TODAY)) == 2


def test_output_is_locale_independent():
    """REGRESSION: strftime('%B') honours LC_TIME, so an unrelated setlocale elsewhere in
    the process changed "June" to "Juni"."""
    import locale

    baseline = substitute("q1 2024", today=TODAY)
    for name in ("de_DE.UTF-8", "de_DE", "German_Germany"):
        try:
            locale.setlocale(locale.LC_TIME, name)
        except locale.Error:
            continue
        try:
            assert substitute("q1 2024", today=TODAY) == baseline
        finally:
            locale.setlocale(locale.LC_TIME, "C")
        break


@pytest.mark.parametrize(
    "text", ["", "   ", "5000 years ago", "99999 months ago", "next 9999 years", "no dates here"]
)
def test_never_raises_on_hostile_input(text):
    assert isinstance(parse(text, today=TODAY), list)


def test_rejects_non_string_input():
    with pytest.raises(TypeError):
        parse(None, today=TODAY)  # type: ignore[arg-type]


def test_diagnose_separates_nothing_there_from_could_not_read():
    empty, no_diags = diagnose("show me the top customers", today=TODAY)
    assert (empty, no_diags) == ([], [])
    matches, diags = diagnose("5000 years ago", today=TODAY)
    assert matches == [] and diags


# ---------------------------------------------------------------------------
# Configuration
# ---------------------------------------------------------------------------


def test_fiscal_calendar_is_honoured_per_call():
    us = WranglerConfig(fiscal=FiscalCalendar.us_federal())
    au = WranglerConfig(fiscal=FiscalCalendar.australia())
    assert rng("FY24", us) == (date(2023, 10, 1), date(2024, 10, 1))
    assert rng("FY24", au) == (date(2023, 7, 1), date(2024, 7, 1))
    assert rng("FY24", CFG) == (date(2023, 4, 1), date(2024, 4, 1))


def test_bare_period_basis_is_configurable():
    """Calendar by default; the older setting still turns fiscal on, as it did."""
    assert rng("Q1", WranglerConfig()) == (date(2025, 1, 1), date(2025, 4, 1))
    assert rng("Q1", CFG) == (date(2025, 4, 1), date(2025, 7, 1))


def test_the_default_reads_every_undeclared_period_on_the_calendar():
    """Out of the box, "Q1 2024" is January to March 2024: what most people who write it
    mean. Only a phrase that says fiscal is read on the fiscal calendar."""
    default = WranglerConfig()
    assert default.effective_year_basis is Basis.CALENDAR
    assert rng("Q1 2024", default) == (date(2024, 1, 1), date(2024, 4, 1))
    assert rng("this year", default) == (date(2025, 1, 1), date(2026, 1, 1))
    assert rng("ytd", default) == (date(2025, 1, 1), date(2025, 9, 5))
    assert rng("H1", default) == (date(2025, 1, 1), date(2025, 7, 1))
    assert rng("FY24", default) == (date(2023, 4, 1), date(2024, 4, 1))
    assert rng("fiscal Q1", default) == (date(2025, 4, 1), date(2025, 7, 1))


def test_q1_and_q1_of_year_agree_by_default():
    """The predecessor resolved these a year apart, which was its most surprising
    behaviour. Whatever the configured basis, the two phrasings must match."""
    for cfg in (CFG, WranglerConfig(bare_period_basis=Basis.CALENDAR)):
        assert rng("Q1 2024", cfg) == rng("Q1 of 2024", cfg)


def test_prefilter_never_hides_a_match():
    """The fast reject path must not be able to drop something the scanner would find."""
    from date_wrangler.wrangler import _SCANNER, _might_hold_a_date

    texts = (
        "Q1", "march", "last week", "ytd", "2024-01-01", "h1", "first quarter",
        "weekend", "EOM", "COB Friday", "the 1990s", "mid-March", "Mar-24",
        "15-Mar-2024", "a fortnight ago", "the 15th", "in 3 days", "TTM",
    )
    for text in texts:
        if _SCANNER.search(text):
            assert _might_hold_a_date(text), f"prefilter would drop {text!r}"


def test_every_rule_opens_with_a_word_boundary():
    """The scanner checks \\b once, ahead of the whole alternation, instead of once per rule
    at every position -- about a third of scanning time. That is only the same pattern if
    every rule opens with \\b itself; one that did not would silently stop matching
    anywhere a boundary is absent."""
    from date_wrangler.rules import RULES

    for rule in RULES:
        if rule.pattern is not None:  # the rest are read from tokens
            assert rule.pattern.startswith(r"\b"), f"rule {rule.name!r} must open with \\b"


def test_rules_without_a_pattern_are_exactly_the_ones_the_token_reader_returns():
    """A rule with no pattern holds a place in the order for a date the token reader finds.
    One the reader never returns would be a rule nothing reads, and a name the reader
    returns that is not in RULES would have no place in the order at all."""
    import re
    from pathlib import Path

    from date_wrangler import tokens
    from date_wrangler.rules import RULES

    source = Path(tokens.__file__).read_text("utf-8")
    returned = set(re.findall(r'"(\w+)", (?:Spec\(|spec, |parts, )', source))
    assert {r.name for r in RULES if r.pattern is None} == returned


def test_the_factored_scanner_finds_exactly_what_the_rules_do():
    """Belt and braces for the above: the shared \\b and each rule's first-character guard
    change speed, never matches. Checked against the rules as written, over every phrase
    the format catalogue, the snapshot and the real requests hold."""
    import re
    import sys
    from pathlib import Path

    from date_wrangler.rules import RULES
    from date_wrangler.wrangler import _SCANNER, _SCANNER_CS

    sys.path.insert(0, str(Path(__file__).parent))
    import test_formats
    import test_snapshot

    plain = re.compile(
        "|".join(f"(?P<{r.name}>{r.pattern})" for r in RULES if r.pattern is not None),
        re.IGNORECASE,
    )
    texts = [
        "sales for Q1 FY25 compared with last year", "since March 2024", "2024-03-15T14:30Z",
        "the first week of April", "1-15 March", "six months to June 2024", "Q3'24 and 2024-Q3",
        "on or before 31 March", "this year and Q1", "week 42, 2026", "5 business days ago",
        "no date here at all", "a 2h drive and 3 days to March", "٢٠٢٤-03-15", "MARCH 2024",
    ]
    texts += [p for _, _, _, cases in test_formats.SECTIONS for p, _ in cases]
    texts += test_formats._bank_lines() + test_snapshot.PHRASES
    for text in texts:
        want = [(m.span(), m.lastgroup) for m in plain.finditer(text)]
        assert [(m.span(), m.lastgroup) for m in _SCANNER.finditer(text)] == want, text
        if text.isascii():
            low = text.lower()
            assert [(m.span(), m.lastgroup) for m in _SCANNER_CS.finditer(low)] == want, text


def test_trying_each_rule_where_it_can_open_finds_what_the_scanner_does():
    """The rules tried one by one, only where a word opens the way each can, find what the
    one alternation finds, rule for rule and place for place. A rule's openings are worked
    out from its pattern, so one they missed would be a date quietly lost; this holds them
    over every phrase the catalogue, the snapshot, the join sweep and the requests hold."""
    import sys
    from pathlib import Path

    from date_wrangler.normalize import normalize
    from date_wrangler.wrangler import _SCANNER_CS, _next_rule

    sys.path.insert(0, str(Path(__file__).parent))
    import test_formats
    import test_join_sweep
    import test_snapshot

    texts = [p for _, _, _, cases in test_formats.SECTIONS for p, _ in cases]
    texts += test_formats._bank_lines() + test_snapshot.PHRASES
    texts += [c[0] for c in test_join_sweep._cases()]
    texts += ["the 2h drive", "pre-2012", ">= 2024-03-15", "w.e.f. 1 April 2024", "-", "1"]
    for text in texts:
        low = normalize(text).text.lower()
        if not low.isascii():
            continue
        want = [(m.start(), m.end(), m.lastgroup) for m in _SCANNER_CS.finditer(low)]
        got, pos = [], 0
        while (hit := _next_rule(low, pos, len(low) + 1)) is not None:
            got.append(hit)
            pos = hit[1]
        assert got == want, text


def test_stopping_at_a_month_name_date_changes_no_match():
    """_scan's last branch, _hop, only lets the scanner stop at a date the token reader
    takes instead of working through it. Held to the plain scanner taking turns with the
    reader -- what _scan did without it -- over every phrase the catalogue, the snapshot,
    the join sweep and the real requests hold, on both bases."""
    import sys
    from pathlib import Path

    from date_wrangler.tokens import Reader
    from date_wrangler.wrangler import (
        _ORDER,
        _SCANNER,
        _SCANNER_CS,
        Diagnostic,
        _Raw,
        _read_match,
        _scan,
    )

    sys.path.insert(0, str(Path(__file__).parent))
    import test_formats
    import test_join_sweep
    import test_snapshot

    def plain(text: str, cfg: WranglerConfig, diags: list[Diagnostic]) -> list[_Raw]:
        target, scanner = (text.lower(), _SCANNER_CS) if text.isascii() else (text, _SCANNER)
        reader = Reader(text, cfg)
        out: list[_Raw] = []
        pos = 0
        m, d = scanner.search(target, pos), reader.next_date(pos)
        while m is not None or d is not None:
            if d is not None and (
                m is None
                or d[2] < m.start()
                or (d[2] == m.start() and _ORDER[d[0]] < _ORDER[m.lastgroup or ""])
            ):
                name, spec, lo, hi, reason = d
                if isinstance(spec, list):
                    out.extend(_Raw(name, s, s_lo, s_hi) for s, s_lo, s_hi in spec)
                elif spec is not None:
                    out.append(_Raw(name, spec, lo, hi))
                else:
                    diags.append(Diagnostic(text[lo:hi], (lo, hi), name, reason or ""))
                pos = hi
            else:
                assert m is not None
                pos = m.end()
                _read_match(m.lastgroup or "", m.start(), m.end(), text, cfg, out, diags)
            if m is not None and m.start() < pos:
                m = scanner.search(target, pos)
            if d is not None and d[2] < pos:
                d = reader.next_date(pos)
        return out

    texts = [p for _, _, _, cases in test_formats.SECTIONS for p, _ in cases]
    texts += test_formats._bank_lines() + test_snapshot.PHRASES
    texts += [c[0] for c in test_join_sweep._cases()]
    texts += ["15 March 2024 and Q3", "March 15 to 20", "last March", "Mar-24 since 2020",
              "the 15th of MARCH, 2024", "2024 March", "15 mars 2024", "May I ask", "Ü 15 März"]
    for cfg in (WranglerConfig(), WranglerConfig(year_basis=Basis.FISCAL)):
        for text in texts:
            want_diags: list[Diagnostic] = []
            got_diags: list[Diagnostic] = []
            want = [(r.rule, r.start, r.end, r.spec) for r in plain(text, cfg, want_diags)]
            got = [(r.rule, r.start, r.end, r.spec) for r in _scan(text, cfg, got_diags)]
            assert got == want, text
            assert got_diags == want_diags, text


def test_spec_copies_are_what_dataclasses_replace_makes():
    """Spec.with_ copies field by field, for speed. That is only the same as
    dataclasses.replace while Spec checks nothing on construction; a __post_init__ added
    later would be skipped by every copy."""
    from dataclasses import fields, replace

    from date_wrangler.spec import Kind, Spec

    assert not hasattr(Spec, "__post_init__")
    spec = Spec(Kind.ABS_QUARTER, year=2024, index=3)
    for field in fields(Spec):
        value = getattr(Spec(Kind.ABS_DAY, year=1, month=1, day=1), field.name)
        assert spec.with_(**{field.name: value}) == replace(spec, **{field.name: value})
    with pytest.raises(TypeError):
        spec.with_(no_such_field=1)


def test_a_remembered_reading_is_the_configurations_own():
    """Rules read a fragment once per configuration. "Q3 2024-25" is a quarter on a fiscal
    basis and refused on a calendar one; remembering either must not hand it to the other."""
    from date_wrangler.wrangler import _READINGS

    _READINGS.clear()
    calendar, fiscal = WranglerConfig(), WranglerConfig(year_basis=Basis.FISCAL)
    for _ in range(2):
        found, diags = diagnose("Q3 2024-25", today=TODAY, config=calendar)
        assert found == [] and diags
        assert rng("Q3 2024-25", fiscal) == (date(2024, 10, 1), date(2025, 1, 1))


def test_equal_configurations_share_their_readings():
    """A caller that builds its configuration per request -- a web handler, the tool, the
    MCP server -- reads with the same settings each time. Keyed by the object, each copy
    started an empty memory; keyed by its settings, they share one."""
    from date_wrangler.wrangler import _READINGS

    _READINGS.clear()
    parse("Q1 2024", today=TODAY, config=WranglerConfig(week_starts_on=6))
    parse("Q1 2024", today=TODAY, config=WranglerConfig(week_starts_on=6))
    assert len(_READINGS) == 1
    parse("Q1 2024", today=TODAY, config=WranglerConfig(week_starts_on=0))
    assert len(_READINGS) == 2


def test_an_emptied_memory_is_not_handed_back():
    """The configuration used last is found without hashing it. Emptying the memory must
    forget that too, or the same object would be handed what was thrown away."""
    from date_wrangler.wrangler import _READINGS

    cfg = WranglerConfig()
    parse("Q1 2024", today=TODAY, config=cfg)
    assert _READINGS.of(cfg)
    _READINGS.clear()
    assert _READINGS.of(cfg) == {}


def test_remembered_readings_are_bounded():
    """A caller may make a configuration per request, and text is unbounded: neither may
    grow the memory without limit."""
    from date_wrangler.wrangler import _MAX_CONFIGS, _MAX_READINGS, _READINGS

    _READINGS.clear()
    cfg = WranglerConfig()
    for year in range(1000, 1000 + _MAX_READINGS + 200):
        parse(f"Q1 {year}", today=TODAY, config=cfg)
    assert all(len(readings) <= _MAX_READINGS for readings in _READINGS.values())
    for k in range(_MAX_CONFIGS * 3):
        parse("Q1 2024", today=TODAY, config=WranglerConfig(two_digit_pivot=k))
    assert len(_READINGS) <= _MAX_CONFIGS


def test_a_warm_memory_gives_the_same_answers_as_a_cold_one():
    import sys
    from pathlib import Path

    from date_wrangler.wrangler import _READINGS

    sys.path.insert(0, str(Path(__file__).parent))
    import test_formats

    texts = [p for _, _, _, cases in test_formats.SECTIONS for p, _ in cases]
    texts += test_formats._bank_lines()

    def answers():
        out = []
        for text in texts:
            found, diags = diagnose(text, today=TODAY, config=CFG)
            out.append(([m.to_dict() for m in found], [(d.span, d.rule, d.reason) for d in diags]))
        return out

    _READINGS.clear()
    cold = answers()
    assert answers() == cold


def test_both_scanners_accept_the_same_fragments():
    """_scan lowers ASCII text and uses the case-sensitive pattern, which is only valid
    while every rule pattern is written in lower case. A new rule with a literal capital
    would match under IGNORECASE and silently stop matching on the fast path."""
    import re

    from date_wrangler.rules import RULES
    from date_wrangler.wrangler import _SCANNER, _SCANNER_CS

    for rule in RULES:
        if rule.pattern is None:
            continue  # read from tokens, which lower each word themselves
        # Capitals inside an escape (\b, \d, \W...) are the escape, not a literal.
        literal = re.sub(r"\\.", "", rule.pattern)
        assert not re.search(r"[A-Z]", literal), (
            f"rule {rule.name!r} has a literal capital in its pattern; "
            "_scan's lowered fast path would never match it"
        )

    samples = [
        "Q1 FY25", "MARCH 2024", "March 2024", "march 2024", "15-MAR-2024",
        "TTM", "ttm", "EOM", "Last Monday", "NEXT WEEK", "2024-03-15",
        "First Half Of March", "the 1990s", "Mar-24",
    ]
    for text in samples:
        ci = [(m.start(), m.end(), m.lastgroup) for m in _SCANNER.finditer(text)]
        cs = [(m.start(), m.end(), m.lastgroup) for m in _SCANNER_CS.finditer(text.lower())]
        assert ci == cs, f"scanners disagree on {text!r}: {ci} vs {cs}"


def test_lowering_ascii_preserves_length():
    """The fast path relies on offsets surviving .lower(), which holds for ASCII only."""
    for i in range(128):
        assert len(chr(i).lower()) == 1
    # A counter-example from outside ASCII, which is why the fast path is guarded.
    assert len("İ".lower()) == 2


def test_prefilter_agrees_with_the_scanner_on_a_wide_sample():
    """A disagreement here is a silent miss, so check the two against each other rather
    than against a hand-written list."""
    from date_wrangler.wrangler import _SCANNER, _might_hold_a_date

    samples = [
        "", "   ", "hello world", "the quick brown fox", "nothing to see",
        "Q1 FY25", "revenue in March", "2024-03-15T14:30:00Z", "no dates here",
        "he lives on the 3rd floor", "corn on the cob", "version 2024.1",
        "Sun, 15 Mar 2024 14:30:00 +0000", "bake for 30 minutes", "$1,500",
    ]
    for text in samples:
        if _SCANNER.search(text) is not None:
            assert _might_hold_a_date(text), f"prefilter would drop {text!r}"


# ---------------------------------------------------------------------------
# Anchoring "today"
# ---------------------------------------------------------------------------


def _zone(name: str):
    """A ZoneInfo, or skip.

    Windows ships no system timezone database, so `zoneinfo` needs the `tzdata` package
    there. It is declared as a Windows-only dependency; this keeps the suite honest for
    anyone running it without one installed rather than erroring out mid-assertion.
    """
    from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

    try:
        return ZoneInfo(name)
    except ZoneInfoNotFoundError:  # pragma: no cover - platform dependent
        pytest.skip(f"no timezone database available for {name!r}; install tzdata")


def test_today_is_optional():
    """Omitting it must keep working; only determinism is lost, not correctness."""
    assert parse("Q1") != []
    assert parse("Q1", today=None) == parse("Q1")


def test_tz_picks_the_date_in_that_zone():
    """The failure this prevents: a UTC server answering an Asia/Kolkata reader just
    after local midnight is still on the previous date, so "this month" quietly returns
    last month."""
    from datetime import datetime, timezone

    # 2025-08-31 22:00 UTC is already 2025-09-01 03:30 in Kolkata.
    instant = datetime(2025, 8, 31, 22, 0, tzinfo=timezone.utc)
    kolkata = _zone("Asia/Kolkata")

    utc_month = parse_one("this month", today=instant).range
    ist_month = parse_one("this month", today=instant, tz=kolkata).range
    assert utc_month.start == date(2025, 8, 1)
    assert ist_month.start == date(2025, 9, 1)


def test_datetime_is_accepted_wherever_a_date_is():
    from datetime import datetime

    assert rng("Q1") == (
        parse_one("Q1", today=datetime(2025, 9, 4, 13, 30), config=CFG).range.start,
        parse_one("Q1", today=datetime(2025, 9, 4, 13, 30), config=CFG).range.end,
    )


def test_explicit_today_wins_over_tz():
    r = parse_one("this month", today=TODAY, tz=_zone("Pacific/Kiritimati")).range
    assert r.start == date(2025, 9, 1)


def test_naive_datetime_with_tz_is_refused_not_guessed():
    from datetime import datetime

    kolkata = _zone("Asia/Kolkata")
    with pytest.raises(ValueError, match="naive datetime"):
        parse("Q1", today=datetime(2025, 9, 4), tz=kolkata)


def test_bad_today_type_is_rejected():
    with pytest.raises(TypeError):
        parse("Q1", today="2025-09-04")  # type: ignore[arg-type]


# ---------------------------------------------------------------------------
# Compact fiscal-year spellings
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    "text,expected",
    [
        ("Q1FY24", (date(2023, 4, 1), date(2023, 7, 1))),
        ("Q1 FY24", (date(2023, 4, 1), date(2023, 7, 1))),
        ("F.Y. 2024", (date(2023, 4, 1), date(2024, 4, 1))),
        ("fy-24", (date(2023, 4, 1), date(2024, 4, 1))),
        ("C.Y. 2024", (date(2024, 1, 1), date(2025, 1, 1))),
    ],
)
def test_compact_fiscal_spellings(text, expected):
    assert rng(text) == expected


def test_a_bare_year_still_needs_a_space():
    """"Q12024" must not be read as Q1 plus 2024 -- only a marked year may abut."""
    assert parse("Q12024", today=TODAY) == []


# ---------------------------------------------------------------------------
# Reporting shorthand and period-ending phrases
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    "text,expected",
    [
        ("TTM", (date(2024, 9, 1), date(2025, 9, 1))),
        ("LTM", (date(2024, 9, 1), date(2025, 9, 1))),
        ("T12M", (date(2024, 9, 1), date(2025, 9, 1))),
        ("L3M", (date(2025, 6, 1), date(2025, 9, 1))),
    ],
)
def test_trailing_month_shorthand(text, expected):
    assert rng(text) == expected


@pytest.mark.parametrize(
    "text,expected",
    [
        ("quarter ending June 2024", (date(2024, 4, 1), date(2024, 7, 1))),
        ("year ended March 2024", (date(2023, 4, 1), date(2024, 4, 1))),
        ("month ended Jan 2024", (date(2024, 1, 1), date(2024, 2, 1))),
    ],
)
def test_period_ending_covers_the_whole_period(text, expected):
    """Reading only the month out of "quarter ending June 2024" narrows a three month
    figure to one month, silently."""
    assert rng(text) == expected


# ---------------------------------------------------------------------------
# Weekdays
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    "text,expected",
    [
        ("last Monday", date(2025, 9, 1)),
        ("next Friday", date(2025, 9, 5)),
        ("this Tuesday", date(2025, 9, 2)),
        ("Monday", date(2025, 9, 1)),
    ],
)
def test_weekdays(text, expected):
    assert rng(text)[0] == expected


def test_last_and_next_weekday_are_strict():
    """TODAY is a Thursday. "Last Thursday" must be a week ago, not today."""
    assert TODAY.weekday() == 3
    assert rng("last Thursday")[0] == date(2025, 8, 28)
    assert rng("next Thursday")[0] == date(2025, 9, 11)


def test_bare_weekday_needs_a_cue_in_prose():
    assert parse("the monday meeting ran long", today=TODAY) == []
    assert parse("sales on Monday", today=TODAY) != []


# ---------------------------------------------------------------------------
# Output formatting
# ---------------------------------------------------------------------------


def test_formatted_range_has_no_leading_from():
    """"sales report of from April to June" reads as a typo."""
    out = substitute("sales report of Q1", today=TODAY, config=CFG)
    assert out == "sales report of April 2025 to June 2025"


def test_make_formatter_controls_dates_and_structure():
    from date_wrangler import make_formatter

    iso = make_formatter()
    assert substitute("Q1 FY25", today=TODAY, formatter=iso) == "2024-04-01 to 2024-06-30"

    slashes = make_formatter(date_format="%d/%m/%Y", closed="{start} - {end}")
    assert substitute("Q1 FY25", today=TODAY, formatter=slashes) == "01/04/2024 - 30/06/2024"

    bracketed = make_formatter(closed="[{start}, {end}]", single="[{start}]")
    assert substitute("Q1 FY25", today=TODAY, formatter=bracketed) == "[2024-04-01, 2024-06-30]"


def test_make_formatter_inclusive_end_switch():
    from date_wrangler import make_formatter

    inclusive = make_formatter()
    exclusive = make_formatter(inclusive_end=False)
    r = parse_one("Q1 FY25", today=TODAY).range
    assert inclusive(r) == "2024-04-01 to 2024-06-30"
    assert exclusive(r) == "2024-04-01 to 2024-07-01"


def test_make_formatter_handles_open_ranges():
    from date_wrangler import make_formatter

    fmt = make_formatter()
    assert fmt(parse_one("since April 2024", today=TODAY).range) == "2024-04-01 onwards"
    assert fmt(parse_one("up to March 2024", today=TODAY).range) == "up to 2024-03-31"
    assert fmt(parse_one("before CY2024", today=TODAY).range) == "before 2024-01-01"
    assert fmt(parse_one("as of March 2024", today=TODAY).range) == "as of 2024-03-31"


def test_a_plain_callable_still_works_as_a_formatter():
    out = substitute("Q1 FY25", today=TODAY, formatter=lambda r: f"<{r.start}..{r.end})")
    assert out == "<2024-04-01..2024-07-01)"


# ---------------------------------------------------------------------------
# "jan 24": day or year
# ---------------------------------------------------------------------------


def test_a_bare_number_after_a_month_follows_the_setting():
    from date_wrangler import MonthNumber

    as_year = WranglerConfig(month_number=MonthNumber.YEAR)
    # The module's config is fiscal, so January is FY2026's: January 2026.
    assert rng("jan 24") == (date(2026, 1, 24), date(2026, 1, 25))
    assert rng("jan 24", as_year) == (date(2024, 1, 1), date(2024, 2, 1))


@pytest.mark.parametrize("cfg_kind", ["day", "year"])
@pytest.mark.parametrize(
    "text,start,end",
    [
        # A single digit is never a year.
        ("march 3", date(2025, 3, 3), date(2025, 3, 4)),
        # An ordinal suffix is always a day.
        ("jan 24th", date(2025, 1, 24), date(2025, 1, 25)),
        # An apostrophe is always a year.
        ("jan '24", date(2024, 1, 1), date(2024, 2, 1)),
        # Four digits are always a year.
        ("jan 2024", date(2024, 1, 1), date(2024, 2, 1)),
        # Above 31 can only be a year.
        ("jan 87", date(1987, 1, 1), date(1987, 2, 1)),
        # An explicit year makes the other number a day.
        ("january 15, 2024", date(2024, 1, 15), date(2024, 1, 16)),
    ],
)
def test_unambiguous_forms_ignore_the_setting(cfg_kind, text, start, end):
    from date_wrangler import MonthNumber

    cfg = WranglerConfig(
        month_number=MonthNumber.YEAR if cfg_kind == "year" else MonthNumber.DAY
    )
    assert rng(text, cfg) == (start, end)


def test_month_number_year_reads_the_authors_range_correctly():
    """"jan 24-mar 2025" is Jan 2024 to Mar 2025 to anyone writing a finance sheet."""
    from date_wrangler import MonthNumber

    cfg = WranglerConfig(month_number=MonthNumber.YEAR)
    assert rng("jan 24-mar 2025", cfg) == (date(2024, 1, 1), date(2025, 4, 1))


# ---------------------------------------------------------------------------
# "the" belongs to the phrase it introduces
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    "text,expected",
    [
        ("sales for the year 2013", "sales for January 2013 to December 2013"),
        ("sales for the fiscal year 2025", "sales for April 2024 to March 2025"),
        ("sales for the last quarter", "sales for April 2025 to June 2025"),
        ("sales for the first quarter", "sales for January 2025 to March 2025"),
        ("on the 15th of March", "on 15 March 2025"),
    ],
)
def test_the_is_replaced_with_the_phrase_it_introduces(text, expected):
    """REGRESSION: "the" was left outside the match, so replacing gave "sales for the
    January 2013 to December 2013"."""
    assert substitute(text, today=TODAY) == expected


@pytest.mark.parametrize(
    "text,expected",
    [
        ("the March figures", "the March 2025 figures"),
        ("the 15 March meeting", "the 15 March 2025 meeting"),
    ],
)
def test_the_stays_with_the_noun_a_date_describes(text, expected):
    assert substitute(text, today=TODAY) == expected


@pytest.mark.parametrize(
    "text,start,end,mod",
    [
        ("since the last quarter", date(2025, 4, 1), None, Mod.SINCE),
        ("after the first quarter", date(2025, 4, 1), None, Mod.AFTER),
        ("before the last week", None, date(2025, 8, 25), Mod.BEFORE),
        ("up to the previous month", None, date(2025, 9, 1), Mod.UNTIL),
        ("since the year 2013", date(2013, 1, 1), None, Mod.SINCE),
    ],
)
def test_an_open_end_is_read_past_the(text, start, end, mod):
    """REGRESSION: the article hid the prefix, so "since the last quarter" was the closed
    quarter at full confidence -- the opposite of open-ended."""
    r = parse_one(text, today=TODAY).range
    assert (r.start, r.end, r.mod) == (start, end, mod)


@pytest.mark.parametrize(
    "text,start",
    [
        ("from 15 March", date(2025, 3, 15)),
        ("from 15th of March", date(2025, 3, 15)),
        ("from the 15th of March", date(2025, 3, 15)),
        ("from the last day of March", date(2025, 3, 31)),
        ("from the first Monday of March", date(2025, 3, 3)),
    ],
)
def test_from_opens_a_range_before_any_single_day(text, start):
    """REGRESSION: only some spellings of a day counted, so "from 15 March" ran onwards
    while "from 15th of March" was the 15th alone."""
    r = parse_one(text, today=TODAY).range
    assert (r.start, r.end, r.mod) == (start, None, Mod.SINCE)


def test_a_duration_from_a_day_is_flagged_past_the():
    """"two weeks from the 15th" is not the 15th; the article hid the duration."""
    matches, diags = diagnose("two weeks from the 15th", today=TODAY)
    assert matches[0].confidence == 0.5
    assert any("two weeks from" in d.reason for d in diags)


@pytest.mark.parametrize(
    "text",
    ["last 3 hours", "in the last 24 hours", "the past hour", "in 30 minutes", "2 hours ago",
     "an hour ago", "half an hour ago", "next 15 mins", "within the last 24 hours"],
)
def test_hours_get_a_reason_not_silence(text):
    """REGRESSION: "last 3 hours" gave neither a match nor a diagnostic, which looks exactly
    like text with no date in it. It is still not resolved -- the library answers in whole
    days -- but the caller is told why."""
    matches, diags = diagnose(text, today=TODAY)
    assert matches == []
    assert len(diags) == 1
    assert "shorter than a day" in diags[0].reason
    assert diags[0].text.strip() in text


def test_hours_beside_a_date_leave_the_date_alone():
    matches, diags = diagnose("last 3 hours and yesterday", today=TODAY)
    assert [m.text for m in matches] == ["yesterday"]
    assert [d.text for d in diags] == ["last 3 hours"]


@pytest.mark.parametrize("text", ["a 2 hour meeting", "bake for 30 minutes", "last 3 days"])
def test_durations_that_are_not_relative_say_nothing(text):
    assert not any("shorter than a day" in d.reason for d in diagnose(text, today=TODAY)[1])
