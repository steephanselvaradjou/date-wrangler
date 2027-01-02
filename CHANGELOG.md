# Changelog

Every release, newest first. From 1.0.0 the public API follows semantic versioning: a
change that breaks existing callers comes only with a new major version. Entries marked
**changes answers** return different dates or confidence for text that parsed before.

The full notes for each release, with examples, are on the
[releases page](https://github.com/steephanselvaradjou/date-wrangler/releases).

## Unreleased

### Added

- A part of a period named before it: `last year's first 3 quarters`, `FY25's last quarter`,
  `last month's last week`, `2025 first 3 months`, and `first 3 quarters 2025`. Each is read as
  `the first 3 quarters of last year` is. **Changes answers:** `last year's last month` was all
  of last year and last month, both at full confidence. With no `'s`, a plain year is taken only
  where a year is what comes next: `in 2025 first 3 months`, not `Rent: 2025 first 3 months`.
  `first 3 months 2025-26` was both years, and is refused with a reason unless the year is a
  fiscal one, as `the first 3 months of 2025-26` is.
- Weeks listed with the word said once: `KW 10 and 12 of 2027`, `calendar weeks 10, 11 and 12
  2027`, `weeks 10 and 12`. **Changes answers:** `KW 10 and 12 of 2027` was this year's week 10
  and all of 2027, and `weeks 10 and 12` was nothing. `KW 10 and 12 people` is still one week,
  and `weeks 2 and 3` with no year, which may be a month's, is still not read.
- A weekend of a period: `the first weekend of March`, `last weekend of June 2026`, `last year's
  first weekend`, `the second last weekend of the month`. It begins on a Saturday inside the
  period. **Changes answers:** each was the weekend nearest today, most often flagged, beside
  the whole period.
- A weekday or a working day of a period named before it: `next month's last Friday`, `March
  2027's second Tuesday`, `next month's last working day`. **Changes answers:** the first was
  all of next month, and last Friday, both at full confidence.
- A quarter of a half: `the first quarter of H2`, `H1 2025's last quarter`. **Changes answers:**
  `first quarter of H2` was this year's Q1, flagged.

### Fixed

- `The year ran January to December 2025.` is the whole year. **Changes answers:** a month with
  no year of its own was dropped unless a word such as "sales" or "in" was near, so this was
  December 2025, and `January and March 2027 were good` March alone, at full confidence. A month
  now counts when it is joined to a date with its year written. In a list, one that is also a
  name counts only before the month after it, and not after a word with a capital: `We met April
  and March 2027 was cold` and `Theresa May and June 2027` are each about one month. With
  `strictness="strict"` even `Jan to Mar 2024` was March alone.
- `March 2027, week 2` and `week 2, March 2027` are the second week of that March, as `week 2 of
  March 2027` is. **Changes answers:** the first was the second week of January 2027, at full
  confidence, and `March week 2` this January's. So is `March week 2 last year` of last March.
  Another week on the line is that month's too, whatever joins them -- `March 2027, week 1
  through week 3`, `week 1 vs week 3, March 2027`, `March 2027: week 1 - design, week 2 - build`
  -- unless it has a year or a word such as "fiscal" of its own, or is counted from something
  else, as `week 4 of training` is. Weeks past five are still the year's. `week 5 of February
  2027`, which has four, is refused with that reason, and so now is `February 2027, week 5`.
- A list under a month: `- week 1: design` below `March 2027` is that March's first week, and `-
  5 March` a day of 2027. **Changes answers:** the dash was read as "to", and it ran from March
  2027 to January 2028, at full confidence. With a week past five in the list they are the
  year's. A dash that opens a line still joins two days, `1 March 2027` and below it `- 5 March
  2027 only`, where nothing else shows a list, and `1 March 2027 - week 1 kickoff` no longer
  runs to the next year.
- `week 2 - 5 engineers on leave`, `week 3 - 5% growth` and `week 1 - 12 people joined` are one
  week. **Changes answers:** the number was taken for the last week of a run, as it still is in
  `week 2 - 5`, `week 2 - 5 sales` and `weeks 2 - 5`.
- `the first week of 2027 March` is in March. **Changes answers:** it was the first week of
  January 2027, at full confidence.
- `the first week of Jun-25` and `the first Monday of Jun-25` are in June 2025. **Changes
  answers:** the year was dropped, and they were this June's.
- `the first Monday of month 3` is no longer the first Monday of this month. **Changes answers:**
  the number was left out, at full confidence.
- A list that goes from a December straight to a January, or from a Q4 to a Q1, goes on into
  the next year: `December and January 2027` is December 2026 and January 2027, `December 2026
  and January` the same, `Q4 2026, Q1 and Q2` ends in June 2027, and `Oct, Dec and Jan 2027`
  starts in 2026. **Changes answers:** all of them were of the one year written. `December vs
  January 2027`, `January and December 2027`, `Q4 and Q1 this year` and `In 2027, December and
  January` read as before.
- `1-5 December, 24-26 December` is two runs of days. **Changes answers:** the 24 was taken
  for the year, and it was 1 to 26 December 2024, at full confidence. After a comma two digits
  that count up to the day after them are a day, unless that date has its year so too: `15 Mar,
  24 - 28 Apr, 24` reads as before.
- In a list with several years each date takes the next one written: `Nov and Dec 2026 and Jan
  2027` starts in 2026, and `Q1 and Q2 2025, Q1 and Q2 2026` is four quarters. With the years
  first, `2024 Q1, Q2, 2025 Q1, Q2`, it is the one before. **Changes answers:** each took the
  last year of the list.
- A list of thousands of weeks takes time in proportion to its length, not its square.
- A long run of blanks between `Friday` and what follows takes time in proportion to its length.
- `3 quarters` is how many, as `3 months` is, and is refused with that reason. **Changes
  answers:** it was the third quarter, so `sales fell 3 quarters in a row` was this year's Q3,
  and `3 quarters of 2025` was that of 2025 at full confidence. The year of `3 quarters of 2025`
  and `last year 3 quarters` is read whole and flagged at 0.5, as is the bound of `3 quarters up
  to March 2025`; `3 quarters 2025` is not read. `3rd quarter`, `3 quarter 2025` and `Q3` are
  the third quarter as before. The same goes for `2 halves`.
- `this year Q1 vs last year Q1` compares two quarters. **Changes answers:** after `vs`, `to` or
  `than`, `last year Q1` was all of last year and this year's Q1. It still is where the sentence
  goes on, as in `compared to last year Q1 showed growth`, unless a quarter of another year is
  set against it: `this year Q1 vs last year Q1 sales`.
- `SqlDialect.bigquery()` writes a backtick inside a column name after a backslash, and a
  backslash twice, as BigQuery reads them. The backtick was doubled, as in MySQL, so a name with
  both signs could end early. Only names with one of the two are written differently. For an
  engine with no preset there is `SqlDialect(..., escapes="backslash")`; `"doubled"` is the
  default. Take column names from your own code or an allow-list, as before, and never from a
  user.

## 2.8.0 — 2026-12-29

### Added

- `week_numbering`, for `week 10 of 2026`. ISO weeks stay the default. With `january_1`, as
  in the US and Excel, week 1 is the week that holds 1 January and weeks start on
  `week_starts_on`. `2026-W10`, `CW10`, `KW 10` and `ISO week 10` are ISO weeks on either.
  The tool takes it too, `--week-numbering` on the command line, and reports it when it was
  left out and changes an answer.
- `assumed=` on `tool.resolve_dates` and `tool.call`: the settings in `config=` that nobody
  chose. They are reported in `assumptions` when they changed an answer, as a setting left
  out is. The notes say what the config holds, not the library's default.

### Fixed

- A span with no year that runs over the year's end is the latest one begun, on either
  basis. **Changes answers:** on an April fiscal year, asked in December 2026, `between 15
  March and 20 April` was March to April 2027 and is that of 2026. On the calendar year,
  asked in June 2026, `November to January` was the coming winter's and is the last one's.
  With a year on either end, with a weekday that says which year, or once the span has
  begun, nothing changes.
- A year counted from this one reaches the whole list or span, as a written year does.
  **Changes answers:** `January and March last year` was this January and last March, and `Q1
  to Q3 last year` was this year's. `Q1 vs Q2 last year` still sets this year's Q1 against it.
- `last year's Q1`, `last year Q1`, `Q1 two years ago` and `Q1 the year before last` are one
  quarter. **Changes answers:** each was the whole year at full confidence, with this year's
  Q1 beside it.
- `Q1 last year vs Q1 2024` compares 2025 with 2024. **Changes answers:** the first took both
  years, and was 2023's at full confidence. `Q1 2024 vs Q1 the previous year` is still 2024
  and 2023. `Q1 2024 to Q3 last year` ends in 2025; it ended in 2024.
- A Kelvin sign for the `k` of `week` before a date, as in `week of last Monday`, no longer
  raises `KeyError`.
- The first call in a process is several times faster. On one laptop `last month` took
  1.7 seconds after importing 2.7.1 and now takes 0.3, and `sales in March 2025` took 2
  seconds and takes 0.15. Every rule was compiled for the first text read, and all of them
  again for the first with an accent in it. Now each is compiled the first time a word could
  open it. No answer changes.

## 2.7.1 — 2026-12-26

### Added

The examples are as of Wednesday 18 June 2025.

- Counted weekdays: `two Fridays ago` is 6 June, and `two weekends from now` 5 and 6 July.
  `the last 3 Mondays` and `last 2 weekends` are the whole span from the first to the last,
  flagged at 0.5, since the days between are not meant.
- Counts in words above twelve: `twenty days ago`, `last thirty days`, `one hundred and eighty
  days from 1 April`. **Changes answers** where the last word was read alone:
  `twenty-five days ago` was 5 days ago.
- `2 to 3 weeks ago`, `2-3 weeks ago`, `between 2 and 3 weeks ago` and `in 2 to 3 weeks` are the
  whole span, and `5 or 6 days ago` is two days. **Changes answers**: the first number was
  dropped. Where it may be something else's, `gate 4 or 5 days ago`, or a word before them is
  not read, `since 2 to 3 weeks ago`, the second is still read alone and flagged at 0.5.
- `older than 90 days`, `newer than 30 days` and `more than 90 days old` are everything before
  or after that day, as `more than 90 days ago` is. What may be somebody's age, `older than 18
  years`, is refused with that reason unless it is all there is, or said of something kept:
  `records older than 7 years`.
- `L30D`, `L7D`, `L4W`, `L4Q`, `L5Y`, by themselves or beside a figure: `revenue L30D`,
  `L30D churn`. Anywhere else, `part no. L30D`, one may be a part number or a postcode, and is
  refused with that reason.

### Fixed

- **Changes answers.** `3 days after the Monday before last` counts from that Monday. It
  counted from last Monday, a week late.
- **Changes answers.** A year to date with an end after "to", and no year written, ends at
  the latest one begun rather than one still to come. Asked in June 2025,
  `YTD to September` is January to September 2024, as `YTD September` and
  `YTD through September` already were; it was January to September 2025. The same for
  `YTD to 15 September`, `YTD to Q3` and `fiscal YTD to March`, which was the whole of the
  fiscal year in progress. A day later in the month in progress is still this year's:
  `YTD to 30 June` ends this June, as `YTD to June` does.
- **Changes answers.** `YTD to March 2024` is January to March 2024. It was the year to
  date and March 2024, two answers.
- **Changes answers.** A span with a week number at one end, on a fiscal basis or in the days
  around New Year, no longer lands a year out. On a fiscal basis in June 2025,
  `week 50 to week 2` is December 2025 to January 2026; it ran to January 2027.
- **Changes answers.** A to-date runs to the month or day written with it. The examples are
  as of 15 June 2025.
  - `YTD through March 15` ends on the 15th; it was all of March. `YTD 15 March` and
    `YTD as of 15 March 2024` are one answer, not the year to date and a day. A number
    that counts something else is still left alone: `YTD March 12 deals` is all of March.
  - `FYTD March`, `CYTD March`, `QTD March`: the March was dropped, and they ran to today.
  - `2024 YTD to March`, `FY24 YTD to September`: the end is in the year given. They ran
    on into 2025. `2024 YTD March` was all of 2024.
  - `last YTD to March`, `YTD March last year`: January to March 2024. The first ran to
    March 2025, and the second was this year's.
  - `MTD to March` is March and `QTD to March` its quarter. They ran to March 2026.
  - `2024 MTD to March` is March 2024 and `last QTD March` last quarter's; both dropped the
    March. `March MTD` is March, and `March YTD 2024` is of 2024, which was dropped.
    Where the number may be a count, as in `March MTD 2024 orders`, it is left out and the
    reading flagged at 0.5.
    `YTD December FY24` and `December FY24 YTD` end in December 2023, inside FY24; they
    were a year late, and `December FY23 YTD` was too, its year dropped. `last MTD March`,
    in June, names a month that was not last month, and is flagged at 0.5 rather than read
    without it.
  - `before YTD to March`, `since QTD to 15 March`: the word before is kept, as it is in
    `before YTD March`. It was dropped.
- **Changes answers.** `the 2nd last Monday of June`, `the second to last day of the month`,
  `the penultimate week of 2024`, and `next to last`, count back from the end. "second last"
  was the last one, "second to last" a span from the second to the last, and "penultimate"
  was not read. `every penultimate Friday of the month` recurs, and is refused with that
  reason. `from the 2nd to last Monday of June` is still a span.
- **Changes answers.** `week 2 and 3 of FY25`, `week 2, 3 and 4 of FY25`,
  `month 2 or 3 of FY25`: each week or month of FY25, as `weeks 2 and 3 of FY25` is.
  "3 of FY25" was the 3rd of April. The same for `Q2 and 3 of FY25`, `FY25 week 2 and 3`
  and `week 2 and 3 of June`.
- **Changes answers.** `the second last month` and `second to last quarter` are the month and
  quarter before last, at 0.8. They were last month, and a span. `the second last Friday`,
  which may be of the month or the one before last, is flagged at 0.5. `she came second last
  month` is still last month.
- **Changes answers.** `Q1 vs Q1 2024` and `YTD to March vs YTD to March 2024` compare this
  year's with 2024's. Both sides were 2024. `Q1 vs Q1 FY25` compares two fiscal quarters.
  `Q1 vs Q1 2024 and Q2 vs Q2 2024` is two such pairs, and `Q1 and Q2 vs Q1 2024` is this
  year's two. `Q1 vs Q2 2024` still shares the year. A year to date never takes the year it
  is compared with: `YTD to March vs 2024` is this year's, as `YTD March vs 2024` is.
- **Changes answers.** Words that make a period another one are read with it. They were
  dropped, most at full confidence. The examples are as of Wednesday 18 June 2025.
  - `the weekend before last` is 7 and 8 June, not the weekend to come; `the Friday before
    last`, `the Friday after next` and `the weekend after next` too.
  - `last month but one`, `last quarter but two`, `last Friday but one`, `the next to last
    month`: April for the first and the last. They were May.
  - `more than 30 days ago` is everything before 19 May, and `less than 30 days ago`
    everything after it; `at least`, `at most`, `no more than` and `just over` as well. Each
    was the one day. They are measured to the day: `more than 3 months ago` is before 18
    March. "More than" bounds the date at the start of a line, or after a word for something
    done once: `orders placed more than 30 days ago`. `10% more than a year ago` is still
    compared with last year.
  - `5 business days from March 3` is 10 March; it was everything from the 3rd on.
    `14 March 2025 + 3 business days` is 19 March; it was the 14th.
  - `H1 and 2 of 2024`, `Q2, 3 of FY25`, `FY25 Q2 and 3`, `2025 week 2 and 3`: each half,
    quarter or week. The last number was a day, or dropped. `3 of 2024` is no longer the 3rd
    of January; `day 3 of FY25` is still its third day.
- **Changes answers.** A count from something that was not read is refused, with the reason:
  `2 days before the launch`, `3 weeks after delivery`, `a year after the merger`. Each was
  counted from today, at full confidence. `6 months before`, with nothing after it, is as it
  was.
- **Changes answers.** Where such words are seen but not read, the answer is flagged at 0.5:
  - some of a period's days: `Mondays in March`, `weekdays last week`, and `every Monday in
    March`, which is still March. `every day in March` is not flagged.
  - what is left out: `everything but March`, `last month except Monday`. `2026 except Q1`
    is 2026, and 2026's Q1, both flagged; it was this year's Q1, the 2026 dropped.
    `2025 excluding VAT` leaves out no days, and is not flagged.
  - a limit that may mean two things: `we sold more than a year ago`, `more than 2 weeks
    from now`; and `the weekend of the wedding`, `within 2 weeks after the launch`,
    `within 2 weeks after 1 April`.
  - a count from a date of which one number was read: `2 to 3 weeks from 1 April` is still
    three weeks on.
  - the other side of a limit: `not placed more than 30 days ago`.
  - days read as the last of them: `the 2 weeks from 1 April`, `the 3 days before 1
    April`.
  - `last fortnight but one`, `last FY but one`, `we closed every ticket last week but one`.
- **Changes answers.** `newer than 1 March` and `more recent than Q1` are everything after it;
  they were the day and the quarter. `3 Mondays in June` is how many, not the third.
- `1 month before 30 March 2025` is 28 February. It was nothing.
- Two long texts no longer slow parsing: a list of small numbers, `1, 2, 1, 2, ...`, which
  took over a second for 2,000 characters, and `over 3 days ago` many times over, which took
  25 seconds for 32,000.
- `substitute(keep_text=True)` run again on `Q1 vs the quarter before` adds nothing. It wrote
  the dates of "the quarter before" once more on every pass.
- A long run of blanks between a month and YTD no longer slows parsing: 4,000 of them took
  over ten seconds.

## 2.7.0 — 2026-12-22

A count from a named day now lands on that day. "a week from today" is one day, a week on;
it was the whole week after this one. "2 weeks ago", which names no day, is still that week.

### Changed

- **Changes answers.** A count from today, tomorrow, yesterday or a weekday is the day it
  lands on, as a count from a written date already was: `a week from today`,
  `3 months from today`, `2 weeks from tomorrow`, `3 days before tomorrow`,
  `a week from Friday`, `two weeks from next Monday`. `a week from today` and
  `3 months from today` were the week and the month; `2 weeks from tomorrow` was tomorrow;
  `a week from Friday` was Friday at confidence 0.5. A day counted from today now reports
  the calendar basis, as `today` does: `10 days from today` keeps its day.
- **Changes answers.** `1 month from today`, `1 quarter from Friday`,
  `1 month from 15 March 2025`: a month or a quarter on. They were fiscal month 1 or Q1,
  with "from today" a second answer running on from today.
- **Changes answers.** `a week ago today`, `a year ago yesterday`: the day counted back.
  They were the whole week or year back, with today or yesterday as a second answer.
- **Changes answers.** A fortnight is fourteen days, not a week of the calendar:
  `a fortnight ago` and `in a fortnight` are the day fourteen days away. They were the
  week two weeks away. `last fortnight` and `next fortnight` are unchanged.

### Added

- `benchmark/`: 392 date phrases with the ranges they mean, worked out independently of
  this library, and a script that scores readers against them. date-wrangler's misses are
  listed and kept in step by a test.
- `SECURITY.md`, and in the README: what counts as a breaking change, and what `.sql()`
  puts into a query.
- A coverage badge, from a CI job that uploads to Codecov.

### Internal

- `rules.py` and `wrangler.py`, 2,900 and 2,700 lines, are split into modules of 300 to 600
  lines each, by stage and by kind of rule. Nothing moved changes an answer: every phrase
  in the test suite reads the same under 24 settings before and after. Both modules still
  export what they did.
- The memory of rule readings is kept per configuration's settings rather than per object,
  so a configuration built per request with the same settings shares one.
- Three patterns that slowed quadratically on a long run of blanks are rewritten to match
  the same text in linear time. Each is only applied to a few characters, so no call was
  slow, but the test that times every pattern now covers every module in the package.

## 2.6.1 — 2026-12-12

Fixes from a full review of 2.6.0. Long runs of blanks no longer slow parsing down; a
span over a new year in a list keeps its year; the agent tool, `previous()`,
`year_earlier()` and `WranglerConfig` each lose a bug. **Changes answers** in the three
families marked below. Every answer that differs from 2.6.0 -- over 7,650 phrases under
eight configurations on three days -- is in one of them; the release checks that showed
it are now in the repository (`scripts/`).

### Fixed

- A long run of blanks -- spaces, tabs, newlines, no-break spaces, as text from PDFs and
  fixed-width tables holds -- cost time in proportion to its length squared, and after
  "week" its cube: "week" and 2,000 spaces took over three minutes to parse, "2024" and
  8,000 spaces two seconds. Every pattern now costs time in proportion to the run; 20,000
  blanks parse in milliseconds. Each pattern matches exactly what it matched before. A
  test times every pattern after every word the rules spell out on a run four times as
  long, and fails on anything that grows faster than the run.
- **Changes answers.** A span that runs over a new year, listed or compared with a period
  that states the year, came back as its two ends, the first the later: "Nov to Feb and
  Jul to Sep 2025" gave November 2025, February 2025 and July--September 2025. It gives
  November 2024 to February 2025, and July--September 2025, as "Nov to Feb 2025" alone
  does; "Q4 to Q1 and Q3 2024" likewise. The year now reaches the span at its end only,
  as if written there.
- **Changes answers.** "w e f 1 March 2024", "w.e. f. 1 March 2024" and the other spaced
  spellings of "with effect from" were read as the day alone, not as the day onwards.
- **Changes answers** (text only). `format_range()` of an open-ended range under the
  rolling anchor named the whole month for a day inside it: "since the last quarter" on
  8 October 2026 is 8 July onwards, and read "July 2026 onwards"; it reads "8 July 2026
  onwards". A month is named only when the range begins (or ends) on its boundary. The
  dates were always right.
- `DateRange.previous()` of part of a month at month grain stretched to the end of the
  month before: 15--28 February 2025 gave 15--31 January, three days longer. It gives
  15--28 January. `year_earlier()` of days ending on 28 February moved the end to the
  29th in a leap year, a day longer: 10--28 February 2025 gave 10--29 February 2024. Each
  end now moves back a year as it is; only a whole month or a range starting on the 1st
  ends on the month's last day.
- The agent tool shared the lists of its default settings (`weekend`, `holidays`) between
  answers: a host that changed one answer's `settings` or `assumed` changed every later
  answer. Each answer gets its own copy.
- The agent tool given `today` as a `datetime` ignored its `timezone` argument and took
  the datetime's own date. It reads it in the timezone as `parse()` does, and refuses a
  naive datetime with a timezone as `parse()` refuses it, as a `ToolInputError`.
- `WranglerConfig` took `weekend` as a list and failed later, where the configuration is
  hashed, and took a string as a list of characters; took `holidays` that are not a
  collection; took `True` as a week start and as a weekend day; and took a non-integer
  `two_digit_pivot`, failing with a bare comparison error. Each raises `TypeError` naming
  the setting; a `weekend` list is taken as a tuple.
- `parse()` on a fiscal basis, with today between 1 January and the fiscal year's start in
  year 1, raised `DateRangeOverflow` for "since March" and the like, looking for a year
  before the first. It reads them as the calendar basis does.
- `parse(config=None)` raised `AttributeError`; it reads with the default configuration.
  Anything else that is not a `WranglerConfig` raises `TypeError` saying so.
- `DateMatch.from_dict()` given a `span` that is not a `[start, end]` pair raised
  `AssertionError`, and under `python -O` nothing at all until later. It raises
  `TypeError`, naming the span.

## 2.6.0 — 2026-11-18

The agent tool takes a whole configuration; a range gives the periods it is compared with
and the period that holds a day; a configuration can be described in plain words for a
model's prompt; ordinals listed before one unit are each read; four more SQL engines have
presets. A month with no year now follows `year_basis`, as a quarter does. **Changes
answers** on a fiscal basis, for months with no year, and on either basis for "since" a
month with no year and for spans ending on a period counted from today. Every answer that differs from
2.5.0 -- over 45,528 phrases under eight configurations on three days -- is in a family
named under Changed or Fixed; on the calendar, only the last two families under Changed
moved anything.

### Added

- `tool.resolve_dates(config=)` and `tool.call(arguments, config=)`: a host's whole
  `WranglerConfig`. The tool then reads exactly what `parse()` reads under it, including
  `of_year_basis`, which no tool argument can express -- "H1 of 2022" as the calendar half
  on a fiscal workspace. Every setting in it counts as given, so none is reported as an
  assumption; an argument the model sends still overrides it for that call. `strictness`
  defaults to the config's. The answer's `settings` now include `of_year_basis`.
- `DateRange.previous()`: the period just before, as long. Whole units step back by their
  own length and end where the range starts (Q1 FY26 gives Q4 FY25, "last 30 days" the
  thirty before); a period cut short gives the same stretch of the one before (month to
  date on the 17th: the 1st to the 17th of last month); anything else, as many days just
  before.
- `DateRange.year_earlier()`: the same period a year back. A week on the calendar's grid
  goes back 52 weeks, keeping its weekdays; everything else takes the same dates,
  including a week counted from a period's first day ("week 3 of FY25" gives week 3 of
  FY24).
- `DateRange.counted_in_period`: true for units counted from a period's first day ("week 3
  of FY25", "the 2nd week of January", "weeks 3-5 of FY25"), which `year_earlier()` needs
  to tell them from weeks on the grid. Not part of equality, and in `to_dict()` only where
  it is true.
- `tool.resolve_dates(comparisons=True)`: each match carries `comparisons: {previous,
  year_earlier}`, each with its first and last day, or null for an open-ended range. For
  the host to switch on; off by default and not in the model's schema.
- `period_of(day, grain, config=, basis=)`: the whole week, month, quarter, half or year
  that holds a day, by the rule the parser reads "the week of 5 October" and "the quarter
  of June" by -- a test holds the two together under every fiscal calendar, both bases and
  every week start. With `DateRange.split()` it gives the periods of a trend axis or a
  report, from one date to another.
- `describe(config, today=)`: how dates are read under a configuration, in one paragraph
  for a model's prompt -- what a year is and how a fiscal year is named, a period "of" a
  year, a month with no year, all-number dates, two-digit years, weeks, "last 3 months" and
  "last 30 days", business days. Every quoted example is the library's own reading of it
  on that day, and a test checks each one under some 200 configurations on five days.
- `SqlDialect` presets for four more engines:
  - `.redshift()`: Postgres's rules, `"date"` and `DATE '2025-04-01'`;
  - `.databricks()`, also Spark SQL: `` `date` `` and `DATE '2025-04-01'`;
  - `.fabric()`: the same as `.tsql()`, since a Fabric Warehouse and its SQL analytics
    endpoint speak T-SQL;
  - `.hana()`: `"DATE"` and `CAST('2025-04-01' AS DATE)`. HANA documents its typed
    literal only without a space, so the standard CAST is written instead.
- The README lists what every preset writes, and a test holds that table to the code.
  Taking quoting off a preset -- `dataclasses.replace(preset, quote_open="",
  quote_close="")`, for a condition whose column is a placeholder -- is documented and
  tested.

### Changed

- **Changes answers.** A month with no year is in the year in progress on `year_basis`.
  On a fiscal basis that is the fiscal year: with an April year, in November 2026
  "January" is January 2027, inside FY2027 with "Q4", where it was January 2026, a year
  apart from the quarter that holds it. Days, parts and weeks of such a month follow it
  ("15 January", "mid March", "the 2nd week of January"), and so do spans and lists made
  of them. "March last year" on that basis is FY2026's March, March 2026. The calendar
  basis is unchanged.
- **Changes answers.** "since" and a month or day with no year -- "since March", "since
  15 March" -- takes the latest such month that has begun, on either basis, because
  "since" points to the past: asked in February 2026, "since March" is from March 2025,
  where it was March 2026, a start still to come. "from", "after", "on or after", "not
  before", "by" and "until" may point ahead -- "the new price applies from 1 March" -- and
  keep the year in progress.
- **Changes answers.** A span ending on a period counted from today -- "15 March to last
  month", "March to today", "June to Friday" -- starts a year back when it would
  otherwise start after its end. It used to fall apart into two dates and a diagnostic,
  on either basis.
- A diagnostic or weekday note about such a month names the year it now falls in.

### Fixed

- **Changes answers.** Ordinals listed or run before one unit were read only at the
  last: "the 2nd and 3rd weeks of January" was the 3rd week alone, confidently, and "the
  2nd and 3rd Mondays of March" all of March. Each ordinal is now read exactly as its own
  phrase would be, and they join as any dates do -- a list after "and", "&" or a comma, a
  span after "to" or inside "between": "the 2nd, 3rd and 4th weeks of January", "the
  first and second quarters of 2024", "the first and last weeks of March", "the 2nd week
  and the 3rd week of January", "the 2nd to 4th weeks of January", "the 1st and 3rd months
  of FY25". "Mondays" is read as "Monday" is.
- A span from a period that says fiscal to a month -- "fiscal Q3 to August" -- was
  refused as running backwards: the month took "fiscal" from its partner, was given a
  calendar year to move on from, and read it as a fiscal label. It now runs forward to
  the next August, on either basis. The same mix-up would have moved "December to last
  fiscal quarter" back two years.
- A holiday given as a `datetime` was silently ignored: it passed the configuration's
  check but equals no `date`. `WranglerConfig` now keeps its day.

## 2.5.0 — 2026-11-17

For AI agents: one tool, `resolve_dates`, offered three ways -- a definition to hand a
model, an MCP server, and a skill -- with every decision made in the library, so all three
give the same answer. Parsing is about as fast as before, within 4%. It now reads fiscal
weeks, weeks and months numbered into a period, a fiscal year's end and a year's start as
written, where it read them as calendar periods, days, or this year's; a tax year as the
fiscal year, and `FY24 M3` as FY24's third month, where a word was dropped; it declines an
academic or school year's edges as it does the year itself; and a weekday on a week that
does not start on Monday falls on that weekday. **Changes answers** for those phrases.
None of the 5,982 answers the snapshot pins moved but the weekday's 14, under its
Sunday-week configuration; every other answer that differs from the parser before this
release -- over 2,638 phrases under eight settings, and the test suite's 7,202 under two --
is in a family named under Fixed.

### Added
- `date_wrangler.tool`: the tool's definition (`definition()`, plain JSON Schema that strict
  tool use accepts) and `call(arguments)`, which runs it on arguments as a model sent them.
  `resolve_dates()` is the same for Python callers. Each match comes back with `first_day`
  and `last_day` (inclusive), `reads_as`, `confidence`, `notes` (the diagnostics about its
  words, and an unwritten year) and `relative_to_today`, beside everything
  `DateMatch.to_dict()` gives.
- Assumptions. Each setting the caller left out -- the fiscal start month (every month)
  and label, the year basis, the date order, what `jan 24` means, the century of a
  two-digit year, the week start (Sunday and Saturday), anchoring, and today -- is tried
  at its other values, and listed only when that reads a date differently, with the dates
  it would be otherwise. `03/04/2024` reports the day-first order it assumed and the US
  reading; `13/04/2024`, which has one reading, reports nothing. With the fiscal start
  month left out too, the year basis is tried with every start month: `last quarter` is
  the calendar's on an April year and not on a February one, so it is reported. A
  two-digit year is reported only from `'30` to `'68`, where Windows and Excel read the
  other century. A business-day date reports the weekend and the holidays it assumed
  (Saturday and Sunday, none), found by reading it with a weekend no calendar has.
- The tool takes `weekend`, `holidays` and `two_digit_pivot`, and the CLI `--weekend`,
  `--holidays` and `--two-digit-pivot`.
- `tool.OUTPUT_SCHEMA`, the answer as JSON Schema.
- Arguments a model gets wrong come back as `ToolInputError`, a message naming what to
  change: an unknown argument, a month of 13, a date that is not `YYYY-MM-DD`.
- `date-wrangler-mcp`, an MCP server over stdio with the one tool, for Claude Desktop,
  Claude Code and other MCP clients; it declares the output schema. It needs the new
  extra, `pip install "date-wrangler[mcp]"`; a plain install is unchanged and pulls in
  none of it.
- `skills/date-wrangler`, an Agent Skill: when to resolve dates and how to read the answer,
  using the CLI.
- The CLI's `--json` is now the tool's answer. Every key it printed before is still there;
  `settings`, `assumptions`, `today` and each match's `first_day`, `last_day`, `reads_as`,
  `notes` and `relative_to_today` are new. The table prints assumptions other than today
  to stderr. New flag `--month-number`; `--week-starts-on` also takes a day's name.

### Fixed
- A fiscal week was a calendar one. `fiscal week 3`, `FY week 3` and `week 3 of the fiscal
  year` were ISO week 3 of the calendar year, "fiscal" dropped, and `week 3 of FY25`,
  `week 3 FY25` and `FY25 week 3` ISO week 3 of calendar 2025 or beside FY25. They are
  the fiscal year's third week, counted from its first day exactly as `the 3rd week of
  FY25` already was: 15-21 April 2024 with an April year. A run of two weeks, or a list of
  single weeks, is read whole, every week in the same year: `fiscal weeks 3-5 FY25`, `week
  3 to week 5 of FY25`, `week 3 to fiscal week 5`, `weeks 3 and 5 of FY25` -- where `weeks 3
  and 5 of FY25` was the 5th *day* of FY25. A list of runs is not: `weeks 3-5 and 7-9 of
  FY25` is as it was. A week number with nothing fiscal about it is still an ISO week,
  whatever `year_basis` says, as it is after an FY and a comma: `In FY24, week 3 of 2024`;
  and so is a calendar week, `CW 3 of FY25` or `KW3 FY25`, whatever year follows it.
- `week 3 of next year` and `week 3 last year` were this year's week 3, the year guessed.
  They are ISO week 3 of 2027 and of 2025.
- A week numbered in a month or a quarter -- `week 3 of January`, `week 3 of next month`,
  `week 10 of Q1 2025` -- was an ISO week beside the whole period. It is the period's own
  week, as `the 3rd week of January` is. `the 10th week of Q1` and `the 20th week of FY25`
  are no longer refused for having more weeks than a month: a quarter holds fourteen, a
  half 27, a fiscal year 53, the last of each cut short -- and so, on a fiscal basis, is a
  year written bare: `the 52nd week of 2024` is FY2024's, where a calendar year's numbered
  weeks are ISO weeks and it stays refused. A week a period has not got -- `week 10 of
  March` -- is refused with the reason. `to date` after one runs from that week to today:
  `week 3 of FY25 to date`.
- `month 3 of FY24` was the 3rd *day* of FY24, and `month 13 of FY24` the 13th: "month" was
  dropped. It is the third month, June 2023, as `the 3rd month of FY24` is; so are `month
  3 of the fiscal year`, `month 3 of 2024`, `FY24 month 3`, `fiscal month 3`, and the runs
  `months 3-5 of FY24` and `month 3 to month 5 of FY24`. A month a period has not got is
  refused with the reason.
- `FY24 M3`, as reports head a column, was FY24, "M3" dropped. It is FY24's third month,
  read at confidence 0.8 because "M3" may be the money supply: `FY24 M3 growth`. So are
  `FY24-M03`, `FY24M3`, `FY2024-25 M3`, the runs `FY24 M3-M5` and `FY24 M3 to M5`, and
  `FY24 M3 and M5`, two months. Only straight after the fiscal year and only `M1` to `M12`:
  before it, "M3" is a car or cubic metres as often as a month, and past twelve a road --
  `BMW M3 FY24`, `500 m3 FY24` and `FY24 M25 widening` read FY24 alone, as before.
- A tax year was the calendar year, "tax" dropped: `tax year 2024`, `tax year 2024-25`
  (half read and flagged), `tax year start 2024`, `tax year end`, `tax year to date`, `week
  3 of the tax year`; and `this tax year`, `last tax year` and `June of the tax year` were
  nothing. A tax year is the fiscal year on the configured calendar, read exactly as
  "fiscal year" is -- India's tax year, since April 2026, is its financial year -- so
  `tax year 2025-26` is FY2025-26, the year `AY 2026-27` assesses, and `tax week 3` and
  `tax month 3` are the fiscal year's. "tax" before anything but a year changes nothing:
  `tax day`, `tax YTD` (the tax paid so far). A fiscal calendar starts on the first of a
  month, so the UK's personal tax year, from 6 April, is read from 1 April.
- `fiscal-year 2024` and `financial-year 2024`, hyphened, were the calendar year 2024. They
  are the fiscal year, as `fiscal year 2024` is.
- `Q1 of the financial year 2024-25` was this fiscal year's Q1 beside the calendar years
  2024 to 2025, and so were `H1 of the financial year 2024-25`, `the first quarter of the
  financial year 2024-25` and `Q1 of the calendar year 2024`; `the last month of the year
  2024` was this year's December beside 2024. "the" was taken only straight before "year".
  Each is now that year's, as it is without "the".
- Weeks numbered after a fiscal year and counted in a quarter -- `FY25 weeks 3-5 of Q2`,
  `FY2024-25 week 3 of Q2` -- are that quarter's weeks, as `weeks 3-5 of Q2 FY25` are.
- A run backwards -- `FY25 week 5-3`, `months 5-3 of FY24` -- is refused with the reason,
  where it was read as one of its numbers or not explained.
- `fiscal year end` was the end of the calendar year, "fiscal" dropped, and `fiscal year
  start` its start. They are the end and the start of the fiscal year, as `the end of the
  fiscal year` is; so are `FY end`, `FYE`, `F.Y.E.`, `fiscal quarter end` and `fiscal half
  end`. With a year, `FYE 2024`, `FYE 24`, `2024 FYE`, `F.Y.E. 2024` and `fiscal year end
  2024` were the calendar year 2024, this fiscal year's end or nothing; they are the fiscal
  year that ends in 2024, April 2023 to March 2024 with an April year, whatever label it
  carries -- and so, now, are the long forms `fiscal year ended 2024`, `fiscal year ending
  2024`, `FY ending 2024` and `financial year ended 2024`, which were the calendar year 2024
  on a calendar basis, and on a fiscal basis with years named by their start a year late
  (October 2024 to September 2025 on an October year). `FYE FY24`, `FY24 FYE` and `FY24
  year end` are FY24 itself; `FYE-2024`, `FYE: 2024`, `fiscal year end, 2024` and `fiscal
  year close 2024` the fiscal year ending 2024; `Q4 FYE 2024` its fourth quarter, where it
  was this year's Q4 beside 2024. Two digits a unit or a measure follows are not a year:
  `FYE 12 months`, `fiscal year end 24 hours later`. A basis word before a period's end
  with a date after it keeps the reading it had: `fiscal quarter end June 2024` is still
  April to June 2024.
- A period's end or start named from this one dropped a word: `last month end` was all of
  last month and `last fiscal year end` all of last fiscal year, "end" dropped. Each is now
  that period's end, as `the end of last month` is; `this month end` is this month's, and
  `since last FYE` runs from the end of last fiscal year.
- A period named by where it ends could not be counted in or taken from: `month 3 of the
  fiscal year ending March 2025` was the 3rd *day* of this fiscal year beside March 2025,
  `week 3 of the half year ending June 2024` this year's week 3 beside the half, and `the
  last day of the quarter ended June 2024` 31 December beside June 2024. Each is read in
  that period: June 2024, 15-21 January 2024, 30 June 2024. `fiscal year end of 2024`,
  `FYE in 2024` and `FYE of FY24` -- the calendar year's end, or this fiscal year's,
  beside the year -- are the fiscal year ending in 2024 and FY24.
- `calendar year end 2024`, `2024 calendar year end` and `CY end 2024` were FY2024 on a
  fiscal basis -- "calendar" dropped -- and `CY end 2024` was the end of 2024, September to
  December, on any basis. Each is the calendar year 2024, as `year end 2024` is the year.
- `Revenue in 2024 year end rose 5%` was the year 4050: "in 2024 year" was read as 2,024
  years from now. A year with "year" after it is no count of years.
- `year start 2024` was the start of this year, 2024 dropped; it is the start of 2024, and
  `fiscal year start 2024` and `2024 F.Y. start` the start of the fiscal year 2024.
- `academic year start` and `the school year end 2024` were the calendar year's start or
  end. They are declined as a season, as `academic year 2015-16` is: an academic year does
  not start in January.
- `parse` could raise `KeyError` on odd text, `" '02 TO1MAR"`, under any configuration.
  A run of days the token reader declined was reported under the reader's own name,
  which no rule has, and could not be ordered against a rule's match at the same place.
  It is reported under its rule, `day_span`, with its reason -- so a diagnostic's `rule`
  reads `day_span`, where it read `days_month`. Found by the property tests; it had been
  there since 2.4.0 read runs of days.
- With `week_starts_on` set to anything but Monday, a weekday named in the current week
  fell on the wrong day: on a Sunday-start week "this Tuesday" and "Friday" were the
  Monday and the Thursday, "Monday through Friday" was Sunday to Thursday, and "COB
  Friday" a Thursday. The day was counted from the week's first day as if that were
  always a Monday. A test had pinned the wrong answer; it now holds every weekday under
  every week start. The default, Monday weeks, was never affected.

## 2.4.2 — 2026-11-03

The README, corrected and brought up to 2.4.1, so the project page on PyPI shows it. The
code is as in 2.4.1: the same answers, at the same speed.

### Documentation
- The README listed `AY 2015-16` among the phrases left unread; since 2.4.0 it is the
  assessment year, and is read. It now shows what 2.4.0 and 2.4.1 read: the assessment
  year, periods of a fiscal year named from this one, a year written once after months,
  spans side by side, runs and lists of days, labels run together with their year, and
  the open-ended and counted forms. `jan-24`, `jan/24` and `Jan-Mar 24` join the
  "`jan 24` — day or year?" table.
- `tests/test_formats.py` now holds every example the README shows; thirteen were held by
  no test.

## 2.4.1 — 2026-11-03

A year written once at the end of months, spans compared side by side, and a period of
the fiscal year named from this one -- each read as written, where 2.4.0 lost the year or
read the calendar. And parsing is faster: 8 to 23 per cent, with import about ten times
quicker. The API is unchanged. **Changes answers.**

### Faster
- `parse()` is 8 to 23 per cent faster than in 2.4.0 on every kind of text, with the same
  answers: at each word only the rules that can open with its first two characters are
  tried, where an alternation of all 64 was tried at every word.
- `import date_wrangler` takes about 0.1 second instead of 0.7 to 1.2: the scanning
  patterns are compiled when first needed, and the case-insensitive one only for text
  that is not ASCII. The first parse pays about 0.2 second for them.

### Fixed
- `Jan-Mar 24` ran from January to 24 March of this year. Two digits after the last month
  of a span or list of months are its year, as `Jan-Mar 2024` and `Jan-Mar'24` are:
  `Jan to Mar 24`, `Jan, Feb and Mar 24` and `Q1 to Mar 24` are of 2024 too. Left as a
  day on purpose: `Mar 24` on its own (as `month_number` says), beside a partner with a
  day (`Jan 15 - Mar 24`), with the month first (`Mar 24 to June`), and the month's last
  day (`Jan-Mar 31`), which ends the span where the month does.
- `Jan-Mar 2024 vs Jan-Mar 2025`, `Q1-Q3 2024 vs Q1-Q3 2025` and `Jan-Mar 2024 and
  Apr-Jun 2025` gave the first span's start the other side's year, and the span fell
  apart into two dates; wrong since 2.1.0 at least. A span that states a year keeps it.
- After `compare`, a dash or `through` inside a span was taken for the comparison:
  `compare Jan-Mar 2024 with Jan-Mar 2025` was four dates. Only `to` and `and` can carry
  a comparison, and only where no plainer word does: in `compare Jan to Mar 2024 with Apr
  to Jun 2024` each `to` is a span; `compare 2023 to 2024` still compares.
- `Mar/24` was nothing, where `Mar-24`, `Mar/2024` and `Q3/24` were read; it is March 2024.
- `tests/test_span_years.py`: 437 cases; 145 failed in 2.4.0.
- A period of the fiscal year named from this one was read on the calendar, with the
  fiscal year a second, unrelated date: `Q1 last FY` was January to March 2026, and `Q4
  of this fiscal year` and `the last quarter of this fiscal year` October to December
  2026. `June of this fiscal year`, `June last FY` -- and on the calendar `June previous
  year` -- lost June altogether. Each is now that period of that year: with an April
  year and today in FY27, `Q1 last FY` is April to June 2025, `Q4 of this fiscal year`
  January to March 2027. `the previous`, `the following` and `prior` work as `last` and
  `next` do, and `the fiscal year` alone is the one in progress.
- `the last month of the fiscal year` was last month, `the end of the fiscal year`
  nothing, and `the last day of the fiscal year` yesterday; a part of `the fiscal year`,
  `the financial year` or `the FY` is taken from the fiscal year in progress. `same
  quarter last FY` was all of FY26; it is today's fiscal quarter a year back, and `same
  half last FY` the fiscal half, where `same half last year` stays the calendar one.
- `tests/test_fiscal_relative.py`: 444 cases; 382 failed in 2.4.0.

## 2.4.0 — 2026-10-28

Open-ended periods and bounds, a day and its year, labels run together with their year,
and days sharing a month or a year: each family measured with every way people write it,
and read the way the plainest spelling is. `AY` is the assessment year. The API is
unchanged. **Changes answers.**

### Changed
- `AY` is the assessment year, as tax returns in India and Bangladesh name it: always the
  year after the fiscal year whose income it assesses. `A.Y. 2025-26`, `AY 2025-2026`,
  `AY25-26`, `assessment year 2025-26` and `AY26` are F.Y. 2024-25, on the configured
  fiscal calendar; `Q1 AY 2025-26` is its first quarter, and `AY 2023-24 to AY 2025-26` a
  span. In 2.3.0 `AY 2015-16` was declined as an academic year, which is now declined
  only written out, as `SY` for a school year still is.

### Fixed
- `not later than March 2024` was *after* March, the "not" unread; it is up to the end
  of March. `on and after 15 March` began on the 16th, and `on and before` ended on the
  14th; both keep the day.
- These were the period alone, the bound dropped: `w.e.f.`, `wef`, `with effect from`,
  `as from`, `til`, `untill`, `uptil`, `until and including`, `pre March 2024`, `ahead
  of`, `preceding`, `older than`, `subsequent to`, `beyond`, `from 2012 forward`, `from
  Q1 on`, and as a query writes them, `>=`, `<=`, `>`, `<`, `≥`, `≤`.
- `3 days earlier than 15 March 2024`, `3 days ahead of 15 March 2024`, `two weeks later
  than 1 April 2024` and `3 business days before 15 March 2024` counted from today, with
  the date beside them a second answer; `two weeks from 1 April 2024`, `1 April 2024 + 2
  weeks` and `15 March 2024 minus 3 days` were the date alone. Each is the date moved by
  the count, business days stepping over weekends and holidays. `a year from March` is
  still flagged: it may be the twelve months starting in March.
- `beginning March 2024` was 1–10 March; it is March 2024 onwards, as a notice says
  "beginning 1 April". `the beginning of March` is still the start of March.
- `by the end of 2024-03` was refused as two calendar years, and `end of 2024-03-15` was
  the end of 2024; a month in numbers can now have a part taken out of it.
- `a month from the 15th of March` was flagged as partly read; it is 15 April.
- A day's two-digit year was dropped whenever the mark changed between its parts: `15
  Mar-24`, `15-March 24`, `15/March.24`, `15 MAR24` and `15 of March 24` were 15 March of
  this year. `15 of March24` was the 24th of this March; `15thMarch 2024` and
  `March/15/2024` were nothing, `March/15th, 2024` three dates, `15Mar. 2024` this year's
  15 March. Each is 15 March 2024. Left alone on purpose: two digits after a comma (`on
  15 Mar, 24 orders shipped`) and `Mar.15.24`, a decimal as often once the month's full
  stop is read.
- A quarter, half or month run together with its year, or written out before one: `Qtr
  3-24` was this year's Q3; `2024QTR3`, `FY24Qtr3`, `FY-24Q3`, `FY-24H1`, `2024March`,
  `MarchFY24`, `FY24March` and `CY2024Mar` were nothing; `FY2024-25QTR3` was FY2024, and
  `FY2024-25March` a span from FY2024 to the 25th of March. Each is its period. A
  lower-case digit-first `3q` or `1h` is still a quarter or half only with a year straight
  after it -- `1h` is an hour as often. `tests/test_label_years.py` adds them; 32 of its
  cases failed in 2.3.0.
- Days sharing a month or a year read their year as a single day does. In one month,
  `15-20 Mar-24`, `15-20 MAR 24` and `15-20 March.2024` were this year's March; `15-20
  June FY25` was June 2025, the FY dropped; `15-20March 2024` was the 20th alone; `2024
  March 15-20` the 15th, and `2024 March 15th-20th` a run to the 20th of this month;
  `between the 15th and the 20th of March` the 20th. Across two months, `15 March
  2024-20 April 2024` lost its first year; `15-March-20-April-2024` began in March 2020;
  `15 Mar. - 20 Apr. 2024` and `Mar.-Apr. 2024` lost the first month to its full stop.
  In a list, `15, 16 and 20 March-2024` ran the 20th to the end of 2024. Each is now the
  days written. A two-digit year after a comma is still a count at the end -- `15-20
  Mar, 24` is this year's -- but a year before the next date, where no count can be:
  `15 Mar, 24 - 20 Apr, 24`. A day's match now takes in its abbreviated month's full stop,
  `15 Mar.`, and `15-1 March` is refused with a reason rather than without one.
- `tests/test_day_range_spellings.py`: 6,821 runs and lists of days, each part of the
  spelling varied against the others; 2,520 of its cases failed in 2.3.0.
- `tests/test_day_spellings.py` now holds 2,620 spellings of a day, its month and year,
  and 288 left alone on purpose; 823 of its cases failed in 2.3.0.
- `tests/test_bound_spellings.py`: 627 spellings of open-ended periods, bounds, counts
  from a date and "as of"; 166 of its cases failed in 2.3.0. Left alone on purpose:
  `post March` without its hyphen, which is a verb as often, and `forward` or `on`
  without a `from` before the date.

## 2.3.0 — 2026-10-23

Two periods joined as the words between them say, whatever the words: comparisons, lists
and spans with every connector people write, and a period named as another moved back.
The API is unchanged. **Changes answers.**

### Fixed
- `compare claims paid in Q1 FY25 with Q1 FY26` gave two unrelated quarters: "with" after
  "compare" joined nothing, where "vs", "and" and "to" made one comparison. It is one
  comparison now, so `group` and `joined_by` say so. On its own "with" still joins
  nothing: `sales in Q1 with returns in Q2` is two unrelated quarters.
- For the same reason, a relative period after "compare … with" counted from today:
  `compare Q1 2024 with the same quarter last year` was Q4 2025, and `compare March 2024
  with the previous month` September 2026. They are Q1 2023 and February 2024.
- `compare 2023 with 2024`, `compare 2023 to 2024` and `comparing 2023 vs 2024` found
  nothing: a bare year needs a word that marks it as a date, and "compare" was not one.
  It is now, with `comparing`, `comparison`, `benchmark` and `contrast`.
- These gave two unrelated periods, and a bare year after them was not read at all; each
  is a comparison now: `v/s`, `v.s.`, `as against`, `as compared to`, `in comparison
  with`, `compared against`, `vis-a-vis`, `how does A compare to B`, `A stacks up against
  B`, `more in A than B`, and the measure written again on either side — `claims in Q1
  FY25 vs claims in Q1 FY26`, `Q1 FY25 claims vs Q1 FY26 claims`.
- Likewise lists: `as well as`, `along with`, `together with`, `plus`, `+`.
- `the difference between Q1 and Q3`, and the variance, gap or delta between them, ran
  from Q1 to Q3, holding Q2, which nobody named. It compares the two quarters. `between
  Q1 and Q3` alone is still the span, and `growth from 2012 to 2013` still a span with
  its two ends.
- `March 2024 vs a year earlier` was all of 2025, `Q1 2024 vs the same period last year`
  all of last year, `compare March 2024 to the previous month` September 2026, and `vs
  LY`/`vs PY` were not read. Each is the period it is compared with, moved back: March
  2023, Q1 2023, February 2024, and `YTD vs LY` last year's YTD. `the same period last
  year` with nothing beside it is declined with a reason.
- `compare 2024 and prior year` was "up to 2024" and 2023; it is 2024 and 2023. `2012 and
  prior years` is still up to 2012.
- In `revenue in March Vs June`, March was taken for a person ("Vs" for a surname).
- `tests/test_comparison_spellings.py`: 1,081 phrases joining two periods with every
  connector; 467 of them failed in 2.2.0.

## 2.2.0 — 2026-10-21

Dates with month names read from their words and numbers, not one pattern per spelling,
and each family of phrase measured against its plain form -- thousands of spellings that
were read wrongly or not at all. The API is unchanged. **Changes answers.**

### Added
- Read for the first time: a quarter, half or month and the year beside it — `Q3 in 2024`,
  `Q3/FY24`, `FY 2024 Qtr 3`, `2024 - third quarter`, `1HFY24`, `1HCY 2024`,
  `1H fiscal 2024`, `June in 2024`, `Mar/2024`, `Mar. FY24`, `2024 March` — and a month
  that touches its numbers: `15 March2024`, `2024Mar15`, `MAR15, 2024`, `15th/March/24`.
  A spaced dash after the label is still a span, as before: `June - FY25`, `Q3 - 2024`.
- `tests/test_label_years.py`: every quarter, half and month label, each way of joining
  it to its year, every way of writing the year, in both orders.
- Relative phrases spelt short, as in chat and reports: a count against its unit (`last
  3months`, `3mos ago`, `trailing 12-month`), short units (`mth`, `mths`, `mnths`),
  `prev`, `Weds`, `yday`, `y'day`, `tmrw`, `tmr`, `day before yday`, `wknd`, `biz days`,
  `workdays`, `business-days`, `a couple of weeks ago`, `same month of last year`,
  `same quarter LY`, and the week before its weekday: `last week Fri`, `last week's
  Friday`, `Fri. last week`. A single letter for a unit (`3m`, `3d`, `last q`) stays
  unread: it is minutes or millions as often as months.
- `tests/test_relative_spellings.py`: 927 spellings of relative phrases, each held to its
  plain form.
- To-date phrases however they are written: `year-to-date`, `Y-T-D`, `so far this year`,
  `this quarter so far`, `WTD` and `week to date`, `FYTD`, `fiscal YTD`, `FY to date`,
  `CYTD`, `LYTD`, `PYTD`, `LMTD`, `YTD last year`, `MTD last month`, `last year's MTD`,
  `YTD for 2024`, `2024-YTD`, `YTD through March 2024`, `March 2024 YTD`, `YTD Mar-24`;
  and the ends people write after a start date: `till present`, `up till now`, `to-date`,
  `uptill date`, `till dt`, `onwards till date`, `through to today`, `as of now`.
  `tests/test_to_date_spellings.py` holds 382 of them.
- Parts and edges of a period written other ways: `end-of-month`, `E.O.M.`, `end of 1Q
  2024`, `end of the first quarter of 2024`, `the back half of 2024`, `the early part of
  2024`, `last workday of the month`, `the 3rd Thurs. of Nov.`, `first wk of April`,
  `last 3 mths of 2024`, `15th of the month`, `the 1st of the next month`, `1st to the
  15th of March`, `wc 5 Oct`, `week commencing Monday 5 October`, and reporting shorthand
  `QE June 2024`, `YE March 2024`, `FYE March 2024`, `12M to March 2024`, `6M to June
  2024`, `the 12-month period ended March 2024`. `tests/test_part_spellings.py` holds 165.
- Numbers written other ways: `03-2024`, `2024wk11`, `week no. 11 2024`, `W11/2024`,
  `yr 2024`, `throughout 2024`, and runs of weeks — `weeks 11-12 2024`, `week 11 to 12`.
  Left alone on purpose: a run of digits (`20240315`, as likely an order number), parts
  joined by underscores (`sales_2024` is a table), a month with a dot (`2024.03` is as
  likely an amount) and `2024M03` (as likely square metres). `tests/test_number_spellings.py`
  holds 104 spellings, and 16 numbers that must stay numbers.
- Declined with a reason, where before there was nothing: `the past few weeks`, `in recent
  months`, `in the next few days`, `a few weeks from now`, `not long ago`, `a while back`,
  `some time back`, `summer-2024`, `the 2015-16 flu season`. `tests/test_declined_spellings.py`
  holds 77 phrases that must stay unanswered.

### Fixed
- `2024 week 11` was week 11 of this year; `week number 11 of 2024` was 11 January;
  `W11-2024` and `week 11-2024` ran from the week to the end of 2024, and `2024-wk11` from
  the start of 2024 to the week; `week 11-12` was week 11 alone. Each is its week, or its
  run of weeks, in 2024.
- `every first Monday of the month` was this month's first Monday, and `the summer months
  of 2024` the whole of 2024; both are declined, as `every Monday` and `summer 2024` are.
  `every Monday in March` is still March.
- `AY 2015-16`, `SY 2015-16`, `the 2015-16 NBA season`, `the 2015-16 Premier League
  season`, `the 2015-16 campaign` and `the 2015-16 term` were two calendar years; they are
  labels, as `the 2015-16 season` is. `2015-16 sales by season` is still the years.
- `2024-Mar` and `2024 - March` were January to March 2024, and `FY24 - June` the start
  of FY24 to June; they are the month, as `FY24 - Q3` is the quarter.
- `2024-3Q` was March 2024, and `2024-1H` January 2024.
- `3qtrs ago` was the third quarter of this year; `last week Fri` was all of last week;
  `same month of last year` was the whole of last year.
- `fiscal year to date`, `fiscal YTD` and `FY YTD` were the *calendar* year to date: the
  fiscal year was dropped. They start at the fiscal year's first day.
- `from 01/06/2018 till date`, and any `from` or `since` a day with an end written after
  it, was open-ended -- the end dropped -- where `from 2012 to date` ended today. It ends
  today.
- **Changes answers:** `last MTD` and `last QTD` went back a year; they are the same days
  of the previous month and quarter, as LMTD means. `last YTD` is unchanged, and `last
  year's MTD` is the month so far a year back.
- `2024-YTD` ran from 2024 to today; it is 2024's year to date, as `2024 YTD` is.
  `this year so far` was the whole year, future included.
- `last day of month`, `last business day of month` and `last Friday of month` -- no
  "the" -- were yesterday and last week's Friday; `first-half of March 2024` was January
  to June 2024; `2024 year end` was the end of this year; `start of Mar-24` was this
  year's March; `Q1-end 2024` was the whole of 2024 (it is Q1 2024, as `year-end 2024`
  is the year).
