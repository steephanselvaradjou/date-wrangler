"""A week beside the month it is in, a weekend of a period, a quarter of a half, and a
month beside a date with its year."""

from __future__ import annotations

from datetime import date

import pytest

from date_wrangler import WranglerConfig, diagnose, parse, substitute

TODAY = date(2026, 12, 29)


def read(text: str) -> list[tuple[str, str, float]]:
    return [(str(m.start), str(m.end), m.confidence) for m in parse(text, today=TODAY)]


@pytest.mark.parametrize(
    "text",
    ["March 2027, week 2", "March 2027 week 2", "March 2027: week 2", "March 2027 - week 2",
     "Mar 2027 wk 2", "week 2, March 2027", "week 2 March 2027", "March 2027 (week 2)"],
)
def test_a_week_beside_a_month_is_the_months(text):
    """REGRESSION: "March 2027, week 2" was the second week of January, at 1.0."""
    assert read(text) == read("week 2 of March 2027") == [("2027-03-08", "2027-03-15", 1.0)]


def test_a_month_with_no_year_is_a_guess():
    assert read("March, week 2") == [("2026-03-08", "2026-03-15", 0.7)]
    assert read("March week 2 sales") == [("2026-03-08", "2026-03-15", 0.7)]


@pytest.mark.parametrize(
    "text", ["March 2027 weeks 2 and 3", "March 2027, week 2 and week 3", "March 2027 week 2 and 3",
             "weeks 2 and 3, March 2027"],
)
def test_weeks_listed_beside_a_month_are_each_the_months(text):
    assert read(text) == [("2027-03-08", "2027-03-15", 1.0), ("2027-03-15", "2027-03-22", 1.0)]


def test_a_run_of_weeks_beside_a_month_is_the_months():
    assert read("March 2027, weeks 2-3") == [("2027-03-08", "2027-03-22", 1.0)]
    assert read("March 2027 weeks 2 to 4") == [("2027-03-08", "2027-03-29", 1.0)]


@pytest.mark.parametrize("text, first", [
    ("week 2, March 8", ("2026-01-05", "2026-01-12", 0.7)),
    ("in week 2 March sales fell", ("2026-01-05", "2026-01-12", 0.7)),
    ("calendar week 2, March 2027", ("2026-01-05", "2026-01-12", 0.7)),
    ("ISO-week 2, March 2027", ("2026-01-05", "2026-01-12", 0.7)),
    ("ISO week 2, March 2027", ("2026-01-05", "2026-01-12", 0.7)),
    ("March 2027, week 10", ("2027-03-01", "2027-04-01", 1.0)),
    ("March 15, week 2", ("2026-03-15", "2026-03-16", 0.7)),
])  # fmt: skip
def test_a_week_that_is_not_the_months_is_not_taken_for_it(text, first):
    assert read(text)[0] == first


def test_a_run_of_weeks_that_goes_back_is_refused():
    matches, diagnostics = diagnose("March 2027, weeks 4-2", today=TODAY)
    assert not matches
    assert "4 is not before 2" in diagnostics[0].reason


@pytest.mark.parametrize("text, start, end, confidence", [
    ("the first weekend of March", "2026-03-07", "2026-03-09", 0.7),
    ("last weekend of March 2027", "2027-03-27", "2027-03-29", 1.0),
    ("the 2nd weekend in June 2026", "2026-06-13", "2026-06-15", 1.0),
    ("last weekend of February 2026", "2026-02-28", "2026-03-02", 1.0),
    ("first weekend of next month", "2027-01-02", "2027-01-04", 1.0),
    ("last year's first weekend", "2025-01-04", "2025-01-06", 1.0),
    ("last month's last weekend", "2026-11-28", "2026-11-30", 1.0),
])  # fmt: skip
def test_a_weekend_of_a_period(text, start, end, confidence):
    """REGRESSION: each was the weekend nearest today, beside the whole period."""
    assert read(text) == [(start, end, confidence)]


@pytest.mark.parametrize(
    "text", ["the first and last weekend of March 2027", "the 1st and 4th weekends of March 2027"],
)
def test_weekends_listed_are_each_read(text):
    assert read(text) == [("2027-03-06", "2027-03-08", 1.0), ("2027-03-27", "2027-03-29", 1.0)]


