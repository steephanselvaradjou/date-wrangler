"""Texts to read whole: those of the tests, the same with things changed, and dates put together."""

import re

from readers import MONTHS, RULES, made, parser, r, test_texts

ODD = ["é", "İ", "ı", "\u00a0", "日", "–", "—", "’", "'", "\n", "\t", " ", "  ", ".", ",", "-", "/",
       ":", "(", ")", "²", "१", "❶", "e\u0301", "_", "&", "the ", "of "]  # fmt: skip
WORDS = """and to or , - . of the in for from until till by between vs before after since during sales
revenue week month quarter year last next this FY CY Q3 H1 2024 2025 24 25 '24 15 15th 1st 3 20 31 may
march Mar. Jan June sept. September Friday today date first second fiscal 2024-25 FY2024-25 14:30 / :
through & inclusive ago YTD ISO W12 M3 Mar-24 15-Mar 1,000 % people""".split()
JOINS = [" ", " ", " ", "", "-", "/", ".", ", ", " - ", " to ", " and ", "'", ". ", " of ", ","]
DAYS = ["1", "3", "15", "15th", "1st", "31", "20", "24", "02", "32", "0", "the 20th", "the 3rd"]
YEARS = ["2024", "24", "'24", "FY25", "FY2024-25", "2024-25", "2024-28", "CY2024", "last year", "25",
         "fiscal 2024", "F.Y. 24", "the previous fiscal year", "this FY", "the year 2013", "1899",
         "next FY", "tax year 2024", "fiscal-year 2024", "2024-03-15", "2024 14:30", "FY24 Q3", "Q12"]  # fmt: skip


def dated():
    """Day, month and year in every order, with every joint."""
    month = r.choice(sorted(MONTHS))
    month = r.choice([month, month.title(), month.title(), month.upper()])
    pieces = r.choice(["dm", "md", "dmy", "mdy", "ymd", "my", "ym", "ddm", "mdd", "ddmy", "mddy",
                       "dddmy", "mdddy", "y", "dmydmy", "mymy", "dmdmy", "yddm", "ymdd"])  # fmt: skip
    out = [r.choice(["", "", "", "on ", "between ", "from ", "sales in ", "x"])]
    same = r.choice(JOINS)
    for i, piece in enumerate(pieces):
        if i:
            out.append(same if r.random() < 0.4 else r.choice(JOINS))
        out.append({"d": lambda: r.choice(DAYS), "m": lambda: month,
                    "y": lambda: r.choice(YEARS)}[piece]())  # fmt: skip
        if piece == "m" and r.random() < 0.5:
            month = r.choice(sorted(MONTHS)).title()
    out.append(r.choice(["", "", "", ".", " sales", " 15 people", ", 24", ":30", " Q3", " - 20 May"]))
    return "".join(out)


TREES = {rule.name: parser.parse(rule.pattern) for rule in RULES if rule.pattern}


def ruled():
    """One to three phrases of the rules, as they may follow each other."""
    parts = []
    for _ in range(r.randint(1, 3)):
        parts.append(made(TREES[r.choice(list(TREES))]) if r.random() < 0.7 else dated())
        parts.append(r.choice([" and ", " to ", ", ", " vs ", " ", " of ", "; ", " - ", "\n"]))
    text = "".join(parts[:-1])
    return r.choice([str, str, str.title, str.upper])(text)


def changed(texts):
    text = r.choice(texts)
    for _ in range(r.randint(1, 3)):
        way, i = r.random(), r.randint(0, len(text))
        words = re.split(r"(\s+)", text)
        k = r.randrange(len(words))
        if way < 0.3:
            text = text[:i] + r.choice(ODD) + text[i:]
        elif way < 0.5:
            words[k] = r.choice(WORDS)
            text = "".join(words)
        elif way < 0.65:
            text = "".join([*words[:k], r.choice(WORDS), " ", *words[k:]])
        elif way < 0.75:
            text = "".join(words[:k] + words[k + 1 :])
        elif way < 0.85:
            text = f"{text}{r.choice([' ', ', ', ' and ', ' to '])}{r.choice(texts)}"
        else:
            text = re.sub(r"\d", lambda m: r.choice([m[0], m[0], r.choice("0123456789")]), text)
    return text[:400]


NTH = ["first", "1st", "2nd", "second", "third", "3rd", "4th", "last", "final", "twentieth", "10th"]
UNITS = ["week", "weeks", "Mondays", "Friday", "quarters", "quarter", "months", "day", "weekend", "half"]
OF = ["of January", "of 2024", "of FY25", "of March 2027", "of the year", "of next quarter", "of Q1", ""]