- `15th-Mar-2024` was 15 October of this year and March 2024; `15 March2024` was
  15 March of this year.
- A day whose marks change between its parts: `15-Mar 2024`, `15/Mar 2024` and
  `15.Mar.2024` were March 2024, the day lost; `Mar-15 2024` was March 2015, and
  `2024-Mar-15` 2024 and March 2015; `15 Mar-2024` and `Mar 15-2024` ran to the end of
  2024; `2024/Mar/15` was nothing. Each is 15 March 2024, and `15-Mar` alone is 15 March.
  `Mar-15` alone is still March 2015, and `15 Mar - 2024`, spaced, still a span.
- `March 15 to 03/04/2024` was April 2024, and `Jun FY25 - 15 March` was nothing.
- `1H FY-24` was the first half of this fiscal year.
- `1Q and since 1Q` gave two overlapping matches.
- A bare month in the middle of a span — `Q1 to March to Q3` — was dropped in strict
  mode, and in balanced mode without a cue, which cut the span in two.
- `the 2015–2016 season`, `season 2015/16`, `academic year 2015-16` and `the 2015-16
  school year` were read as the two calendar years they span. A season is a name, with
  months of its own, so it is now kept as a label: no match, and `diagnose` says why.
  `2015–2016` on its own still reads as the years.