@pytest.mark.parametrize(
    "text",
    ["2nd-last weekend of March 2027", "the second to last weekend of March 2027",
     "the next to last weekend of March 2027", "penultimate weekend of March 2027"],
)
def test_a_weekend_counted_from_the_end(text):
    """REGRESSION, before release: "2nd-last weekend of the month" ran for sixteen days."""
    assert read(text) == [("2027-03-20", "2027-03-22", 1.0)]


@pytest.mark.parametrize("text, start", [
    ("first weekend of Mar-27", "2027-03-06"),
    ("first week of Jun-25", "2025-06-01"),
    ("first Monday of Jun-25", "2025-06-02"),
])  # fmt: skip
def test_a_year_joined_to_the_month_by_a_dash_is_kept(text, start):
    """REGRESSION: "first week of Jun-25" was this June's."""
    assert [(s, c) for s, _, c in read(text)] == [(start, 1.0)]


def test_a_half_with_a_two_digit_year_is_not_read_without_it():
    assert read("first quarter of H2-25")[0][2] == 0.5
    assert read("last quarter of H1-25") == []


@pytest.mark.parametrize("text, span", [
    ("January to March 2027, week 2", ("2027-01-01", "2027-04-01", 1.0)),
    ("Jan 2027 - Mar 2027 (week 2)", ("2027-01-01", "2027-04-01", 1.0)),
    ("between January and March, week 5", ("2026-01-01", "2026-04-01", 0.7)),
    ("January to March 2027, weeks 2 and 3", ("2027-01-01", "2027-04-01", 1.0)),
])  # fmt: skip
def test_a_week_after_a_span_does_not_cut_it_short(text, span):
    assert read(text)[0] == span


def test_a_span_from_week_to_week():
    assert read("Feb 2027 week 1 to March 2027 week 3") == [("2027-02-01", "2027-03-22", 1.0)]
    assert read("between Feb week 1 and March week 3") == [("2026-02-01", "2026-03-22", 0.7)]


def test_the_brackets_around_a_week_go_together():
    text = "June 2026 (wk 4) review"
    assert parse(text, today=TODAY)[0].text == "June 2026 (wk 4)"
    assert "(" not in substitute(text, today=TODAY)
    assert ")" not in substitute(text, today=TODAY)
    assert read("June (wk 4 review)") == read("wk 4")


def test_the_weeks_of_one_line_are_the_same_months():
    first, second = ("2027-03-01", "2027-03-08", 1.0), ("2027-03-08", "2027-03-15", 1.0)
    assert read("March 2027: week 1 - design, week 2 - build") == [first, second]
    assert read("March 2027: week 1 design\nweek 2 build")[1] == read("week 2")[0]
    assert read("March 2027 week 1 and KW 3")[1] == read("KW 3 2027")[0]
    assert read("March week 1, then Q3 and week 2")[-1] == read("week 2")[0]


def test_other_weekends_are_as_they_were():
    assert read("last weekend") == [("2026-12-26", "2026-12-28", 1.0)]
    assert read("fifth weekend of February 2026") == []  # it has four Saturdays
    assert read("the tenth weekend of 2027") == []
    assert read("May's last weekend at home") == read("last weekend")


@pytest.mark.parametrize("text, quarter", [
    ("the first quarter of H1 2025", "Q1 2025"),
    ("second quarter of H1 2025", "Q2 2025"),
    ("last quarter of H2 2025", "Q4 2025"),
    ("H2 2025's first quarter", "Q3 2025"),
    ("first quarter of H2 FY25", "Q3 FY25"),
    ("first quarter of H2-2025", "Q3 2025"),
    ("the last quarter of H1", "Q2"),
])  # fmt: skip
def test_a_quarter_of_a_half(text, quarter):
    """REGRESSION: "first quarter of H2" was Q1."""
    assert read(text) == read(quarter)


def test_a_half_has_no_third_quarter():
    assert read("third quarter of H1 2025")[0][2] == 0.5


