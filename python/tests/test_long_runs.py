"""Long runs of blanks cost time in proportion to their length, never its square.

Text taken from PDFs, scans and fixed-width tables holds long runs of spaces and tabs. A
pattern with two runs of blanks and nothing required between them -- ``\\s*-?\\s*`` -- tries
every way of splitting a run, so its time grows with the run's square, and with three, the
cube. REGRESSION: "week" and 2,000 spaces took 200 seconds to parse, and "2024" and 8,000
spaces two.

Each check here takes milliseconds when the patterns are linear; the limits are loose
enough for a slow machine and far below what any quadratic pattern takes.
"""

from __future__ import annotations

import gc
import time
from datetime import date

import pytest

from date_wrangler import parse, substitute

TODAY = date(2026, 12, 12)

#: Every word a rule knows, and the shapes dates are written in.
WORDS = """
    academic across actuals after afternoon against ages ago ahead an and apr april are as
    assessment at aug august autumn away babout back bactuals bafter bagainst band bapprox
    bapproximately bare baround barrived basis bbe bbefore bbegan bbetween bborn bbought bbroke
    bby bcame bcanceled bcancelled bclosed bcompleted bcreated bcw bdata bdated bday bdays
    bdeployed bdied bduring bearnings before begin begining beginning bemails bended ber
    berrors between bevents bexpired bfigures bfiled bfiles bfinancial bfirst bfiscal bfor
    bforecast bfounded bfrom bfy bgraduated bgrowth bhappened bher bhired bhis bi billion bin
    binstalled binvoices bis biso bissued bit bits biz bjoined bjust blaunched bleft blike
    blogged blogs blost bmade bmarried bmaybe bmerged bmet bmodified bmoved bmy bn boccurred
    bof bon bonly bopened bor borders bour bover bpaid bpayments bperformance bperhaps bplaced
    bposted bprobably bprofit bprofits bps bpublished brecords bregistered breleased brenewed
    bresults bretired brevenue brevenues broughly bsales bsaw bsent bsigned bsignups bsince
    bsome bspoke bstarted bsubmitted btax bthan bthe btheir bthey btickets btill bto btraffic
    budget bunlike buntil bup bupdated buploaded bus business but bversus bvs bw bwas bwe bwent
    bwere bwith bwon by byour cal calendar campaign cent close closed cob coming commencing
    compared completed costs couple cr crores current cw cy cytd data date dated day days dec
    decade decades december df did done dropped dt due during dys each earlier early earnings
    ed eight eighteen eighteenth eighth eighties eighty eleven eleventh end ended ending eob
    eod evening every fall far fc feb february fell few fewer fifteen fifteenth fifth fifties
    fifty figures final financial first fiscal five following for forecast forthcoming forties
    fortnight fortnights forty four fourteen fourteenth fourth free fri friday from front fy
    fytd grew growth had half halves has have he hence hours hrs hundred in ing is it jan
    january joined joining jul july jun june just kw lakhs last late lately later latter least
    leaving left less little lmtd long lp lqtd ltm ly many mar march may men mid middle million
    min mins minutes missing mn mnth mnths mo mon monday month months more morning moro morrow
    mos most moving mq mqyw mth mths nd needed newer next nine nineteen nineteenth nineties
    ninety ninth no not noughties nov november now num number numbers oct october of off old
    older on one only onwards open or other our out over part parties party past pct pending
    penultimate people per percent performance period points preceding present prev previous
    prior profits py qh qtr qtrs quarter quarters rd recent recently remaining results revenue
    revenues rolling rose sales same sand sat saturday scanceled scancelled school sclosed
    scompleted screated sdeployed season second seconds secs sep sept september session seven
    seventeen seventeenth seventh seventies seventy several sfiled sfrom she shipped shired
    short sick since sinstalled sissued six sixteen sixteenth sixth sixties sixty slaunched
    sliding slightly slogged smerged sno snum snumber so some sopened spend splaced sposted
    spring spublished sreleased ssent ssigned ssubmitted st staff start starting sthe summary
    summer sun sunday suploaded sy tax tdy ten tenth term th than that the their them these
    they third thirteen thirteenth thirties thirtieth thirty this those thousand three through
    thru thu thur thurs thursday till time times tl tmr tmrw to today tommorow tommorrow
    tomorow tomorrow tonight totals trading trailing ttm tue tues tuesday twelfth twelve
    twentieth twenty two ty under until up upcoming upto us ute versus vs was wc we wed
    wednesday weds week weekday weekend weekends weeks well were while winter with within wk
    wknd wks women work workdays working wqy yday year years yest yesterday ymqw you younger
    your yr yrs ystd ytd
"""
SEEDS = WORDS.split() + [
    "2024", "15", "Q1", "1Q", "H1", "FY24", "'24", "3rd", "w12", "M3", "15 March", "Mar 24",
    "the 2nd", "week 3", "FY24 Q1", "2024-03", "15/03/2024",
]  # fmt: skip

