"""The recognisers: text in, :class:`Spec` out.

Each rule is a scanning pattern plus a function that re-reads the matched fragment. The
patterns hold no capturing groups, so they concatenate into one alternation without group
numbers colliding; each parse function then runs its own small regex over the dozen or so
characters that matched.

Order matters. Python alternation is leftmost-first, not longest-match, so specific rules
must come before general ones -- month-day-year before bare month, or "January 15, 2024"
is claimed by the month rule and the day is left behind.
"""

from __future__ import annotations

# A name imported "as" itself is kept importable from here, as it was before this
# module was split: the tests and the package's other modules import it from here.
from ._rule_parts import (
    _AGO_WORDS,
    _BARE_YEAR,
    _BASIS_WORD,
    _COUNT,
    _CY_WORD,
    _DIRWORD,
    _FY_WORD,
    _FY_YEAR,
    _HWORD,
    _MARKED_YEAR,
    _MONTH,
    _NOT_COUNTED_ON,
    _NOT_HOW_MANY,
    _NUM,
    _ORD,
    _QWORD,
    _SEASON_OWNER,
    _SEASON_WORD,
    _SEP,
    _TAX_YEAR,
    _UNIT,
    _WEEKDAY_ALT,
    _YEAR,
    _YEAR_RUN,
    _YEAR_SUFFIX,
    _YEAR_WORD,
    Rule,
    _from_tokens,
    _fy_label_of_span as _fy_label_of_span,
    _not_one_fiscal_year as _not_one_fiscal_year,
    _pivot_year as _pivot_year,
    parse_year_token,
)
from ._rules_counted import (
    _COUNTED_IN,
    _EDGE_BIZ,
    _EDGE_DIR,
    _FISCAL_WEEK_WORD,
    _FY_M,
    _FY_MONTH_LIST,
    _FY_MONTHS,
    _FY_WEEK_LIST,
    _FY_WEEKS,
    _LIST_IN,
    _MONTH_LIST,
    _MONTH_RUN,
    _MONTH_THEN_WEEKS,
    _MONTH_WEEK_LIST,
    _NO_BASIS_BEFORE,
    _ONE_DAY,
    _ONE_MONTH,
    _QUANTITY,
    _SUB_DAY,
    _SUB_DAY_COUNT,
    _THEN_A_COUNT,
    _WEEK_JOIN,
    _WEEK_LIST,
    _WEEK_NO,
    _WEEK_RUN,
    _WEEK_WORD,
    _WEEK_YEAR_SUFFIX,
    _WEEKEND_WORD,
    _WEEKS_LISTED,
    _WEEKS_THEN_MONTH,
    _YEAR_END_AFTER,
    _YEAR_WEEK,
    _p_business_ago,
    _p_business_relative,
    _p_edge_day,
    _p_iso_week_compact,
    _p_month_counted,
    _p_month_then_weeks,
    _p_nth_weekday,
    _p_nth_weekend,
    _p_sub_day,
    _p_week_bare,
    _p_week_counted,
    _p_week_list,
    _p_week_number,
    _p_week_span,
)
from ._rules_dates import (
    _MAY_THE_VERB,
    _TD_BASIS,
    _TD_CORE,
    _TD_MONTH,
    _TD_MONTH_TAIL,
    _TD_MQTD,
    _TD_NOT_A_DAY,
    _TD_NOT_A_DAY_LED,
    _TD_PAST,
    _TD_TAIL,
    _TD_TARGET,
    _TD_UNTIL,
    _TD_YTD,
    _TO_DATE,
    _TRAILING,
    _p_close_of_business,
    _p_decade,
    _p_fy_range,
    _p_iso,
    _p_iso_week_day,
    _p_numeric,
    _p_numeric_month,
    _p_ordinal_day,
    _p_period_ending,
    _p_split_year,
    _p_to_date,
    _p_trailing_months,
    _p_weekday,
    _p_weekday_of_week,
)
from ._rules_idioms import (
    _AGE_BOUND,
    _BUT_ONE,
    _DAY_BEFORE_LAST,
    _DAYS_AGO,
    _HALF_COMMA,
    _HALF_LIST,
    _LAST_DAYS,
    _OLDER_THAN,
    _SPAN_AGO,
    _YEAR_THEN_LIST,
    _p_age_bound,
    _p_but_one,
    _p_day_before_last,
    _p_days_ago,
    _p_half_list,
    _p_last_days,
    _p_older_than,
    _p_span_ago,
    _p_year_then_list,
)
from ._rules_periods import (
    _AY_WORD,
    _BASIS_TAG,
    _COMMAS_OF,
    _ENDING_AT,
    _H_FY,
    _NOT_ENDING,
    _NTH,
    _NTH_OF,
    _NTH_TARGET,
    _OF,
    _PART_ALT,
    _PART_TARGET,
    _QH,
    _QUARTER_COMMAS,
    _QUARTER_LIST,
    _QUARTERS_OF,
    _p_ago,
    _p_assessment_year,
    _p_bare_year,
    _p_fiscal_month,
    _p_half,
    _p_labelled_period,
    _p_month_nearest,
    _p_part_of,
    _p_period_to_date,
    _p_quarter,
    _p_quarter_list,
    _p_relative,
    _p_relative_fy,
    _p_this,
    _p_year,
)
from ._rules_relative import (
    _BACK_UNIT,
    _DAY_WORDS,
    _END_UNIT,
    _FROM_THE_END,
    _NTH_STRICT,
    _PART_OF_NAMED,
    _QUARTER_OF_HALF,
    _TOMORROW,
    _UNITS_BACK,
    _UNITS_BACK_END,
    _YESTERDAY,
    _p_day_keyword,
    _p_decline,
    _p_final_quarter,
    _p_from_the_end,
    _p_in_future,
    _p_month_quarter,
    _p_months_of_year,
    _p_nth_of,
    _p_part_of_day,
    _p_part_of_named,
    _p_period_edge,
    _p_quarter_of_half,
    _p_quoted_year,
    _p_rolling,
    _p_same_period,
    _p_sub_period,
    _p_till_now,
    _p_unit_before,
    _p_unit_before_last,
    _p_units_back,
    _p_weekend,
    _p_within,
)
from .vocab import (
    BUSINESS_DAYS as _BIZ,
    DECADE_WORDS,
    WEEKDAY_NAMES,
    alt,
)