@pytest.mark.parametrize("text, start, end", [
    ("The year ran January to December 2025.", "2025-01-01", "2026-01-01"),
    ("January to March 2027 was good", "2027-01-01", "2027-04-01"),
    ("Contract term: May to July 2027.", "2027-05-01", "2027-08-01"),
    ("Jan - Mar 2027.", "2027-01-01", "2027-04-01"),
    ("January to 15 March 2027 was wet", "2027-01-01", "2027-03-16"),
    ("January to Q3 2027 was good", "2027-01-01", "2027-10-01"),
    ("Nov 2026 to January was cold", "2026-11-01", "2027-02-01"),
    ("january to march 2027 was good", "2027-01-01", "2027-04-01"),
])  # fmt: skip
def test_a_month_joined_to_a_written_year_needs_no_other_cue(text, start, end):
    """REGRESSION: "The year ran January to December 2025." was December 2025, at 1.0."""
    assert read(text) == [(start, end, 1.0)]


@pytest.mark.parametrize("text, starts", [
    ("January and March 2027 were good", ["2027-01-01", "2027-03-01"]),
    ("January, February and March 2027 were good", ["2027-01-01", "2027-02-01", "2027-03-01"]),
    ("January vs March 2027.", ["2027-01-01", "2027-03-01"]),
    ("April and May 2027 were good", ["2027-04-01", "2027-05-01"]),
])  # fmt: skip
def test_months_listed_before_a_written_year_are_all_read(text, starts):
    assert [start for start, _, _ in read(text)] == starts


@pytest.mark.parametrize(
    "text",
    ["We met April and March 2027 was cold", "Ask June, March 2027 was cold",
     "Dr. June to March 2027.", "we may - march 2027", "a may-december romance in March 2027"],
)
def test_a_name_or_a_verb_before_a_written_year_is_not_a_month(text):
    assert read(text) == [("2027-03-01", "2027-04-01", 1.0)]


def test_strict_mode_keeps_a_month_whose_year_is_written_beside_it():
    """REGRESSION: strictly, "Jan to Mar 2024" was March 2024."""
    strict = WranglerConfig(strictness="strict")

    def starts(text: str) -> list[str]:
        return [str(m.start) for m in parse(text, today=TODAY, config=strict)]

    assert starts("Jan to Mar 2024") == ["2024-01-01"]
    assert starts("Jan, Feb and Mar 2024") == ["2024-01-01", "2024-02-01", "2024-03-01"]
    assert starts("March vs March 2024") == ["2024-03-01"]  # the first one's year is a guess
    assert starts("January to March") == []


def _starts(text: str) -> list[tuple[str, float]]:
    return [(str(m.start), m.confidence) for m in parse(text, today=TODAY)]


def test_a_day_or_a_time_after_the_month_is_not_its_year():
    """Only digits joined to the month are its year: "Jun-25", not "March 31"."""
    assert _starts("the last week of March 31") == [("2026-03-25", 0.7)]
    assert _starts("the last day of April 30") == [("2026-04-30", 0.7)]
    assert _starts("the first Monday of March 15:00") == [("2026-03-02", 0.7)]
    assert _starts("the first week of June 25, 2027")[0] == ("2026-06-01", 0.7)
    assert _starts("the first week of June-25, 2027")[0] == ("2026-06-01", 0.7)
    assert _starts("the first week of Jun-25") == [("2025-06-01", 1.0)]
    assert _starts("the first week of Jun25") == [("2025-06-01", 1.0)]


def test_a_later_week_with_a_year_or_a_kind_of_its_own_is_not_the_months():
    def second(text: str) -> str:
        return _starts(f"March 2027, week 2 and {text}")[1][0]

    assert second("week 3") == "2027-03-15"
    assert second("fiscal week 3") == _starts("fiscal week 3")[0][0]
    assert second("ISO week 3") == "2026-01-12"
    assert second("wk 3 FY26") == _starts("week 3 of FY26")[0][0]
    assert second("week 3 last year") == "2025-01-13"
    assert _starts("March 2027: week 1 - design, week 2 - build") == [
        ("2027-03-01", 1.0),
        ("2027-03-08", 1.0),
    ]
    # Never week 5 with week 6 left out.
    assert len(parse("March 2027, weeks 5 and 6", today=TODAY)) == 3