### Changed
- Dates written with month names are read by splitting the text into words and numbers
  and naming each piece once (`tokens.py`), in place of eleven regular expressions that
  each listed their own spellings.
- Each rule's reading of a fragment is remembered, per configuration and within a fixed
  bound, so "Q1" or "FY24" is read once rather than in every text. Against 2.1.0, text
  that names a month parses 3–9% slower, text naming none 10–13% faster, and prose with
  no date at all about as fast.

## 2.1.0 — 2026-10-16

Which dates go together, what a span runs between, how sure the year is — and about 150
date shapes that were read wrongly or not at all. **Changes answers.**

### Added
- `DateMatch.group` and `DateMatch.joined_by` (`"list"`, `"compare"`, `"range"`): dates
  named together share a group; unrelated dates in one text each have their own.
- `DateMatch.endpoints`: a span's two ends, each as a period — `from 2012 to 2013` is 2012
  and 2013.
- `YEAR_GUESSED` (0.7): the confidence of a period whose year is not written (`September`,
  `Q1`, `15 March`). `substitute(min_confidence=0.75)` leaves such periods as typed.
- `2024-25` with no FY follows `year_basis`: the fiscal year 2024-25 on a fiscal basis, the
  years 2024 to 2025 on a calendar one.
- Read for the first time: `2024-03`, `03/2024`, `01-04-2018`, `13.06.18`, `March 15 2024`,
  `Sept. 2013`, `FEB.2018`, `15MAR2024`, `13june2018`, `may'18`, `last March`, `prior to
  2012`, `pre-2012`, `2012 and later`, `the years 2012 through 2014`, `2023 v 2022`, `the
  '90s`, `the nineties`, `the early 1990s`, `the month before last`, `2024-W11-5`,
  `2024-03-15/2024-03-20`, `01/06/2018 to till date`, `as on date`, `from 2012 to present`.