__all__ = ["Rule", "RULES", "parse_year_token"]


# ---------------------------------------------------------------------------
# The table. Order is priority: specific before general.
# ---------------------------------------------------------------------------

#: "day 3 of 2024", "day number 3", "day #3": a lookbehind each, of a fixed width.
_AFTER_DAY = "|".join(
    rf"(?<=\b{lead})" for lead in (
        r"day\s", r"days\s", r"day\s\s", r"day-", r"day:\s", r"day\s#", r"day\snumber\s",
        r"day\sno\s", r"day\sno\.\s", r"day\snum\s",
    )
)  # fmt: skip

RULES: tuple[Rule, ...] = (
    # No trailing \b: an ISO timestamp runs the date straight into the time with a "T",
    # and a word boundary between "5" and "T" does not exist -- so every ISO 8601 instant
    # in a log line was being skipped.
    Rule("iso", r"\b\d{4}-\d{1,2}-\d{1,2}(?!\d)", _p_iso),
    # "the 2015-2016 season", "season 2015/16", "the 2015-16 academic year": a name, not
    # dates. A season runs over months of its own, so 2015 to 2016 overstates it by a year
    # and the calendar cannot say which months. REGRESSION: read as Jan 2015 to Dec 2016,
    # where the data held it as a label. Ahead of every rule that would take the years.
    # "the 2015-16 campaign" and "the 2015-16 term" as well, and "SY 2015-16" for a school
    # year. REGRESSION: each was two calendar years.
    # And a season's edges: "academic year start", "the school year end 2024", "2024
    # academic year end" -- the start of an academic year is no January. REGRESSION: they
    # were the calendar year's start or end.
    Rule(
        "season_label",
        rf"\b(?:the\s+)?{_YEAR_RUN}\s+{_SEASON_OWNER}(?:{_SEASON_WORD}|campaign|term)s?\b"
        rf"|\b(?:{_SEASON_WORD}|sy)\s+(?:of\s+)?{_YEAR_RUN}\b"
        rf"|\b(?:the\s+)?(?:{_YEAR_RUN}\s+)?(?:academic|school)\s+year[-\s]+"
        rf"(?:end|start|beginning|close)(?:\s+(?:of\s+)?{_YEAR_RUN})?\b",
        _p_decline(
            "{text!r} names a season, which runs over months of its own -- a sport's, a "
            "school's -- so it is read as a label, not as dates"
        ),
    ),
    Rule(
        "assessment_year",
        rf"\b{_AY_WORD}{_SEP}'?\d{{2,4}}(?:[-/]'?\d{{2,4}})?(?![\d/])",
        _p_assessment_year,
    ),
    # "2023-24 financial year": the fiscal year written before its name.
    Rule(
        "fy_range_after",
        rf"\b\d{{2,4}}\s*[-/]\s*'?\d{{2,4}}\s+(?:financial\s+year|fiscal\s+year|{_TAX_YEAR})\b",
        _p_fy_range,
    ),
    # A month in numbers -- "2024-03", "03/2024", "03-2024" -- and not the start of a longer
    # date, nor a quarter or half: REGRESSION -- "2024-3Q" was March 2024 and "2024-1H"
    # January. Not with a dot: "2024.03" and "3.2024" are amounts as often as months.
    Rule(
        "numeric_month",
        r"\b(?:(?:19|20)\d{2}[-/](?:0?[1-9]|1[0-2])|(?:0?[1-9]|1[0-2])[-/](?:19|20)\d{2})"
        r"(?![\d/.-]|[qh](?![a-z]))",
        _p_numeric_month,
    ),
    # "2024-25" with nothing to say whether it is one fiscal year or two years: declined.
    # Not a year and then a day of the next date: REGRESSION -- in "15 of March, 2024-20
    # of April, 2024" the "2024-20" was refused as a split year, and the first year lost.
    Rule(
        "split_year",
        r"\b(?:19|20)\d{2}(?:[-/]\d{2}|/(?:19|20)\d{2})(?![\d/.-])"
        rf"(?!(?:st|nd|rd|th)?[\s,]*(?:of\s+)?{_MONTH}\b)",
        _p_split_year,
    ),
    # Days, months and years written with month names are read from tokens -- see
    # tokens.py -- and these entries hold their places in the order. "15-Mar-2024",
    # "15MAR2024", "13june2018".
    _from_tokens("dashed_day"),
    # A fiscal year and then a month inside it, ahead of fy_range and year, which would
    # each take the year and leave the month behind: "FY25 June", "FY2024-25 March".
    _from_tokens("fy_month"),
    # Not when a month follows: in "FY24 - 15 March 2024" the 15 is a day. Not when a
    # quarter does: "FY2024-25 Q3" is a quarter of that year, for labelled_period. Nor
    # numbered weeks or months the counted rules take with it -- "FY2024-25 week 3",
    # "FY2024-25 M3" -- and only those: "FY2024-25 week 3 of Q2" keeps its year here.
    # REGRESSION: any number after "week" turned this rule away, and that one was FY2024
    # with "-25" left over.
    Rule(
        "fy_range",
        rf"\b{_FY_WORD}\s*'?\d{{2,4}}\s*[-/]\s*'?\d{{2,4}}\b(?![\s,]+{_MONTH}\b)"
        rf"(?!\s*(?:-\s*)?{_QH}(?!\w))(?!{_FY_WEEKS}|{_FY_MONTHS}|{_FY_M}|{_YEAR_END_AFTER})",
        _p_fy_range,
    ),
    # "9M 2024", "9M FY24": the first months of a year, as results are reported.
    Rule(
        "months_of_year",
        rf"\b(?:1[0-2]|[1-9])\s*m\s*(?:{_MARKED_YEAR}|(?:19|20)\d{{2}}\b|'?\d{{2}}(?!\d))(?!\w)",
        _p_months_of_year,
    ),
    # "2025 Q2 and 3": ahead of the rule that takes "2025 Q2" and leaves the 3.
    Rule("year_then_list", rf"\b(?:{_YEAR_THEN_LIST})", _p_year_then_list),
    # Ahead of the year, quarter and half rules, which start at the same place and would
    # each take one piece: "FY24" out of "FY24 Q3", "2024" out of "2024-Q3", "Q3" out of
    # "Q3'24". (?!\w) rather than \b, because "Q3'24" ends on a digit after a quote.
    Rule(
        "labelled_period",
        rf"\b(?:{_BASIS_TAG}\s+{_QH}{_YEAR_SUFFIX}"
        rf"|{_QH}\s+(?:fiscal|financial|calendar)\b"
        rf"|{_QH}\s+(?:fy|cy)\b(?!\s*(?:-\s*)?'?\d)"  # not "1H FY-24", whose FY has its year
        rf"|{_QH}['/-]\d{{2}}(?:\d{{2}})?(?!\d)"
        # Not when the quarter has a year of its own: "FY24 - Q3" is a label, "2023 - H2
        # 2024" a range from 2023 to H2 2024.
        rf"|(?:19|20)\d{{2}}\s*(?:-\s*)?{_QH}(?!\s*'?\d)"
        rf"|(?:{_FY_WORD}|{_CY_WORD})[\s-]*'?\d{{2,4}}(?:[-/]'?\d{{2,4}})?\s*(?:-\s*)?{_QH}(?!\s*'?\d)"
        rf"|(?:[1-4]\s*q|[12]\s*h)\s*'?\d{{2,4}})(?!\w)",
        _p_labelled_period,
    ),
    # One separator throughout, and a year of two or four digits: "15/03/2024",
    # "13.06.18", "01-04-2018". Mixed or odd shapes -- "4.5/5", "1.5.3" -- are ratings
    # and version numbers, not dates.
    Rule(
        "numeric",
        r"\b(?:\d{4}/\d{1,2}/\d{1,2}|\d{4}\.\d{1,2}\.\d{1,2}"
        r"|\d{1,2}/\d{1,2}/(?:\d{4}|\d{2})|\d{1,2}\.\d{1,2}\.(?:\d{4}|\d{2})"
        r"|\d{1,2}-\d{1,2}-(?:\d{4}|\d{2}))\b",
        _p_numeric,
    ),
    Rule(
        "ytd_period",
        rf"\b(?:(?:{_TD_PAST}\s+)?(?:{_TD_BASIS}[\s-]*)?{_TD_YTD}\s+"
        rf"(?:{_TD_UNTIL}\s+{_TD_MONTH}\b{_TD_NOT_A_DAY_LED}|{_TD_MONTH}\b{_TD_NOT_A_DAY})"
        # "March MTD 2024", "March YTD last year". REGRESSION: the year was dropped.
        rf"|{_MONTH}\s+(?:{_TD_YTD}|{_TD_MQTD}){_TD_MONTH_TAIL}"
        rf"|{_TD_MONTH}\s+(?:{_TD_YTD}|{_TD_MQTD}))\b",
        _p_to_date,
    ),
    Rule("to_date", rf"\b(?:{_TD_PAST}\s+)?{_TD_CORE}{_TD_TAIL}?\b", _p_to_date),
    Rule(
        "year_ytd",
        rf"\b(?:(?:19|20)\d{{2}}|{_MARKED_YEAR})(?:\s+|-)(?:{_TD_YTD}"
        # Only with its end: "2024 MTD" alone names no month.
        rf"|{_TD_MQTD}(?=[^\S\r\n]+(?:(?:to|{_TD_UNTIL})\s+)?"
        # Nor before the verb "may", or a month with a year of its own.
        rf"(?:(?:0?[1-9]|[12]\d|3[01])(?:st|nd|rd|th)?\s+|(?!{_MAY_THE_VERB})){_MONTH}\b"
        rf"(?!(?:\s+\d{{1,2}}(?:st|nd|rd|th)?)?\s*(?:,\s*)?\d{{4}})))\b",
        _p_to_date,
    ),
    # After to_date, so "year to date" and "last year to date" keep their YTD reading, and
    # ahead of every plain period rule, which would otherwise claim "this year" or "Q3"
    # from the same position and leave "to date" behind.
    Rule("period_to_date", rf"\b{_TD_TARGET}{_TO_DATE}\b", _p_period_to_date),
    Rule(
        "period_ending",
        rf"\b(?:(?:(?:the\s+)?(?:{_NUM}\s+)?(?:half[\s-]?years?|{_FY_WORD}|{_CY_WORD}|{_UNIT})"
        rf"(?:\s+period)?(?:\s+|-)(?:end(?:ing|ed|s)?|close|to)|w/e|w\.e\.|q/?e|y/?e|f\.?y\.?e\.?"
        rf"|(?:the\s+)?\d{{1,2}}\s*m\s+(?:to|ended|ending))\s+{_ENDING_AT}"
        rf"|(?:(?:19|20)\d{{2}}|{_FY_YEAR}){_YEAR_END_AFTER}"
        rf"|f\.?y\.?e\.?\s*[:-]\s*(?:(?:19|20)\d{{2}}|'\d{{2}})(?![\d/.-])"
        # A fiscal year's end, then its year after a comma or "of": "fiscal year end, 2024",
        # "fiscal year end of 2024", "FYE in 2024", "FYE of FY24". REGRESSION: these were the
        # calendar year's end, or this fiscal year's, beside the year.
        rf"|(?:f\.?y\.?e\.?|(?:the\s+)?{_FY_WORD}[\s-]*(?:end(?:ing|ed|s)?|close))"
        rf"(?:\s*,\s*|\s+(?:of|in|for)\s+(?:the\s+)?)(?:(?:19|20)\d{{2}}(?![\d/.-])|{_FY_YEAR})"
        # Two digits after a fiscal year's end are its year -- unless a unit or a measure
        # follows them: "FYE 12 months", "FYE 90 days", "fiscal year end 24 hours later".
        rf"|(?:f\.?y\.?e\.?|(?:the\s+)?{_FY_WORD}[\s-]*end(?:ing|ed|s)?)\s+\d{{2}}(?![\d/.-])"
        rf"(?!{_QUANTITY}))\b",
        _p_period_ending,
    ),
    Rule("trailing_months", rf"\b{_TRAILING}\b", _p_trailing_months),
    # Before "half" and "quarter": "first half of March" opens with something the half
    # rule will happily claim as fiscal H1, throwing the month away.
    # Hours, minutes and seconds: matched only to be declined with a reason.
    Rule(
        "sub_day",
        rf"\b(?:(?:within|in|over|during)\s+)?(?:the\s+)?"
        rf"{_DIRWORD}\s+(?:{_SUB_DAY_COUNT}\s+)?{_SUB_DAY}\b"
        rf"|\b{_SUB_DAY_COUNT}\s+{_SUB_DAY}\s+(?:ago|from\s+now|later|earlier|back)\b"
        rf"|\b(?:in|within)\s+{_SUB_DAY_COUNT}\s+{_SUB_DAY}\b",
        _p_sub_day,
    ),
    # The period that holds a date: ahead of period_edge, which reads "week beginning" as
    # the start of this week, and week_number, which starts at the same "week". A week or
    # month holds a day; a quarter, half or year may hold a month too.
    Rule(
        "within",
        rf"\b(?:the\s+)?(?:(?:week|wk|month|mth)\s+of\s+(?:the\s+)?{_ONE_DAY}"
        rf"|(?:quarter|half|year)\s+of\s+(?:the\s+)?(?:{_ONE_DAY}|{_ONE_MONTH})"
        rf"|(?:(?:week|wk)\s+(?:commencing|beginning|starting)|w/c|w\.c\.?|wc)\s+(?:the\s+)?"
        rf"(?:{_WEEKDAY_ALT},?\s+)?{_ONE_DAY})\b",
        _p_within,
    ),
    # Before "part_of": "month end" is an edge of the current period, and part_of would
    # read the bare unit as the whole of it. The forms that say a basis -- "fiscal year
    # end", "FYE", "CY end" -- take nothing that follows them as a year or a date: those are
    # period_ending's ("fiscal quarter end June 2024"), and part_of's ("CY end 2024"), as
    # they were before the basis was read here. REGRESSION: they were all this year's end.
    # A year's start may take its year: "year start 2024", "fiscal year start FY24".
    Rule(
        "period_edge",
        rf"\b(?:e\.?o\.?[mqyw]"
        rf"|(?:the\s+)?(?:{_BASIS_WORD}[\s-]+)?(?:year|yr|{_FY_WORD}|{_CY_WORD})"
        rf"[-\s](?:start|beginning)\s+(?:of\s+)?{_YEAR}(?![-/.]\d)"
        rf"|(?:19|20)\d{{2}}\s+(?:the\s+)?(?:{_BASIS_WORD}[\s-]+)?(?:year|yr|{_FY_WORD}|{_CY_WORD})"
        rf"[-\s](?:start|beginning)"
        # A direction word before the edge is its: "last FYE" is the end of last fiscal year,
        # and "this month end" of this month. Nothing that follows as a year or a date --
        # "FYE-2024", "FYE: 2024", "FYE of FY24", "FYE in 2024" -- is left behind.
        # REGRESSION: "since last FYE" was this fiscal year's end, in the future, and "FYE of
        # FY24" this fiscal year's end beside FY24.
        rf"|{_EDGE_DIR}(?:f\.?y\.?e\.?|(?:the\s+)?(?:{_BASIS_WORD}[\s-]+{_UNIT}|{_FY_WORD}"
        rf"|{_CY_WORD})[-\s](?:end|start|beginning|close))"
        # A number that is a quantity is not its year: "fiscal year end 24 hours later".
        rf"(?![\s,:-]*(?:(?:of|in|for)\s+)?(?:'?\d(?!\d*{_QUANTITY})|{_MONTH}\b|[fc]\.?y))"
        rf"|{_EDGE_DIR}(?:the\s+)?{_NO_BASIS_BEFORE}{_UNIT}[-\s](?:end|start|beginning|close))\b",
        _p_period_edge,
    ),
    Rule(
        "part_of",
        rf"\b(?:the\s+)?(?:{_PART_ALT}){_OF}{_PART_TARGET}\b",
        _p_part_of,
    ),
    # Ahead of weekend, relative and weekday_rel, which take "last month" and "the weekend"
    # and leave the rest.
    Rule("but_one", rf"\b{_BUT_ONE}", _p_but_one),
    Rule("day_before_last", rf"\b(?:the\s+)?{_DAY_BEFORE_LAST}", _p_day_before_last),
    Rule("days_ago", rf"\b{_DAYS_AGO}\b", _p_days_ago),
    Rule("last_days", rf"\b{_LAST_DAYS}", _p_last_days),
    # "the last weekend of March" is not last weekend.
    Rule(
        "nth_weekend",
        rf"\b(?:the\s+)?{_NTH_STRICT}\s+{_WEEKEND_WORD}{_NTH_OF}{_NTH_TARGET}\b{_NOT_ENDING}",
        _p_nth_weekend,
    ),
    Rule("weekend", rf"\b(?:(?:this|{_DIRWORD})\s+)?(?:weekend|wknd)\b", _p_weekend),
    # Ahead of the rules that take a count alone, and would drop the first of the two.
    Rule("span_ago", rf"\b{_SPAN_AGO}\b", _p_span_ago),
    Rule(
        "in_future",
        # Not a year with "year" after it, which no one counts in: in "in 2024 year end",
        # 2024 is the year. REGRESSION: it was 2,024 years from now, the year 4050.
        rf"\b(?:(?:in|after|within)\s+(?!(?:19|20|21)\d{{2}}\s+(?:year|yr)\b(?!s)){_COUNT}"
        rf"\s+{_UNIT}|{_COUNT}\s+{_UNIT}\s+from\s+now)\b",
        _p_in_future,
    ),
    Rule(
        "same_period",
        rf"\b(?:the\s+)?(?:same\s+(?:{_BASIS_WORD}\s+)?(?:{_UNIT}|period)\s+(?:of\s+)?"
        rf"(?:(?:the\s+)?{_DIRWORD}\s+(?:(?:{_BASIS_WORD}\s+)?year|f\.?y)"
        rf"|a\s+year\s+ago|ly|py)|this\s+time\s+{_DIRWORD}\s+year)\b",
        _p_same_period,
    ),
    Rule(
        "rolling",
        rf"\b(?:the\s+)?(?:rolling|moving|sliding)\s+{_NUM}\s+{_UNIT}\b",
        _p_rolling,
    ),
    # Before "fiscal_month" and "day_month_year", both of which open with a number.
    # Before "iso", whose \d{4}-\d{1,2} opening would otherwise claim "2026-W42" as far
    # as the dash and leave "W42" behind. The week date first, or "2024-W11-5" is the week.
    Rule("iso_week_day", r"\b(?:19|20)\d{2}-?w\d{2}-?[1-7]\b", _p_iso_week_day),
    Rule("iso_week_compact", rf"\b{_YEAR_WEEK}", _p_iso_week_compact),
    # Ahead of week_number, which would take "week 11" and leave "-12".
    # Before week_span and week_number, which would take "week 3" and leave "fiscal"; and
    # before "year", which would take "FY25" and leave "week 3".
    # Weeks counted into a period -- "fiscal week 3", "FY25 weeks 3-5", "week 3 of FY25",
    # "week 3 of January" -- before week_span and week_number, which would take "week 3"
    # and leave "fiscal" or "of January", and before "year", which would take "FY25". The
    # fiscal-year-first form takes nothing after it: "FY24 week 3 of Q2" is not FY24's.
    Rule(
        "week_counted",
        rf"\b(?:(?:the\s+)?{_FISCAL_WEEK_WORD}{_WEEK_LIST}{_LIST_IN}{_NTH_TARGET}\b{_NOT_ENDING}"
        rf"|(?:the\s+)?{_FISCAL_WEEK_WORD}{_WEEK_RUN}"
        rf"(?:{_COUNTED_IN}{_NTH_TARGET}\b{_NOT_ENDING}|{_WEEK_YEAR_SUFFIX})"
        rf"|{_FY_YEAR}(?:{_FY_WEEK_LIST}|{_FY_WEEKS})"
        rf"|(?:week|wk){_MONTH_WEEK_LIST}\s+of\s+{_MONTH}{_YEAR_SUFFIX}\b{_NOT_ENDING}"
        # "week 3 to fiscal week 5": a run of fiscal weeks, the fiscal word at its end.
        rf"|(?:week|wk){_WEEK_NO}\d{{1,2}}\b{_WEEK_JOIN}{_FISCAL_WEEK_WORD}{_WEEK_NO}\d{{1,2}}\b"
        rf"(?:{_COUNTED_IN}{_NTH_TARGET}\b{_NOT_ENDING}|{_WEEK_YEAR_SUFFIX})"
        # "week 3 of January", "weeks 3 and 4 FY25". Not a calendar week, an ISO week.
        rf"|(?:week|wk){_WEEK_LIST}"
        rf"(?:{_LIST_IN}{_NTH_TARGET}\b{_NOT_ENDING}|\s+{_MARKED_YEAR}(?![-/.]\d))"
        rf"|(?:week|wk){_WEEK_RUN}"
        rf"(?:{_COUNTED_IN}{_NTH_TARGET}\b{_NOT_ENDING}|\s+{_MARKED_YEAR}(?![-/.]\d)))\b",
        _p_week_counted,
    ),
    # "March 2027, week 2" and "week 2, March 2027": the month's, before "month_year" and
    # week_number take one each.
    Rule("month_then_weeks", rf"\b{_MONTH_THEN_WEEKS}", _p_month_then_weeks),
    Rule("weeks_then_month", rf"\b{_WEEKS_THEN_MONTH}", _p_week_counted),
    # "KW 10 and 12 of 2027", "weeks 10 and 12": before week_number, which takes the first.
    Rule("week_list", rf"\b{_WEEKS_LISTED}", _p_week_list),
    Rule(
        "week_span",
        rf"\b{_WEEK_WORD}(?:s{_WEEK_NO}\d{{1,2}}|{_WEEK_NO}\d{{1,2}}(?!{_THEN_A_COUNT}))"
        rf"{_WEEK_JOIN}\d{{1,2}}\b{_WEEK_YEAR_SUFFIX}",
        _p_week_span,
    ),
    Rule(
        "week_number",
        rf"\b{_WEEK_WORD}{_WEEK_NO}\d{{1,2}}\b{_WEEK_YEAR_SUFFIX}",
        _p_week_number,
    ),
    # Days running inside one month -- "1-15 March", "March 1-15", "between 1 and 15 March"
    # -- and days sharing one, listed: "1st and 15th March", "March 1, 5 and 9". Read from
    # tokens, so the month and the year are read as a single day's are. Ahead of the rules
    # that would take one day out of them from the same place.
    _from_tokens("day_span"),
    _from_tokens("day_list"),
    # Both must precede "relative" and the weekday rules, which otherwise claim the
    # opening words from the same position and win the alternation: "last day" scans as
    # "last 1 day" and "last Friday" as the weekday on its own.
    # Ahead of all of them: "the second last Monday of June" is not its last Monday.
    Rule(
        "from_the_end",
        rf"\b(?:the\s+)?{_FROM_THE_END}\s+(?:{_END_UNIT}){_NTH_OF}{_NTH_TARGET}\b{_NOT_ENDING}",
        _p_from_the_end,
    ),
    Rule(
        "edge_day",
        rf"\b(?:the\s+)?(?:first|1st|last|final)\s+(?:{_EDGE_BIZ})?(?:day|date){_NTH_OF}"
        rf"{_NTH_TARGET}\b",
        _p_edge_day,
    ),
    # After edge_day, so "the last business day of the month" is a day inside the month
    # and not the window of one business day before today.
    Rule("business_relative", rf"\b{_DIRWORD}\s+(?:{_NUM}\s+)?{_BIZ}\b", _p_business_relative),
    Rule(
        "business_ago",
        rf"\b(?:in\s+{_NUM}\s+{_BIZ}|{_NUM}\s+{_BIZ}\s+(?:from\s+(?:now|today)|{_AGO_WORDS}))\b",
        _p_business_ago,
    ),
    Rule(
        "nth_weekday",
        # "Mondays" too, for a list of them: "the 2nd and 3rd Mondays of March".
        # But "3 Mondays in June" is how many. REGRESSION: it was the third.
        rf"\b(?:the\s+)?(?!\d+\s+(?:{_WEEKDAY_ALT})s\b){_NTH}\s+(?:{_WEEKDAY_ALT})s?\.?"
        rf"{_NTH_OF}{_NTH_TARGET}\b",
        _p_nth_weekday,
    ),
    # After edge_day, which keeps "the last day of", and ahead of relative, fiscal_month
    # and month -- "the last week of March" otherwise scans as "last week" and a stray
    # March, and "the third month of the quarter" as the third month of the fiscal year.
    # Quarters only as "last"/"final": an ordinal quarter belongs to the quarter rule, and
    # claiming it here as well left "the first quarter of 2024" matched by this rule and
    # resolved by none.
    # "month 3 of FY24": ahead of nth_of, which would read "3 of FY24" as a day, and of
    # "year", which would take "FY24" from "FY24 month 3". It needs a fiscal word or a
    # period after it: "month 3" alone says nothing about which year's month.
    Rule(
        "month_counted",
        rf"\b(?:(?:the\s+)?(?:fiscal|financial|tax)\s+(?:month|mth){_MONTH_LIST}"
        rf"{_LIST_IN}{_NTH_TARGET}\b{_NOT_ENDING}"
        rf"|(?:the\s+)?(?:fiscal|financial|tax)\s+(?:month|mth){_MONTH_RUN}"
        rf"(?:{_COUNTED_IN}{_NTH_TARGET}\b{_NOT_ENDING}|{_YEAR_SUFFIX})"
        rf"|{_FY_YEAR}(?:{_FY_MONTH_LIST}|{_FY_MONTHS}|{_FY_M})"
        # A year after a plain "month 3" only when it is marked as one: "month 3 FY24".
        # REGRESSION: any four digits were, and "In month 3, 2000 customers churned" was
        # March 2000.
        rf"|(?:the\s+)?(?:month|mth){_MONTH_LIST}"
        rf"(?:{_LIST_IN}{_NTH_TARGET}\b{_NOT_ENDING}|\s+{_MARKED_YEAR}(?![-/.]\d))"
        rf"|(?:the\s+)?(?:month|mth){_MONTH_RUN}"
        rf"(?:{_COUNTED_IN}{_NTH_TARGET}\b{_NOT_ENDING}|(?:\s*,)?\s+{_MARKED_YEAR}(?![-/.]\d)))\b",
        _p_month_counted,
    ),
    Rule("quarter_of_half", _QUARTER_OF_HALF, _p_quarter_of_half),
    Rule(
        "sub_period",
        rf"\b(?:the\s+)?(?:{_NTH_STRICT}\s+(?:{_NUM}\s+)?"
        rf"(?:days?|weeks?|wks?|fortnights?|months?|mths?|mnths?|mos?)"
        rf"|(?:first|1st|last|final)\s+{_NUM}\s+(?:quarters|qtrs)"
        rf"|(?:last|final)\s+(?:quarter|qtr)){_NTH_OF}{_NTH_TARGET}\b{_NOT_ENDING}",
        _p_sub_period,
    ),
    Rule("part_of_named", _PART_OF_NAMED, _p_part_of_named),
    Rule("final_quarter", r"\bthe\s+final\s+(?:quarter|qtr)\b(?!\s+(?:of|in)\b)", _p_final_quarter),
    # Not a week's or a month's number: "month 3 of FY24" is never its 3rd day.
    Rule(
        "nth_of",
        r"\b" + "".join(rf"(?<!{w} )" for w in ("week", "weeks", "wk", "month", "months", "mth"))
        # Nor a plain number of a year, "3 of FY25", unless "day" is before it. REGRESSION: "In
        # Q2, 3 of 2024" had the 3rd of January in it.
        + rf"(?:{_AFTER_DAY}|(?!\d{{1,2}}\s+of\s+(?:the\s+)?"
        + rf"(?:{_YEAR_WORD}{_SEP}'?\d|(?:19|20)\d{{2}}\b)))"
        + rf"(?:the\s+)?{_ORD}\s+of\s+{_PART_TARGET}\b",
        _p_nth_of,
    ),
    # "15 March 2024", "01may 2018", "15 Mar 24"; "Mar 15 14:30:00" (syslog); "March 15
    # 2024", "March the 15th"; "2024 March 15"; "January first, 2024". After the rules that
    # take a day out of something larger: "1-15 March", "15th of March", "first Monday of".
    _from_tokens("day_month_year"),
    _from_tokens("syslog"),
    _from_tokens("month_day_year"),
    _from_tokens("year_month_day"),
    _from_tokens("month_ordinal_word"),
    # Before "fiscal_month": both open with a bare number, and "3 months ago" would
    # otherwise read as "the 3rd month".
    Rule("older_than", rf"\b{_OLDER_THAN}\b", _p_older_than),
    Rule("age_bound", rf"\b{_AGE_BOUND}\b", _p_age_bound),
    Rule("ago", rf"\b{_COUNT}\s+{_UNIT}\s+(?:{_AGO_WORDS})\b", _p_ago),
    # Singular "month" only: an ordinal position is "the third month", never "months".
    Rule(
        "fiscal_month",
        rf"\b(?:the\s+)?{_ORD}\s+month\b{_NOT_COUNTED_ON}{_YEAR_SUFFIX}",
        _p_fiscal_month,
    ),
    Rule(
        "relative_fy",
        rf"\b{_DIRWORD}\s+(?:{_NUM}\s+)?(?:{_FY_WORD}|{_CY_WORD})\b",
        _p_relative_fy,
    ),
    Rule(
        "relative", rf"\b{_DIRWORD}\s+(?:{_COUNT}\s+)?(?:{_BASIS_WORD}\s+)?{_UNIT}\b",
        _p_relative,
    ),
    Rule(
        "this_period",
        rf"\b(?:this|current|present)\s+(?:(?:{_BASIS_WORD}\s+)?{_UNIT}|{_FY_WORD}|{_CY_WORD})\b",
        _p_this,
    ),
    # "till date", "as on date": today, as statements are asked for. Before day_keyword.
    Rule(
        "till_now",
        r"\b(?:(?:up\s*)?(?:till|until)\s+(?:the\s+present|date|dated|dt|now|present)"
        r"|upto\s+(?:date|dated|dt|now)|up\s+to\s+now"
        r"|as\s+(?:on|of|at)\s+(?:date|dated|dt)|as\s+(?:of|at)\s+now)\b",
        _p_till_now,
    ),
    # "to present", "to now", "-present", "to date": today, but only as the end of the date
    # before it -- "we want to present the results" is not one.
    Rule(
        "to_now",
        r"\b(?:to|through|thru)\s+(?:the\s+)?(?:present|now)\b"
        r"(?!\s+(?:the|a|an|our|your|their|this|that|these|those|it|them|you|we|us)\b)"
        # "up to date" only here, as the end of a date: on its own it is an adjective.
        r"|\bto(?:\s+|\s*-\s*)date\b|\bup\s+to\s+date\b|\bto\s+this\s+day\b"
        r"|\b(?:(?<=-)|(?<=-\s))(?:present|now|date)\b",
        _p_till_now,
    ),
    Rule(
        "day_keyword",
        rf"\b(?:(?:the\s+)?day\s+(?:before\s+{_YESTERDAY}|after\s+{_TOMORROW})"
        rf"|{alt(_DAY_WORDS)})\b",
        _p_day_keyword,
    ),
    Rule(
        "units_back",
        rf"\b{_UNITS_BACK}\s+{_BACK_UNIT}\b{_UNITS_BACK_END}",
        _p_units_back,
    ),
    Rule(
        "unit_before_last",
        rf"\b(?:the\s+)?{_UNIT}\s+(?:before\s+last|after\s+next)\b",
        _p_unit_before_last,
    ),
    # After day_keyword, which keeps "the day before yesterday" whole.
    Rule(
        "unit_before",
        r"\b(?:the\s+)?(?:day|week|fortnight|month|quarter|half|year)\s+(?:before|after)\b"
        r"(?!\s+(?:last|next|yesterday|tomorrow)\b)",
        _p_unit_before,
    ),
    Rule("part_of_day", r"\b(?:this\s+(?:morning|afternoon|evening)|tonight)\b", _p_part_of_day),
    # Read only to say why there is no answer.
    # "the past few weeks", "in recent months", "a few weeks from now" as well: no answer
    # either way, but now a reason.
    Rule(
        "vague",
        r"\b(?:recently|lately|the\s+other\s+day|some\s*time\s+(?:ago|back)"
        r"|a\s+(?:little\s+)?while\s+(?:ago|back)|(?:not\s+)?long\s+ago|ages\s+ago"
        r"|a\s+long\s+time\s+ago"
        r"|(?:a\s+)?(?:few|several|some|many|number\s+of)\s+(?:days?|weeks?|months?|years?)"
        r"\s+(?:ago|back|from\s+now)"
        r"|(?:in\s+)?recent\s+(?:days|weeks|months|years)"
        r"|(?:(?:over|in|during)\s+)?(?:the\s+)?(?:past|last|previous|next|coming)"
        r"\s+(?:few|several|many)\s+(?:days|weeks|months|quarters|years)"
        r"|in\s+(?:a\s+)?(?:few|several)\s+(?:days|weeks|months|years))\b",
        _p_decline("{text!r} is too vague to answer: it names no period"),
    ),
    # "every first Monday of the month" as well. REGRESSION: it was this month's first
    # Monday.
    Rule(
        "recurrence",
        rf"\b(?:every\s+(?:other\s+)?(?:(?:{_NTH}\s+)?{_WEEKDAY_ALT}|day|week|fortnight|month"
        rf"|quarter|year|weekday|weekend|{_NUM}\s+{_UNIT})"
        rf"|(?:every|each)\s+{_FROM_THE_END}\s+(?:{_END_UNIT}))\b",
        _p_decline("{text!r} recurs; it is not one period, so it is not resolved"),
    ),
    # "the summer months of 2024" and "summer-2024" as well. REGRESSION: the first was the
    # whole of 2024.
    Rule(
        "season",
        r"\b(?:(?:last|this|next|past|coming|the)\s+)?(?:spring|summer|autumn|fall|winter)"
        r"(?:\s+months)?(?:\s+(?:of\s+)?|-)(?:(?:19|20)\d{2}(?:\s*/\s*\d{2,4})?|'\d{2})\b"
        r"|\b(?:last|this|next|past|coming)\s+(?:spring|summer|autumn|fall|winter)\b",
        _p_decline(
            "{text!r}: seasons fall in different months north and south of the equator, so "
            "this is not resolved; name the months"
        ),
    ),
    # Before weekday_rel and weekday, which take the weekday and leave the week behind.
    Rule(
        "weekday_of_week",
        rf"\b{_WEEKDAY_ALT}(?:\s*(?:-|to|through|thru|till|until)\s*{_WEEKDAY_ALT})?"
        r"\s+(?:of\s+)?(?:the\s+)?(?:last|previous|prior|this|next|following|coming)\s+week\b",
        _p_weekday_of_week,
    ),
    Rule("weekday_rel", rf"\b(?:{_DIRWORD}|this)\s+{alt(WEEKDAY_NAMES)}\b", _p_weekday),
    Rule(
        "quarter_list",
        rf"\b(?:{_QUARTER_LIST}{_QUARTERS_OF}|{_QUARTER_COMMAS}{_COMMAS_OF})\b",
        _p_quarter_list,
    ),
    Rule(
        "half_list",
        rf"\b(?:{_HALF_LIST}{_QUARTERS_OF}|{_HALF_COMMA}{_COMMAS_OF})\b",
        _p_half_list,
    ),
    Rule(
        "quarter",
        # "Q1-end 2024" is Q1 2024, as "year-end 2024" is the year. REGRESSION: it was a
        # span from Q1 to the end of 2024.
        rf"\b(?:{_QWORD}\s*[1-4](?!\d)|{_NOT_HOW_MANY}{_ORD}\s*{_QWORD}{_NOT_COUNTED_ON})(?:-end\b)?"
        rf"{_YEAR_SUFFIX}\b",
        _p_quarter,
    ),
    Rule(
        "half",
        # "1HFY24": the FY may touch the H, as it may the Q of "3QFY24".
        rf"\b(?:h\s*[12](?!\d)|half\s*[12](?!\d)|[12]\s*h(?:\b|{_H_FY})|{_NOT_HOW_MANY}{_ORD}\s+{_HWORD})"
        rf"{_YEAR_SUFFIX}\b",
        _p_half,
    ),
    # Read only to say why there is no answer.
    Rule(
        "how_many_quarters",
        rf"\b\d{{1,2}}\s*(?:quarters|qtrs|halves)\b{_NOT_COUNTED_ON}",
        _p_decline("{text!r} is how many, not which; for one of them write 'Q3' or 'H2'"),
    ),
    _from_tokens("dashed_month_day"),  # "Mar-15-2024"
    _from_tokens("dashed_month"),  # "Mar-24": the hyphen settles "jan 24" as a month
    Rule(
        "decade",
        rf"\b(?:the\s+)?(?:(?:1[89]|20)\d0'?s|{alt(DECADE_WORDS)})\b|\bthe\s+'?\d0s\b",
        _p_decade,
    ),
    # "the March quarter 2024": the quarter that ends in March. Ahead of the month rules.
    Rule(
        "month_quarter",
        rf"\b(?:the\s+)?{_MONTH}\s+(?:quarter|qtr)\b{_YEAR_SUFFIX}",
        _p_month_quarter,
    ),
    Rule("cob", r"\b(?:eod|cob|eob)(?:\s+(?:on\s+)?" + alt(WEEKDAY_NAMES) + r")?\b",
         _p_close_of_business),
    # "March 2024", "June, 2013", "March of the year 2013", "Mar'24", "June' 2018", "June FY
    # 2024-25", "Jun-FY25", "March last year" -- where "June - FY25", spaced, is a range.
    # REGRESSION: a rule that took "Jun FY25 - 15" as one fiscal year failed on it and lost
    # both ends.
    _from_tokens("month_year"),
    # "last March", "this March", "next March": the nearest one, as "last Monday" is.
    Rule(
        "month_nearest",
        rf"\b(?:last|this|next|previous|coming)\s+{_MONTH}\b(?!\s*(?:\d|'))",
        _p_month_nearest,
    ),
    Rule("year", rf"\b{_YEAR_WORD}{_SEP}'?\d{{2,4}}\b", _p_year),
    _from_tokens("month"),
    # "Monday next" -- British for next Monday. Not "Monday next week", read above.
    Rule("weekday_next", rf"\b{alt(WEEKDAY_NAMES)}\s+next\b(?!\s+{_UNIT})", _p_weekday),
    Rule("weekday", rf"\b{alt(WEEKDAY_NAMES)}\b", _p_weekday),
    # Weak, like a bare month: "W42" is as likely a part number as a week, so in balanced
    # mode it needs a cue. The explicit forms above never do.
    Rule("week_bare", rf"\bw\s*\d{{1,2}}\b{_WEEK_YEAR_SUFFIX}", _p_week_bare),
    Rule("bare_year", rf"\b{_BARE_YEAR}\b", _p_bare_year),
    # "in '24": weak, like a bare year. The apostrophe is outside the match -- no word
    # boundary comes before it -- so the wrangler widens the span over it.
    Rule("quoted_year", r"\b(?<=[\s(]')\d{2}(?![\d'])\b", _p_quoted_year),
    # Last, and starting at the digit rather than at "the": the scanner takes the leftmost
    # match, so swallowing the article would beat the quarter rule to "the 5th quarter"
    # whatever the order here says. The cue check allows the article instead.
    # ...and only at the end of a clause. "on the 15th" is a date; "on the 3rd floor",
    # "the 2nd round", "for the 3rd time" are not, and a following noun is what tells them
    # apart. "the 15th of March" is the nth_of rule's job, not this one's.
    Rule("ordinal_day", r"\b\d{1,2}(?:st|nd|rd|th)\b(?!\s*\w)", _p_ordinal_day),
)