SHORT, LONG = 1500, 6000  # a run four times as long: linear time x4, quadratic x16
GROWTH = 9
NOTICEABLE = 0.005  # seconds; below this a ratio is timer noise
#: What seems to grow too fast is timed once more at twice the length: linear time doubles,
#: quadratic time quadruples. One slow measurement of the short run -- a busy machine -- made
#: linear time look quadratic, and this tells the two apart.
CONFIRM, CONFIRM_GROWTH = 2 * LONG, 2.8  # between x2 and x4


def _took(text: str) -> float:
    best = float("inf")
    for _ in range(3):
        start = time.perf_counter()
        parse(text, today=TODAY)
        best = min(best, time.perf_counter() - start)
    return best


@pytest.mark.parametrize("run", [" ", "\n", "- ", ". ", ", ", "'", "*", "#"])
def test_a_long_run_after_any_word_takes_linear_time(run):
    slow = []
    for seed in SEEDS:
        for text in (seed + run * (LONG // len(run)) + "x", run * (LONG // len(run)) + seed):
            long = _took(text)
            if long < NOTICEABLE:
                continue
            short = _took(text.replace(run * (LONG // len(run)), run * (SHORT // len(run))))
            if long <= GROWTH * max(short, 1e-4):
                continue
            longer = _took(text.replace(run * (LONG // len(run)), run * (CONFIRM // len(run))))
            if longer > CONFIRM_GROWTH * long:
                slow.append((seed, round(short, 4), round(long, 4), round(longer, 4)))
    assert not slow, slow


@pytest.mark.parametrize("blank", [" ", "\t", "\n", "\u00a0"])
@pytest.mark.parametrize(
    "head,tail",
    [
        ("2024", "x"),
        ("week", "x"),
        ("2024", "Q1"),
        ("tomorrow", "Q1"),
        ("apr", "Q1"),
        ("Q1", "2024"),
        ("FY24", "("),
        ("2024", "-"),
        ("weeks", "3"),
        ("March 2027", "x\n- week 1"),
        ("March 2027\n- week 1", "x"),
        ("March 2027\n\nWeek 1", "x"),
        ("March 2027\n- week 1\n", "x\n- week 2"),
        ("March 2027, week 1", "x week 2"),
        ("March week 2", "x '27"),
        ("1 March 2027\n- 5 March 2027", "x"),
        ("December 2026 and", "January"),
    ],
)
def test_parsing_a_long_run_of_blanks_takes_linear_time(head, tail, blank):
    parse("warm up 2024 Q1 März", today=TODAY)
    text = head + blank * 20_000 + tail
    start = time.perf_counter()
    parse(text, today=TODAY)
    substitute(text, today=TODAY)
    assert time.perf_counter() - start < 2.0, (head, tail, repr(blank))


@pytest.mark.parametrize(
    "item", ["1, 2, ", "1 and ", "Q1, 2, ", "over ", "2 days before the x ", "over 3 days ago ",
             "weeks 10, ",
             "March 2027 (week 1, ", "week 2 vs ", "week 2, March 2027 ",
             "March 2027\n- week 1: a\n", "- March 2027\n", "March 2027\n\nweek 1: a\n",
             "Q4 and Q1, "]
)
@pytest.mark.parametrize("tail", ["March 2024", "33 units"])
def test_a_long_list_takes_linear_time(item, tail):
    """REGRESSION: a column of small numbers, "1, 2, 1, 2, ...", was read again to its end
    from every number in it, which took quadratic time. Processor time, and against a
    list a quarter as long, so a busy machine does not fail it. Garbage collection waits:
    one full pass looks at every test pytest has loaded, and took longer than the parsing."""

    def cost(chars: int) -> float:
        text = "sales " + item * (chars // len(item)) + tail
        gc.disable()
        try:
            start = time.process_time()
            for _ in range(3):
                parse(text, today=date(2025, 6, 18))
            return time.process_time() - start
        finally:
            gc.enable()

    cost(500)
    short, long = cost(2_000), cost(8_000)
    assert long < 8 * max(short, 0.05), (item, short, long)