def aimed():
    """What chance seldom makes: ordinals in words, one mark throughout, log lines, ordinal lists."""
    month = r.choice(sorted(MONTHS)).title()
    day, year = r.choice(DAYS), r.choice(["2024", "24", "1899", "2099", "2100", "FY25", "'24"])
    end = r.choice(["", "", ".", ",", ", 2024", " 2025", " - 20", "-20", " to the 20th", ":30", " sales"])
    mark = r.choice("-/.")
    listed = r.choice([" and ", ", ", " to ", " & ", "-", " through the ", ", and the ", " and the "])
    nth = r.choice(NTH) + r.choice(["", "", "", f" {r.choice(UNITS)}"])
    return r.choice([
        lambda: f"{month}{r.choice([' ', ' the ', '. '])}{r.choice(NTH)}{end}",
        lambda: f"{month}{r.choice(['', '.'])} {day} {r.choice(['14:30:00', '9:05', '14:3x', '2024 1:00'])} host",
        lambda: f"{year}{mark}{month}{r.choice([mark, mark, ' ', ''])}{day}{end}",
        lambda: f"{month}{mark}{day}{r.choice([mark, mark, ' ', ', '])}{year}{end}",
        lambda: f"{day}{mark}{month}{r.choice([mark, mark, ' ', ', ', '. '])}{year}{end}",
        lambda: f"{year}{r.choice(['', ' '])}{month}{r.choice(['', ' ', '.'])}{day}{end}",
        lambda: f"{r.choice(['FY', 'CY', 'F.Y. ', 'fiscal '])}{year}{r.choice(['', ' ', '-25'])}{month}{end}",
        lambda: f"{r.choice(['', 'the '])}{nth}{listed}{r.choice(['', f'{r.choice(NTH)}{listed}'])}"
        f"{r.choice(NTH)} {r.choice(UNITS)} {r.choice(OF)}{end}",
    ])()  # fmt: skip


PERIODS = """Q1|Q3|Q4 2024|Q2 FY25|H1|H2 2025|March|June|December|January|Dec 2024|May|may|march|Mar 24|Nov
2024|2025|1999|FY25|FY2024-25|last year|last month|last quarter|this month|next week|today|yesterday|tomorrow
YTD|QTD|MTD|FYTD|last MTD|last QTD|prior YTD|YTD 2024|MTD March|week 1|week 12|weeks 3-5|W12|ISO week 5
1 March|15 March 2025|March 15|10 January|31 December|29 February|2025-03-10|10/03/2025|the 15th|the 3rd
Friday|last Friday|Monday 16 November|Friday 3 March|Tuesday|week 1 of March|the first week of June
the first quarter|second half|last 3 months|past 2 weeks|3 months ago|2 weeks after 1 March|the week before
the year before|the month after|same period last year|the same quarter last year|the year before the merger
3 weeks after last month|day 3|M3|P6|the previous 2 years|summer|every Monday|10 days|noon|14:30
2 business days after 24 December 2026|the last day of February|end of March|mid-June|early 2024|FY25 Q3
two years earlier|a year earlier|first week|second week|weekend|this FY|next FY|Q1 last year|2 years ago
CY2024|1st half of FY26|month 3 of FY25|week 53 of 2026|0001-01-05|9999-12-31|year 1|9999|in 25""".replace(
    "\n", "|"
).split("|")
LINKS = """ to | to | - |-| – | and | and |, |, and | or | vs | versus | vs. | compared to | compared with | through
 till | until | thru |/| & |; |. |\t|\n|: | up to | and then |, then | against | over | as | from | of | in | the
 through to | up until |...| .. | — | (|) | plus | inclusive | , , | respectively, | to the | and the """.replace(
    "\n", "|"
).split("|")
LEADS = """from |between |since |before |after |by |until |as of |on or before |on or after |no later than |up to
from the |between the |the |in |during |for |sales in |aged |age |part |model |SKU |excluding |except |starting
beginning |ending |week ending |prior to |not |every |about |around |within |over |the end of |the start of
compare |report: |Dear |May |June Smith |in FY25: |2024: |FY25 |2024 - |last year's |this year's |=|>=|<|>
earlier than |later than |no earlier than |half of |the rest of |all of |on |, |- |scythe |(""".replace(
    "\n", "|"
).split("|")
TAILS = """||||| onwards| onward| and later| or earlier| and before| or later| inclusive| last year| 2024| 2025
 of FY25| this year| in 2024| FY25|, 2024| (2024)| excluding weekends| on weekdays| only| except May| old| ago
 respectively| each year| years old| people| was good.| sales| Smith| 24|.|?| so far| to date| and beyond| earlier
 from today| after that| in total| of last year| next year| +|+| but not March| and up| UTC| 'til now""".replace(
    "\n", "|"
).split("|")


def joined():
    """Two to five periods joined, which is what the rules about more than one of them read."""
    parts = [r.choice(["", "", r.choice(LEADS), r.choice(LEADS)])]
    link = r.choice(LINKS)
    for i in range(r.choice([1, 2, 2, 2, 2, 3, 3, 4, 5])):
        if i:
            parts.append(link if r.random() < 0.5 else r.choice(LINKS))
            if r.random() < 0.1:
                parts.append(r.choice(LEADS))
        parts.append(r.choice(PERIODS))
        if r.random() < 0.12:
            parts.append(r.choice(TAILS))
    parts.append(r.choice(TAILS))
    return r.choice([str, str, str, str, str.title, str.upper])("".join(parts))


def all_texts(count):
    texts = test_texts()
    more = {r.choice([dated, ruled, aimed, joined, joined, joined, lambda: changed(texts), lambda: changed(texts)])()
            for _ in range(count)}  # fmt: skip
    return sorted({*texts, *more})