- A reason, where these matched nothing silently: seasons, `the year before` alone,
  `recently`, `every Monday`.
- `tests/test_formats.py`: about 450 phrases, each with the answer it must give.

### Fixed
- A comma or weekday inside one date gave two: `in June, 2013` was June 2013 and all of
  2013. A weekday that does not match its date is now flagged.
- A year crossed a "vs": `Q1 and Q3 2024 vs 2023` gave Q1 the 2023.
- `Q1 FY2024-25` was FY2024, a year early.
- These dropped their year or qualifier: `2nd March last year`, `2024 March 15`,
  `Q1/2024`, `year-end 2024`, `2024 YTD`, `9M FY24`, `the March quarter 2024`, `the first 3
  quarters of 2024`, `first fortnight of March`, `mid-1990s`, `Monday to Friday last week`.
- `in 2012 or 2013` and `Jan/Feb 2024` kept one item.
- `3 days before 15 March 2024` and `March 2024 compared to the previous month` counted
  from today.
- `within 30 days` was one day thirty days out; it is the window.
- `release 1.5.3` and `rating 4.5/5` were read as dates.

### Changed
- An all-numeric date that reads only one way (`13/06/2018`) is at 1.0, not 0.9.
- Text with no date parses as fast as before; date-heavy text about 16% slower.

