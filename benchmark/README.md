# Date-phrase benchmark

A corpus of date phrases with the ranges they mean, and a script that scores date readers
against it. It exists so you can check the claims in the main README for yourself, on the
cases that usually go wrong: "last week" on a Monday, fiscal years that start in April, July
or October, leap days, "since March" asked in February, spans over New Year.

```bash
python benchmark/run.py                    # every installed reader
python benchmark/run.py --misses dateparser
python benchmark/build_corpus.py           # regenerate corpus.jsonl
```

## How the answers were decided

Every expected range in `corpus.jsonl` comes from plain calendar arithmetic in
`build_corpus.py`, which imports nothing from date-wrangler. The library is scored against
the corpus; the corpus was not written from the library's output.

- **Ranges are half-open.** `[start, end)`: a day is `[d, d+1)`, March is
  `[03-01, 04-01)`. An open side is `null`.
- **Where people mean different things, each reading counts.** The corpus does not pick a
  winner where English does not:
  - "last 7 days" with or without today;
  - "last 3 months" as the three whole months before this one, as this month so far and the
    two before it, or rolling back from today;
  - "2 weeks ago" as that week or that day;
  - "last Friday" as the most recent one or the one in last week, and "next Friday" as the
    coming one or the one in next week; "this Friday" said at the weekend as either;
  - "since March" open, or ending today.
- **Where they don't, one reading counts.** "last week" is the whole previous week, not the
  last seven days; "this month" is the whole month, not the month so far (say "month to
  date" for that); "since March" asked in February starts last March.
- **Fiscal years are named for the year they end in**, and each fiscal case says so in its
  settings (`fiscal_year_named_for`), as it says the month the year starts in. Some
  organisations name the year by the one it starts in; a reader should be told which.
- **A range is never empty.** On 1 January, "YTD" is 1 January; "without today" is not
  offered where it would leave nothing.
- **Some text holds no date.** `version 2.0.1`, `room 1204`, `May I come in?`: the right
  answer is to find nothing.
- **Weeks start on Monday** unless a case says Sunday.

## Scoring

A reader is right when its answer equals one of a case's accepted readings. A reader that
returns an instant rather than a range, as dateparser does, is scored on the day the instant
falls on: it can only be right where the answer is one day, which is most of what it is for.
"Right first day" gives it credit for starting in the right place.

## Results

392 cases, scored on 21 December 2026 with date-wrangler from this repository and
dateparser 1.5.1 (language detection on, its default settings otherwise).

| category | cases | date-wrangler | dateparser |
|---|---:|---:|---:|
| relative day (`yesterday`, `in 3 days`) | 60 | 60 | 60 |
| week (`last week` on a Monday, Sunday-start weeks) | 33 | 33 | 0 |
| period (`last quarter`, `next year`) | 45 | 45 | 0 |
| rolling (`last 12 months`, `2 weeks ago`) | 45 | 45 | 10 |
| weekday (`last Friday`, `next Monday`) | 45 | 45 | 45 |
| explicit (`15/03/2024`, `29 Feb 2024`, `Q3 2024`) | 25 | 25 | 14 |
| open-ended (`since March`, `before 2024`) | 20 | 20 | 0 |
| to date (`YTD`, `QTD`) | 16 | 16 | 0 |
| fiscal (April, July and October years) | 42 | 42 | 0 |
| span (`Dec 2025 to Feb 2026`, `Q2-Q3 2025`) | 13 | 13 | 0 |
| counted (`a week from today`, `a fortnight ago`) | 20 | 0 | 15 |
| other forms (times, holidays, other languages) | 18 | 8 | 10 |
| not a date (`version 2.0.1`, `room 1204`) | 10 | 10 | 10 |
| **all** | **392** | **362** | **164** |

This is not a contest dateparser was built for. It returns one instant, so a phrase that
means a week, a quarter or "everything since March" can only be scored as wrong, and that is
most of its gap. On single days it ties on relative days and weekdays, reads fewer written
formats, and reads counted phrases, holidays and other languages, which date-wrangler does
not. The corpus leans toward
ranges because that is the question this library answers; read the categories, not the
total.

## What date-wrangler gets wrong

Every case it misses is listed in `tests/test_benchmark_corpus.py`, and the test fails if
that list goes stale in either direction.

- **Counting from a day**, 0 of 20: `a week from today` and `a fortnight ago` come back
  as the whole week; `2 weeks from tomorrow` comes back as tomorrow; `a week ago today` as
  last week.
- **Not read at all**: `Christmas 2026`, `New Year's Day 2025`, `the 20th`,
  `two Fridays ago`, and other languages (`15 de marzo de 2024`, `15. März 2024`,
  `15 mars 2024`, `avant-hier`, `pasado mañana`).
- **`end of next month`** is read as the last ten days of January, not its last day.

## Adding a reader

Add a function to `READERS` in `run.py` that takes a case and returns `(start, end)` as ISO
strings (`None` for an open side), or `None` when it finds no date.