def test_a_month_and_week_take_the_year_counted_from_this_one():
    assert _starts("March week 2 last year") == [("2025-03-08", 1.0)]
    assert _starts("March weeks 2 and 3 last year") == [("2025-03-08", 1.0), ("2025-03-15", 1.0)]


def test_may_and_march_as_verbs_are_not_the_month_of_a_week():
    assert [m.text for m in parse("You may week 1 only", today=TODAY)] == ["week 1"]
    assert [m.text for m in parse("They march week 2", today=TODAY)] == ["week 2"]
    assert _starts("sales march week 2") == [("2026-03-08", 0.7)]


def test_a_first_name_before_a_month_that_is_also_a_name():
    assert _starts("Theresa May and June 2027") == [("2027-06-01", 1.0)]
    assert _starts("Both April and May 2027 were good") == [
        ("2027-04-01", 1.0),
        ("2027-05-01", 1.0),
    ]


@pytest.mark.parametrize("join", [" - ", " to ", " through ", " thru ", " until ", " till "])
@pytest.mark.parametrize("month", ["March 2027, ", "March 2027 ", "March 2027: "])
def test_a_run_of_weeks_stays_in_its_month_whatever_joins_it(join: str, month: str):
    """REGRESSION: "March 2027, week 1 through week 3" ran to week 3 of 2028."""
    for text in (f"{month}week 1{join}week 3", f"{month}wk 1{join}wk 3", f"{month}week 1{join}3"):
        (m,) = parse(text, today=TODAY)
        assert (str(m.start), str(m.end), m.text) == ("2027-03-01", "2027-03-22", text)


def test_the_year_of_a_months_week_with_an_apostrophe():
    for text in ("March week 2 '27", "March week 2, '27", "week 2, March '27", "March '27 week 2"):
        assert _starts(text) == [("2027-03-08", 1.0)], text


def test_a_list_after_a_verb_is_not_the_months():
    assert parse("we march weeks 2 and 3", today=TODAY) == []
    assert parse("You may weeks 1, 2 and 3 skip", today=TODAY) == []


def test_somebodys_first_months_are_not_the_years():
    assert _starts("first 3 months last year") == [("2025-01-01", 1.0)]
    for whose in ("my", "her", "our", "the baby's"):
        (m,) = parse(f"{whose} first 3 months last year", today=TODAY)
        assert (m.text, str(m.start), str(m.end)) == ("last year", "2025-01-01", "2026-01-01")


def test_a_year_before_the_month_something_is_counted_in():
    """REGRESSION: "the first week of 2027 March" was the first week of January."""
    assert _starts("the first week of 2027 March") == [("2027-03-01", 1.0)]
    assert _starts("the first weekend of 2027 May") == [("2027-05-01", 1.0)]
    assert _starts("the first weekend of 2027 Q2") == [("2027-04-03", 1.0)]
    assert _starts("the first week of 2027 may slip") == [("2027-01-01", 1.0)]


JOINS = [
    " to ", " - ", " through ", " thru ", " until ", " till ", " up to ", " upto ", " and ", ", ",
    " or ", " & ", "; ", " / ", " + ", " vs ", " vs. ", " versus ", " against ", " then ",
    ", then ", " plus ", " as well as ", " instead of ", " rather than ", " into ",
]  # fmt: skip
LAYOUTS = [
    "{month}, week 1{join}week 3",
    "{month} week 1{join}week 3",
    "{month}: wk 1{join}wk 3",
    "{month} - week 1{join}week 3",
    "{month} (week 1{join}week 3)",
    "week 1{join}week 3, {month}",
]


@pytest.mark.parametrize("month", ["March 2027", "Mar-27", "March '27", "March FY27"])
@pytest.mark.parametrize("layout", LAYOUTS)
def test_two_weeks_beside_a_month_are_what_the_long_form_says(layout: str, month: str):
    """Whatever joins them: a list of joining words kept leaving some out, and each one left
    out was a confident answer in another month or another year."""
    for join in JOINS:
        short = layout.format(month=month, join=join)
        long = f"week 1 of {month}{join}week 3 of {month}"
        assert _dates(short) == _dates(long), short