## 2.0.0 — 2026-10-09

"and" lists periods, and every answer the library gives is pinned. **Changes answers.**

- `Q1 and Q3` is two quarters, not one range holding Q2. Only `to`, `-`, `through` and
  `between … and` make one range; combine matches with `|` or `hull()`.
- A match's text may start with "the" (`the year 2013`), so `substitute` leaves no stray
  article.
- Fixed: `since the last quarter` is open-ended, `from 15th of March` runs onwards, `the
  week of 5 October` is the week, `1st and 15th March` is two days.
- `last 3 hours` and other periods shorter than a day give a reason.
- `tests/snapshots/answers.txt` pins the full answer to every recorded phrase, and a sweep
  joins 33 date forms with every joiner.

## 1.0.0 — 2026-10-09

One basis rule, calendar by default, and `substitute` that keeps your words. **Changes
answers.**

- What the phrase says, otherwise `year_basis` — which now defaults to calendar.
  `FY24`, `fiscal Q3` and `this fiscal year` stay fiscal under either setting.
- A month of a fiscal year (`Jun FY25`) is the June inside FY25.
- `substitute(keep_text=True)` keeps the phrase and puts its dates after it in brackets,
  and running it again adds nothing.
- `substitute(min_confidence=0.6)` by default: matches flagged at 0.5 stay as typed.
- Fixed: `FY2024-25` where years are named by their start; two unrelated numbers read as
  a fiscal year.

