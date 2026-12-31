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


def all_texts(count):
    texts = test_texts()
    more = {r.choice([dated, ruled, aimed, aimed, lambda: changed(texts), lambda: changed(texts)])()
            for _ in range(count)}  # fmt: skip
    return sorted({*texts, *more})