def _dates(text: str) -> list[tuple[str, str]]:
    return [(str(m.start), str(m.end)) for m in parse(text, today=TODAY)]


def test_a_week_that_says_it_is_another_is_not_the_months():
    assert _starts("ISO week 1 vs week 3, March 2027")[0] == ("2027-01-04", 1.0)
    assert _starts("March 2027, week 2 and week 3 ISO")[1] == ("2027-01-18", 1.0)
    text = "March 2027, week 2 we work 3 days a week 4 hours each"
    assert _starts(text)[1] == ("2026-01-19", 0.7)
    assert _starts("March 2027, week 2\nweek 3")[1][0] == "2026-01-12"


def test_a_weekday_or_working_day_of_a_period_named_before_it():
    """REGRESSION: "next month's last Friday" was all of next month, and last Friday."""
    for text, start in (
        ("next month's last Friday", "2027-01-29"),
        ("last year's first Monday", "2025-01-06"),
        ("March 2027's second Tuesday", "2027-03-09"),
        ("next month's last working day", "2027-01-29"),
    ):
        (m,) = parse(text, today=TODAY)
        assert (str(m.start), m.text) == (start, text)
        assert (m.end - m.start).days == 1
    assert _starts("Tom's last Friday at work") == [("2026-12-25", 1.0)]


@pytest.mark.parametrize("mark", ["- ", "* ", "\u2022 ", "1. ", "  - ", ""])
@pytest.mark.parametrize("head", ["March 2027", "March 2027:", "## Plan for March 2027", "Mar-27"])
def test_weeks_listed_under_a_month_are_that_months(head: str, mark: str):
    """REGRESSION: "March 2027" and "- week 1: a" below it ran to January 2028."""
    for blank in ("\n", "\n\n"):
        text = f"{head}{blank}{mark}week 1: a\n{mark}week 2-3: build"
        assert _dates(text) == [
            ("2027-03-01", "2027-04-01"),
            ("2027-03-01", "2027-03-08"),
            ("2027-03-08", "2027-03-22"),
        ], text


def test_a_list_under_a_month_that_is_not_of_its_weeks():
    # Past five: the year's weeks, all of them.
    assert _dates("March 2027\n- week 4: a\n- week 10: b")[1:] == _dates("week 4, week 10")
    # A sentence, a span, and a line of prose are no heading and no item.
    for text in (
        "We shipped in March 2027.\n- week 1 was hard",
        "January to March 2027\n- week 1: a",
        "March 2027\nIn week 1 we rested",
    ):
        assert _dates(text)[1] == ("2025-12-29", "2026-01-05"), text
    # A day of the month has its year, and each month its own weeks.
    assert _dates("March 2027\n- 1 March: a\n- 5 March: b")[1:] == [
        ("2027-03-01", "2027-03-02"),
        ("2027-03-05", "2027-03-06"),
    ]
    two = _dates("March 2027\n- week 1: a\nApril 2027\n- week 1: b")
    assert two[1][0] == "2027-03-01" and two[3][0] == "2027-04-01"


def test_a_dash_that_opens_a_line_is_a_bullet_only_in_a_list():
    whole = [("2027-03-01", "2027-03-06")]
    assert _dates("1 March 2027\n- 5 March 2027") == whole  # a span broken before its dash
    assert _dates("1 March 2027 -\n5 March 2027") == whole
    assert _dates("from 1 March 2027\n- 5 March 2027 we rested") == whole
    assert len(parse("- 1 March 2027\n- 5 March 2027", today=TODAY)) == 2
    assert len(parse("1 March 2027\n- 5 March 2027: party", today=TODAY)) == 2


def test_a_number_of_something_after_a_dash_is_not_the_last_week():
    for text in ("5 engineers on leave", "3 tasks open", "5% growth", "12 people joined"):
        assert _dates(f"March 2027, week 2 - {text}") == [("2027-03-08", "2027-03-15")]
        assert _dates(f"week 2 - {text}") == _dates("week 2")
        assert _dates(f"fiscal week 2 - {text}") == _dates("fiscal week 2")
    for text in ("week 2 - 5", "week 2 - 5 sales", "week 2 - 5 planning", "weeks 2 - 5 tasks open"):
        assert _dates(text) == _dates("week 2 to week 5"), text