## 0.8.0 — 2026-10-08

Read the whole phrase, and keep the boundary day. **Changes answers.**

- `<period> to date` runs from the start of the period through today.
- `year_basis` setting, apart from `bare_period_basis`.
- Fixed, all confident and wrong before: `on or after 1 April` (from the 2nd), `not before
  1 April` (reversed), `by 31 March`, attached years (`Q3'24`, `2024-Q3`, `3Q24`), `fiscal
  Q3` under a calendar default, `the last quarter of 2024`, `the first week of April`, `1-15
  March`, `six months to June 2024`, `a 2h drive` (read as H2).

## 0.7.0 — 2026-10-06

Week numbers, business days, and SQL that runs on Oracle.

- `week 42`, `2026-W42`, `CW42`, `KW 42` — ISO weeks, Monday to Sunday.
- Business days: `5 business days ago`, `next business day`, `the last business day of the
  month`, with weekend and holidays from configuration; `DateRange.business_days()`.
- Fixed: `sql(dialect=)` quoted identifiers that Oracle and Snowflake fold to upper case;
  a qualified name was quoted whole; coarse formats named whole months for partial ones.

## 0.6.0 — 2026-10-02

Read the whole phrase, and report only what was read. **Changes answers.**

- The nth weekday or day of a period: `last day of the month`, `first Monday of March`,
  `third Thursday of November`.
- `week_starts_on`, `SqlDialect` for `sql()`, `to_dict()`/`from_dict()`.
- Formatting no longer claims whole months for partial ones; `substitute` takes
  `min_confidence`.

## 0.5.0 — 2026-10-02

Say what wasn't read, and let ranges combine.

- A time of day beside a date (`yesterday at 2pm`) is flagged at 0.5.
- `&`, `|`, `overlaps`, `in`, `difference()` and `hull()` on ranges.
- `str()` shows the last day inside a range; `sql(inclusive=True)`.

## 0.4.0 — 2026-09-13

Group and compare a parsed range: `split(grain)` for a GROUP BY axis, `shift(periods,
grain)` for period over period.

## 0.3.0 — 2026-09-10

Qualifiers are no longer silently dropped (`first half of March`, `Q1 last year`,
`same quarter last year`, `day before yesterday`), with a confidence-0.5 safety net for
the rest; anchored or rolling periods; ISO timestamps, syslog and other written formats;
the prefilter ten times faster on text with no date.

## 0.2.0 — 2026-09-04

Month names that are also people's names (`sales by June Patel`); a cue may follow the
month (`the March figures`).

## 0.1.0 — 2026-09-04

First release.