def test_a_dash_before_a_far_week_joins_nothing():
    """REGRESSION: "1 March 2027 - week 1 kickoff" ran to January 2028."""
    assert _dates("1 March 2027 - week 1 kickoff")[0] == ("2027-03-01", "2027-03-02")
    assert _dates("November 2027 to week 3") == [("2027-11-01", "2028-01-24")]
    assert _dates("week 30 - week 4") == [("2026-07-20", "2027-02-01")]


@pytest.mark.parametrize("text", [
    "Delivery in March 2027, week 2. Invoice terms: payment in week 4 after delivery.",
    "March 2027 week 1: onboarding; probation review in week 4 of employment",
    "In March 2027 week 2 we review what happened in week 4 of the pilot",
    "Joined in March 2027, week 2; promoted after week 4 of training",
    "March 2027 week 2 report covers gestation week 4",
])  # fmt: skip
def test_a_week_counted_from_something_else_is_not_the_months(text: str):
    (_, other) = parse(text, today=TODAY)
    # This year's week 4, or what comes after it.
    assert str(other.start) in ("2026-01-19", "2026-01-26") and other.confidence == 0.7


def test_the_weeks_of_a_long_plan_line():
    long = "kickoff with all the stakeholders from product, design and engineering teams"
    for text in (
        f"March 2027, week 1 - {long}; week 2 - build; week 3 - test",
        f"March 2027: week 1 - {long}. Week 2 - build. Week 3 - test.",
    ):
        assert [d[0] for d in _dates(text)] == ["2027-03-01", "2027-03-08", "2027-03-15"]


def test_what_is_written_in_place_of_weeks_in_brackets_leaves_them_whole():
    def named(text: str) -> str:
        return substitute(text, today=TODAY, formatter=lambda r: f"<{r.start:%d%m}>")

    assert named("March 2027 (week 1: design, week 2: build)") == (
        "March 2027 (<0103>: design, <0803>: build)"
    )
    assert named("March 2027 (weeks 1, 2 and 4) x") == "March 2027 (<0103>, <0803> and <2203>) x"
    assert named("March 2027 (week 1 vs week 3) x") == "March 2027 (<0103> vs <1503>) x"
    assert named("March 2027 (week 2) x") == "<0803> x"


def test_a_span_broken_before_its_dash_with_more_words_after():
    for text, end in (
        ("The offer runs 1 March 2027\n- 5 March 2027 only.", "2027-03-06"),
        ("Monday 1 March 2027\n- Friday 5 March 2027 (Goa)", "2027-03-06"),
        ("Valid 1 March 2027\n\u2013 31 March 2027 only", "2027-04-01"),
    ):
        assert _dates(text) == [("2027-03-01", end)], text
    # One week under its month is a list of one.
    assert _dates("March 2027\n- week 2") == [
        ("2027-03-01", "2027-04-01"),
        ("2027-03-08", "2027-03-15"),
    ]


def test_two_dates_a_dash_sets_apart_are_not_reported():
    matches, notes = diagnose("1 March 2027 - week 1 kickoff", today=TODAY)
    assert len(matches) == 2 and notes == []


@pytest.mark.parametrize("text, first", [
    ("Offsite March 2027\n- May 5: team lunch", ("2027-03-01", "2027-04-01")),
    ("Release 1 March 2027\n- March 5: kickoff", ("2027-03-01", "2027-03-02")),
    ("March 2027\r\n- April 5th: kickoff", ("2027-03-01", "2027-04-01")),
    ("March 2027 to April 5: a", ("2027-03-01", "2027-04-01")),
])  # fmt: skip
def test_a_month_with_a_day_after_it_is_not_the_whole_month(text: str, first: tuple[str, str]):
    """REGRESSION: "- May 5: lunch" below "March 2027" made it March to May 2027."""
    assert _dates(text) == [first]
    strict = parse(text, today=TODAY, config=WranglerConfig(strictness="strict"))
    assert len(strict) == 1


def test_the_year_may_come_before_the_month_of_the_weeks():
    text = "2027 March: week 1 - design, week 2 - build"
    assert _dates(text) == [("2027-03-01", "2027-03-08"), ("2027-03-08", "2027-03-15")]


def test_a_month_reaches_only_the_list_below_it():
    this_year = _dates("week 1")[0]
    for text in (
        "Invoice date: March 2019\n\nHello team,\nsee the notes.\n\nAgenda\n- week 1: intro",
        "Report due March 2027\n\nWeek 1 saw growth.",
    ):
        assert _dates(text)[1] == this_year, text
    for text in (
        "March 2027\n\nWeek 1: a\n\nWeek 2: b",
        "March 2027\n- kick off\n  with all\n- week 1: a\n\n- week 2: b",
        "March 2027\nweek 1 kickoff\nweek 2 build",
    ):
        assert [d[0] for d in _dates(text)[1:]] == ["2027-03-01", "2027-03-08"], text


def test_a_numbered_unit_is_not_the_one_in_progress():
    """REGRESSION: "the first Monday of month 3" was the first Monday of this month."""
    for after in ("", ": review", " - review", " (review)", ", then rest", " is a holiday"):
        assert parse(f"first Monday of month 3{after}", today=TODAY) == [], after
    (weekend, week) = parse("the first weekend of week 32 2027", today=TODAY)
    assert weekend.confidence == 0.5 and str(week.start) == "2027-08-09"
    assert _dates("last day of month") == [("2026-12-31", "2027-01-01")]


@pytest.mark.parametrize("text", [
    "Plan for March 2027\n\nWeek 1 Design\nWeek 2 Build",
    "# March 2027\n\nWeek 1 Design\n\nWeek 2 Build",
    "March 2027\n\nWeek 1 is for design.\nWeek 2 is for build.",
    "March 2027\r\n\r\nWeek 1 Design\r\nWeek 2 Build",
    "March 2027\n- week 1: a\n\n  more on it\n- week 2: b",
    "March 2027\n\nWeek 1: a\n\nmore detail here\n\nWeek 2: b",
    "## March 2027\n\n### Goals\n- week 1: a\n- week 2: b",
])  # fmt: skip
def test_the_items_of_a_plan_need_no_colon(text: str):
    assert [d[0] for d in _dates(text)] == ["2027-03-01", "2027-03-01", "2027-03-08"]


def test_a_heading_of_the_same_level_ends_the_months_list():
    assert _dates("## March 2027\n\n## Goals\n- week 1: a")[1] == _dates("week 1")[0]


@pytest.mark.parametrize("text", [
    "1. Close books on last day of month\n2. Send invoices",
    "Pay on last day of month 30 days net",
    "last day of month 5 PM",
    "last day of month 10:00",
])  # fmt: skip
def test_a_number_that_is_not_the_months_own(text: str):
    assert _dates(text) == [("2026-12-31", "2027-01-01")]


@pytest.mark.parametrize("text, span", [
    ("The pilot runs March 2027 to April. 3 teams take part.", ("2027-03-01", "2027-05-01")),
    ("Open December 2026 to January. 2 staff on call.", ("2026-12-01", "2027-02-01")),
    ("March 2027\n- Apr. 5: kickoff", ("2027-03-01", "2027-04-01")),
])  # fmt: skip
def test_a_number_that_opens_the_next_sentence_is_no_day(text: str, span: tuple[str, str]):
    assert _dates(text) == [span]


def test_a_sentence_over_several_lines_is_not_an_item():
    text = (
        "We expect delivery in March 2027\n\n"
        "Week 1 saw record sales across all regions, with revenue up\n12% on plan."
    )
    assert _dates(text)[1] == _dates("week 1")[0]


def test_another_heading_ends_the_list_though_the_weeks_go_on():
    text = "## March 2027\n\n- week 1: kickoff\n\n## Onboarding\n\n- week 2: shadow a colleague"
    assert [d[0] for d in _dates(text)] == ["2027-03-01", "2027-03-01", "2026-01-05"]
