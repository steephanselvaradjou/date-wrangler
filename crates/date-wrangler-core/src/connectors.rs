use crate::pattern::{is_word, Pattern};
use crate::spec::{Kind, Spec};
use crate::text::{after, before, is_space, joined, Text};
use crate::types::Mod;
use crate::vocab::{
    ANY_OF_MONTH_NAMES, ANY_OF_UNIT_WORDS, ANY_OF_WEEKDAY_NAMES, BUSINESS_DAYS, COUNT_WORDS,
};

/// A fragment that looked like a date but could not be resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The words, as they were given.
    pub text: String,
    /// Where they begin and end in what was given, in bytes.
    pub span: (usize, usize),
    /// The name of the rule that they looked like.
    pub rule: &'static str,
    /// Why they were not read, for people.
    pub reason: String,
}

impl Diagnostic {
    /// About `text[start..end]`.
    pub fn new(
        text: &str,
        start: usize,
        end: usize,
        rule: &'static str,
        reason: impl Into<String>,
    ) -> Diagnostic {
        let part = text[start..end].to_string();
        Diagnostic { text: part, span: (start, end), rule, reason: reason.into() }
    }
}

/// The diagnostics of one text, or nothing where nobody asked for them: a long text of dates that
/// do not go together has many, each with its own copy of the words.
pub struct Notes(Option<Vec<Diagnostic>>);

impl Notes {
    pub fn kept() -> Notes {
        Notes(Some(vec![]))
    }

    pub fn dropped() -> Notes {
        Notes(None)
    }

    pub fn add(&mut self, note: impl FnOnce() -> Diagnostic) {
        if let Some(notes) = &mut self.0 {
            notes.push(note());
        }
    }

    pub fn all(self) -> Vec<Diagnostic> {
        self.0.unwrap_or_default()
    }

    pub fn each(&mut self) -> impl Iterator<Item = &mut Diagnostic> {
        self.0.iter_mut().flatten()
    }
}

/// A scanned fragment, before linking and resolution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Raw {
    pub rule: &'static str,
    pub spec: Spec,
    pub start: usize,
    pub end: usize,
}

impl Raw {
    pub fn new(rule: &'static str, spec: Spec, start: usize, end: usize) -> Raw {
        Raw { rule, spec, start, end }
    }
}

pattern! {
    /// A gap that joins two periods into one span.
    STRONG_LINK (i) = r"^\s*(?:to|through(?:\s+to)?|thru(?:\s+to)?|until|till|up\s*to|upto|-|–|—)\s*$"
}
pattern! {
    /// "and" joins a range only when nothing suggests a list.
    /// "and" joins a range only when nothing suggests a list. A relative period after it may
    /// keep its article: "2024 and the year before".
    WEAK_LINK (i) = r"^\s*(?:and|&)\s*(?:the\s+)?$"
}
pattern! {
    /// A comma means the writer is enumerating, not describing a span; so does "or".
    /// REGRESSION: "in 2012 or 2013" was 2012 alone -- "or" linked nothing, and the second
    /// year, left without a cue, was dropped.
    LIST_LINK (i) =
        // "(?:,\s*)?" rather than ",?\s*": after the leading \s*, a second bare \s* made a long
        // run of spaces quadratic to match.
        r"^\s*(?:,\s*(?:and\s+|or\s+)?|(?:,\s*)?(?:or|and/or)\s+"
        // REGRESSION: each of these left the two periods unrelated, and a bare year after
        // them unread: "Q1 FY25 as well as Q1 FY26", "2023 plus 2024".
        r"|(?:as\s+well\s+as|along\s+with|together\s+with|plus)\s+|\+\s*)(?:the\s+)?$"
}
pattern! {
    /// "Jan/Feb 2024" lists; "2024-03-15/2024-03-20" is an ISO interval. The ends decide.
    SLASH_LINK = r"^\s*/\s*$"
}
text! {
    /// Up to three plain words -- no comma, no full stop -- on either side of a comparison:
    /// "claims in Q1 FY25 vs claims in Q1 FY26", "Q1 FY25 claims vs Q1 FY26 claims", "Q1 FY25
    /// was higher than Q1 FY26". REGRESSION: the measure written again on either side left the
    /// two periods unrelated.
    GAP_WORDS = r"(?:[a-z]+\s+){{0,3}}?"
}
text! { GAP_WORDS_AFTER = r"\s+{GAP_WORDS}(?:(?:in|for|during|of|on|at)\s+)?(?:the\s+)?" }
pattern! {
    /// Gaps that mean "these are two things being contrasted", never one range. REGRESSION:
    /// "compared to the previous month" linked nothing, for the "the"; "v/s", "as against",
    /// "as compared to", "in comparison with", "vis-a-vis", "how does A compare to B" and "A
    /// stacks up against B" linked nothing at all.
    COMPARISON_GAP (i) =
        r"^\s*{GAP_WORDS}(?:vs\.?|v\.?|v/s|v\.s\.?|versus|against|vis[-\s]+[aà][-\s]+vis"
        r"|(?:as\s+)?compared\s+(?:to|with|against)|in\s+comparison\s+(?:to|with)|as\s+against"
        r"|relative\s+to|compares?\s+(?:to|with|against)|(?:stacks?|measures?)\s+up\s+(?:against|to)"
        "|than){GAP_WORDS_AFTER}$"
        // "over" only on its own, since it is a preposition first: "spread over three regions".
        r"|^\s*over\s+(?:the\s+)?$"
}
pattern! {
    /// Text before the first period that turns even a plain "to" into a comparison. "the
    /// difference between Q1 and Q3" compares two quarters, where "between Q1 and Q3" is a
    /// span: REGRESSION -- it ran from Q1 to Q3, holding a quarter nobody named.
    COMPARISON_LEAD (i) =
        r"\b(?:(?:compare[ds]?|comparing|comparison|benchmark(?:ed)?|contrast)\b"
        r"|(?:differences?|variances?|gaps?|deltas?)\b[^.;!?]{{0,24}}?\bbetween\b)[^.;!?]{{0,24}}$"
}
pattern! {
    /// After such a lead, "with" compares, and "and", "to" and "with" may carry the measure
    /// written again: "compare claims paid in Q1 FY25 with Q1 FY26", "compare claims in Q1
    /// FY25 with claims in Q1 FY26". On their own they tie nothing together -- "sales in Q1
    /// with returns in Q2". REGRESSION: after "compare" each linked nothing, so the two
    /// quarters came back as unrelated, where "vs" made them one comparison.
    LED_LINK (i) = r"^\s*{GAP_WORDS}(?:with|to|and|&){GAP_WORDS_AFTER}$"
}
/// The prefixes above as one pattern, searched once rather than each in turn. Every one
/// ends where the date starts, so the leftmost match is the longest phrase -- "no later
/// than" over "later than", "on or after" over "after" -- the precedence the list keeps.
/// What may stand before a date and says which side of it is meant. Each ends where the date
/// starts.
///
/// Inclusive and negated bounds come before the plain ones: each ends in a word that one of those
/// would claim -- "on or after" ends in "after", "not before" in "before" -- and read that way the
/// boundary day is lost, or the meaning turned round.
pub static MOD_PREFIXES: [(&str, Mod); 9] = [
    (r"\bas\s+(?:of|on|at)\s+$", Mod::AsOf),
    (
        r"\b(?:(?:on|in)\s+(?:or|and)\s+after|on\s*/\s*after|not\s+before|no[t]?\s+earlier\s+than|from\s+and\s+including|as\s+from|with\s+effect\s+from|w\.?\s?e\.?\s?f)\.?\s+$",
        Mod::Since,
    ),
    (
        r"\b(?:(?:on|in)\s+(?:or|and)\s+before|on\s*/\s*before|not\s+after|no[t]?\s+later\s+than|(?:up\s+to|until|till)\s+and\s+including|by)\s+$",
        Mod::Until,
    ),
    (r"\b(?:since|(?:starting|beginning|commencing)(?:\s+(?:from|in|on|with))?)\s+$", Mod::Since),
    (
        r"\b(?:prior\s+to|earlier\s+than|before|ahead\s+of|preceding|older\s+than|pre)\s+$",
        Mod::Before,
    ),
    (r"\bpre-$", Mod::Before),
    (r"\b(?:up\s*to|upto|until|untill|till|til|uptil|through|thru)\s+$", Mod::Until),
    (
        r"\b(?:after|later\s+than|newer\s+than|more\s+recent\s+than|subsequent\s+to|beyond)\s+$",
        Mod::After,
    ),
    (r"\bpost-$", Mod::After),
];
static ANY_MOD_PREFIX: Text = Text::new(|| {
    let ways = MOD_PREFIXES.iter().enumerate();
    joined(ways, "|", |(i, (pattern, _))| format!("(?P<m{i}>{pattern})"))
});
pattern! {
    /// The prefixes above as one pattern, searched once rather than each in turn. Every one
    /// ends where the date starts, so the leftmost match is the longest phrase -- "no later
    /// than" over "later than", "on or after" over "after" -- the precedence the list keeps.
    MOD_PREFIX_ANY (i) = "{ANY_MOD_PREFIX}"
}

pattern! {
    /// As a query is written: ">= 2024-03-15". REGRESSION: the operator was not read, and the
    /// answer was the day alone. Looked for only when one of its characters is there.
    OPERATOR = r"(?:^|[\s(])(>=|=>|≥|<=|=<|≤|>|<)\s*$"
}
pattern! {
    /// "from" starts something only when what follows is a single day: "from 1 April",
    /// "from Monday". After a period it more often names a source -- "the figures from Q1" are
    /// Q1's figures, not everything since -- so a period after "from" is left as it is.
    FROM_PREFIX (i) = r"\bfrom\s+$"
}
pattern! {
    /// Unless it goes on: "from 2012 forward", "from Q1 on". Only after "from", and only where
    /// the clause ends -- "let's march forward" and "Q1 on the west coast" are not dates.
    /// REGRESSION: each was the period alone.
    FROM_FORWARD (i) = r"^\s*(?:forwards?|on)(?=\s*(?:[.,;:!?)]|$))"
}
text! { COUNT_WORD = r"(?:\d{{1,3}}|{COUNT_WORDS})" }
pattern! {
    /// "two weeks from Friday" counts on from Friday; it does not start there. A duration
    /// ahead of "from" leaves the word for the safety net, which flags the phrase as partial.
    DURATION_FROM (i) =
        r"\b{COUNT_WORD}\s+(?:(?:day|week|fortnight|month|quarter|half|year)s?|{BUSINESS_DAYS})"
        r"\s+from\s+$"
}
pattern! {
    /// "two weeks from 1 April", "two weeks following 1 April", "two weeks past 1 April": the
    /// date moved on by the count. REGRESSION: the count was dropped, and the answer was the
    /// date itself. "5 business days from 3 March" steps over weekends and holidays. REGRESSION:
    /// it was everything from the 3rd on.
    COUNT_ON (i) = r"\b({COUNT_WORD})\s+({ANY_OF_UNIT_WORDS}|{BUSINESS_DAYS})\s+(?:from|following|past)\s+$"
}
pattern! {
    /// "1 April 2024 + 2 weeks", "15 March 2024 minus 3 days", "March 2024 plus a year". Not
    /// a bare "-": "1 April - 15 April" is a span.
    PLUS_COUNT (i) = r"^\s*(plus|\+|minus)\s*({COUNT_WORD})\s+({ANY_OF_UNIT_WORDS}|{BUSINESS_DAYS})\b"
}
pattern! { COUNT_ON_HINT (i) = r"(?:from|following|past)\s+$" }
text! {
    /// Not followed by the start of another date: a number, a quarter or half, a month, a
    /// fiscal or calendar year, or a word counting from today.
    NO_DATE_AFTER =
        r"(?!\s+(?:the\s+)?(?:\d|[qh]\s*\d|(?:{ANY_OF_MONTH_NAMES}|fy|cy|last|next|this|today"
        r"|yesterday|tomorrow)\b))"
}
pattern! {
    /// "before the end of March" is a deadline for all of March, not "before its last third".
    END_OF (i) = r"(?:the\s+)?end\s+of\b"
}
pattern! {
    /// Words that introduce a range and belong inside its span -- leaving them out makes
    /// substitution ungrammatical ("between from April to September"). "the years" may follow:
    /// "between the years 2010 and 2015".
    RANGE_LEAD (i) = r"\b(?:from|between|betwn|b/w)\s+(?:the\s+)?(?:(?:years?|period)\s+)?$"
}
pattern! {
    /// The only words that make "and" a span rather than a list: "between March and June".
    /// Not "from" -- "the figures from Q1 and Q3" are each quarter's figures.
    BETWEEN_LEAD (i) = r"\b(?:between|betwn|b/w)\s+(?:the\s+)?(?:(?:years?|period)\s+)?$"
}
pattern! {
    /// Words that make a bare month or year read as a date rather than a noun.
    CUE (i) =
        r"\b(?:in|on|at|for|during|of|since|from|until|till|by|through|throughout|between|before|after|"
        r"no\s+(?:later|earlier)\s+than|"
        r"vs|versus|compared\s+(?:to|with)|v/s|v\.s|as\s+against|"
        // The words that make "to" a comparison: "compare 2023 with 2024". REGRESSION: both
        // years were dropped, there being no other cue.
        "compare[ds]?|comparing|comparison|benchmark(?:ed)?|contrast|"
        "sales|revenue|profit|data|report|numbers|figures|results|performance|growth|"
        "spend|cost|budget|forecast|actuals|"
        // Everyday text, not just reporting. Without these "Can we meet Thursday?" and
        // "Rent is due on the 1st" found nothing, which is most of how dates get written.
        "meet|meeting|due|deadline|scheduled|schedule|booked|book|expires|expiry|effective|"
        "dated|born|joined|starts|starting|ends|ending|arrives|arriving|departing|returning|"
        "delivered|delivery|ships|shipping|submitted|signed|executed|commencing|"
        "admitted|discharged|appointment|renew|renewal|payable|"
        // "the years 2012 through 2014", "for the period 2012-2014".
        "years?|period)"
        // An article may sit between the cue and the date: "on the 15th", "in the March figures".
        r"(?:\s+the)?\W*$"
}
pattern! {
    /// Nouns that make a *preceding* month read as a date -- "the March figures", where "the"
    /// is no cue at all. Only honoured for a capitalised month, because "it may report a loss"
    /// is a modal verb and "they march to the capitol" is a march.
    TRAILING_CUE (i) =
        r"^(?:'s)?\W*(?:sales|revenue|revenues|profit|profits|data|report|reports|numbers|figures|"
        "results|performance|growth|spend|costs?|budget|forecast|actuals|earnings|totals?|"
        "quarter|close|invoices?|statements?|cohort|intake|targets?|releases?|launch|"
        r"deadline|payroll|salary|rent|billing|renewals?)\b"
}
pattern! {
    /// Titles that make whatever follows a person: "Dr. June Patel".
    NAME_TITLE (i) = r"\b(?:mr|mrs|ms|miss|dr|prof|professor|sir|madam|rev)\.?\s+$"
}
pattern! {
    /// Things a person does and a month does not. Deliberately excludes "is"/"was"/"will",
    /// which read fine either way -- "sales in June was strong" must stay a date.
    PERSON_VERB (i) =
        r"^\s+(?:said|says|told|tells|asked|asks|thinks|thought|wants|wanted|joined|joins|"
        "resigned|wrote|writes|replied|replies|emailed|emails|phoned|signed|signs|agreed|"
        "agrees|mentioned|mentions|confirmed|confirms|approved|approves|reviewed|reviews|"
        r"suggested|suggests|recommended|recommends|complained|apologised|apologized)\b"
}
pattern! {
    /// A capitalised word straight after a capitalised month -- "June Patel" -- unless it is
    /// one of the nouns a month legitimately qualifies ("June Quarter"), or a word joining it
    /// to another date: REGRESSION -- in "March Vs June" March was taken for a person.
    SURNAME = r"^\s+([A-Z][a-z]+)"
}
pattern! {
    /// "June's laptop" is a person; "March's figures" is a month. The noun decides.
    POSSESSIVE = r"^'s\s+([A-Za-z]+)"
}
pattern! {
    /// In front of these, a dotted number is a version, not a date: "version 2.1.2024".
    VERSION_LEAD (i) = r"\b(?:v|ver|version|release|rel|build|rev|revision|firmware|update|patch)\.?\s*$"
}
text! {
    /// Words that change which days a period covers. Left unread beside a match, the answer is
    /// not the one the writer asked for -- "March 2024 to date" is not all of March 2024. We
    /// cannot resolve every combination, but we can refuse to pretend we read it.
    /// A clock time. It has to carry am/pm or a colon: a bare number beside a date is far more
    /// often a day or a year, and "15 Mar 24" must not read its own year as four in the morning.
    CLOCK = r"(?:\d{{1,2}}(?::\d{{2}})?\s*(?:a\.m\.|p\.m\.|am|pm)|\d{{1,2}}:\d{{2}}|noon|midday|midnight)"
}
pattern! {
    QUALIFIER_AFTER (i) =
        r"^\W*(?:to\s+date|ago|onwards?|or\s+(?:later|earlier)|ytd|mtd|qtd)\b"
        // "yesterday at 2pm" is a moment; the answer is a whole day. That is a wider period
        // than the one asked for, so it may not be wrong, but it is certainly not complete.
        // Only a preposition counts: a clock time sitting straight against a date is part of a
        // timestamp -- "2024-03-15T14:30:00Z", "Mar 15 14:30:00" -- where the day is the
        // documented answer and nothing was overlooked.
        r"|^\W*(?:at|by|around|@)\s*{CLOCK}(?!\w)"
        // A part of the day needs no preposition: "tomorrow morning" is half a day at most.
        r"|^\s+(?:morning|afternoon|evening|night|lunchtime|midday|noon)\b"
}
pattern! {
    /// The "-25" of "Q3 2024-25", where nothing said whether 2024-25 is one fiscal year or two.
    SPLIT_YEAR_TAIL = r"^[-/]'?\d{{2}}(?![\d/-])"
}
pattern! {
    /// "next Monday week", "Monday week" -- British for the Monday after next. Read as the
    /// weekday alone it is a week early, so a weekday followed by "week" is a partial read.
    WEEKDAY_THEN_WEEK (i) = r"^\s+week\b(?!\s*\d)"
}
pattern! { ENDS_IN_WEEKDAY (i) = r"\b(?:{ANY_OF_WEEKDAY_NAMES})\s*$" }
pattern! {
    /// "a week on Monday", "two weeks from Friday" -- a weekday pushed on by a stated count.
    WEEKS_ON (i) = r"\b(?:a|one|two|three|\d+)\s+weeks?\s+(?:on|from)\s+$"
}
pattern! {
    /// "the week of", "the quarter of", "week commencing" -- a period named by a date in it.
    UNIT_OF (i) = r"\b(week|month|quarter|half|year)\s+(?:of|commencing|beginning|starting)\s+(?:the\s+)?$"
}
pattern! {
    /// One blank, then the rest of the run left to "\W*", which takes blanks too: "\s+\W*" tries
    /// every split of a long run of blanks between the two, and so costs its length squared.
    QUALIFIER_BEFORE (i) =
        r"\b(?:first\s+half|second\s+half|latter\s+half|beginning|start|early|middle|mid|late|"
        r"end|same|this\s+time|\d{{1,2}}(?:st|nd|rd|th))\s(?:\s*(?:of|in)\s)?\W*$"
        // "a year from March" is March next year, not March. Only "from now"/"from today"
        // are actually resolved, so any other tail here is a period we did not compute.
        r"|\b(?:a|an|\d{{1,2}}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)\s+"
        r"(?:day|week|fortnight|month|quarter|half|year)s?\s+from\s(?:\s*the\s)?\W*$"
        // "between 2 and 5 years ago" is a run of years; only its far end was read.
        r"|\bbetween\s+(?:\d{{1,3}}|one|two|three|four|five|six|seven|eight|nine|ten)\s+and\s+$"
        // "within 30 days of 15 March": a window around the date, either side of it.
        r"|\bwithin\s+(?:a|an|\d{{1,3}}|one|two|three|four|five|six|seven|eight|nine|ten)\s+"
        r"(?:day|week|fortnight|month|quarter|year)s?\s+of\s+(?:the\s+)?$"
        // The same clock time, on the other side: "at 3pm on Tuesday", "between 2pm and 4pm
        // yesterday".
        r"|\b(?:at|by|around)\s+{CLOCK}(?:\s+(?:on|of))?\s*\W*$"
        // Two clocks first, so "between 2pm and 4pm yesterday" reports the window it dropped
        // rather than just the "4pm" nearest the match. Leftmost wins, so order is enough.
        r"|\b{CLOCK}\s*(?:and|to|till|until|-)\s*{CLOCK}\s*\W*$"
        r"|\b{CLOCK}\s*\W*$"
}
pattern! {
    /// An nth-of phrase whose period went unread: "last day of term", "the last Friday of her
    /// career", "last 3 months of the year". The rules that cover the targets we *can* read run
    /// first, so anything still shaped like this had its target dropped -- and the answer is
    /// then a different date, not a rounder one. "last day of term" resolves to yesterday.
    NTH_LEAD (i) =
        r"^(?:the\s+)?(?:last|first|final|second|third|fourth|fifth|"
        r"\d{{1,2}}(?:st|nd|rd|th))\b"
}
pattern! {
    /// Takes a word or two past the preposition, so the diagnostic can name what it dropped --
    /// "of her career" rather than "of h".
    NTH_TAIL (i) = r"^\W*(?:of|in)\s+(?:the\s+)?[a-z]+(?:\s+[a-z]+)?"
}
pattern! {
    /// "last MTD March", when last month was not March: the month is left unread.
    ENDS_IN_LAST_TO_DATE (i) = r"^(?:the\s+)?(?:l[mq]td|(?:last|previous|prior|ly|py)\b.*\b[mqw]td)\s*$"
}
pattern! {
    THEN_A_MONTH (i) = r"^\s+(?:(?:to|through|until|till|ending)\s+)?(?!may\s+[a-z])(?:{ANY_OF_MONTH_NAMES})\b"
}
pattern! {
    /// "March MTD 2024 orders": the month's year, or a count of orders?
    ENDS_IN_MONTH_TO_DATE (i) = r"\b(?:{ANY_OF_MONTH_NAMES})\s+(?:[ymq]\W?t\W?d\.?|year[\s-]*to[\s-]*date)$"
}
pattern! { THEN_A_YEAR = r"^\.?\s+(?:19|20)\d{{2}}(?![-/.]?\d)(?!\w)" }
pattern! {
    /// "the second last Friday", with nothing it is counted in: of the month, or before last?
    ORDINAL_THEN (i) = r"\bthe\s+(?:second|third|fourth|fifth)[\s-]+$"
}
pattern! { ARTICLE (i) = r"(?<![\w'])the\s+$" }

pattern! { ONWARDS (i) = r"^\s*onwards?\b" }
pattern! {
    /// "2012 and later", "2012 or after": everything from it, inclusive -- but not when another
    /// date follows, as in "Q1 and after Q2", where the word is that date's.
    AND_LATER (i) = r"^\s*(?:and|or)\s+(?:later|after|beyond|onwards?)\b{NO_DATE_AFTER}"
}
pattern! {
    /// Not before one unit: "2024 and prior year" is two years. "2012 and prior years" is up to
    /// 2012.
    AND_EARLIER (i) =
        r"^\s*(?:and|or)\s+(?:earlier|before|prior)\b{NO_DATE_AFTER}"
        r"(?!\s+(?:year|quarter|month|week|fortnight|half|day|period)\b)"
}
/// What may stand after a date and says which side of it is meant.
static MOD_SUFFIXES: [(&Pattern, Mod); 3] =
    [(&ONWARDS, Mod::Since), (&AND_LATER, Mod::Since), (&AND_EARLIER, Mod::Until)];

/// The bounding words straight after a date, and where they end in `after`.
pub fn suffix_mod(after: &str) -> Option<(Mod, usize)> {
    if after.is_empty() {
        return None;
    }
    MOD_SUFFIXES.iter().find_map(|(pattern, bound)| Some((*bound, pattern.end_at(after, 0)?)))
}

/// The words that the prefixes can end in. Most dates follow some other word -- "in", "for", a
/// measure -- and need no search at all.
const PREFIX_LAST_WORDS: [&str; 34] = [
    // "w.e. f." and "w e f", spaced as people type it.
    "of",
    "on",
    "at",
    "after",
    "before",
    "than",
    "including",
    "from",
    "wef",
    "w.e.f",
    "by",
    "e.f",
    "f",
    "ef",
    "w.ef",
    "we.f",
    "since",
    "starting",
    "beginning",
    "commencing",
    "in",
    "with",
    "to",
    "preceding",
    "pre",
    "upto",
    "until",
    "untill",
    "till",
    "til",
    "uptil",
    "through",
    "thru",
    "beyond",
];

/// The bounding words straight before a date, "no later than" or "w.e.f.".
pub struct Bound<'t> {
    pub modifier: Mod,
    pub start: usize,
    pub words: &'t str,
}

/// Words that end no word with a hyphen, as "by" does in "stand-by": here it was a dash, "sales—since
/// March".
const AFTER_A_DASH: [&str; 5] = ["since", "until", "till", "before", "after"];

/// Whether a bounding word ends `before`, whatever sign stands in front of it: "(since", "due:by".
/// REGRESSION: only a blank could, and "sales (before March)" was March itself. A part of a word is
/// none, as in "stand-by", "before/after" and "before-and-after".
fn ends_in_a_bounding_word(before: &str) -> bool {
    let Some(last) = before.split(is_space).rfind(|w| !w.is_empty()) else { return false };
    let last = last.trim_end_matches('.').to_lowercase();
    PREFIX_LAST_WORDS.iter().any(|word| {
        let Some(lead) = last.strip_suffix(word) else { return false };
        let joined = |sign| lead.strip_suffix(sign).filter(|rest| rest.ends_with(is_word));
        if let Some(rest) = joined('-') {
            return AFTER_A_DASH.contains(word)
                && !rest.contains('-')
                && !PREFIX_LAST_WORDS.contains(&rest);
        }
        let on = |rest: &str| rest.strip_suffix("on").is_some_and(|lead| !lead.ends_with(is_word));
        joined('/').is_none_or(on) && !lead.ends_with(is_word)
    })
}

pub fn prefix_mod(before: &str) -> Option<Bound<'_>> {
    // "pre-2012" and "post-2012" end in a hyphen.
    let blank = before.ends_with(is_space) && ends_in_a_bounding_word(before);
    if !blank && !before.ends_with('-') {
        return None;
    }
    let found = MOD_PREFIX_ANY.search(before, 0)?;
    let which = (0..MOD_PREFIXES.len()).find(|i| found.span(i + 1).is_some())?;
    Some(Bound { modifier: MOD_PREFIXES[which].1, start: found.start(), words: found.whole() })
}

/// A comparison operator straight before a date, and where it begins.
pub fn operator_before(before: &str) -> Option<(Mod, usize)> {
    if !before.contains(['<', '>', '≥', '≤']) {
        return None;
    }
    let found = OPERATOR.search(before, 0)?;
    let bound = match found.get(1)? {
        ">=" | "=>" | "≥" => Mod::Since,
        "<=" | "=<" | "≤" => Mod::Until,
        ">" => Mod::After,
        _ => Mod::Before,
    };
    Some((bound, found.span(1)?.0))
}

/// One day named from today -- "today", "tomorrow", "Friday", "next Monday" -- which a count can
/// move on from, as it moves on from "15 March". Not a run of weekdays.
pub fn a_day_from_today(spec: &Spec) -> bool {
    spec.kind == Kind::DayKeyword
        || spec.kind == Kind::Weekday && spec.weekday_span.is_none() && spec.count.is_none()
}

/// Whether `spec` is one day: "15 March", but also "15th of March", "the 15th", "the last day of
/// March", "the first Monday of March" -- a day picked out of a period.
pub fn names_a_day(spec: &Spec) -> bool {
    matches!(spec.kind, Kind::AbsDay | Kind::DayKeyword | Kind::Weekday)
        || spec.day_of_period.is_some()
        || spec.nth_weekday.is_some()
}

/// Whether a match of `rule` needs a cue in "balanced" mode.
pub fn is_weak(rule: &str) -> bool {
    matches!(rule, "month" | "bare_year" | "weekday" | "ordinal_day" | "week_bare" | "quoted_year")
}

const JOINING_WORDS: [&str; 14] = [
    "vs", "versus", "and", "or", "to", "through", "thru", "till", "until", "against", "compared",
    "plus", "than", "over",
];
/// Nouns a month can own or qualify, so they are never surname or possessive evidence.
const MONTH_NOUNS: [&str; 38] = [
    "quarter",
    "month",
    "year",
    "half",
    "period",
    "results",
    "figures",
    "numbers",
    "revenue",
    "revenues",
    "sales",
    "report",
    "reports",
    "data",
    "total",
    "totals",
    "earnings",
    "close",
    "forecast",
    "budget",
    "actuals",
    "performance",
    "growth",
    "spend",
    "cost",
    "costs",
    "invoice",
    "invoices",
    "statement",
    "statements",
    "onwards",
    "quarterly",
    "monthly",
    "target",
    "targets",
    "run",
    "intake",
    "cohort",
];

/// Whether a month word is being used as somebody's name.
///
/// Four signals, each on its own enough: a title in front, a surname behind, a possessive over a
/// noun no month owns, or a verb only people perform. None of them needs a name list, which is the
/// point -- June, May, April and August are all common names and no list would ever be complete.
///
/// This is shape, not meaning: "June saw record sales" is genuinely ambiguous and stays a month.
/// The aim is only to stop the confident errors.
pub fn looks_like_a_person(text: &str, start: usize, end: usize) -> bool {
    let next = after(text, end, 24);
    if NAME_TITLE.is_in(before(text, start, 24)) || PERSON_VERB.starts(next) {
        return true;
    }
    let goes_with_a_month = |word: &str| MONTH_NOUNS.contains(&word.to_lowercase().as_str());
    if opens_with_a_capital(&text[start..]) {
        let surname = SURNAME.at(next, 0);
        if let Some(surname) = surname.as_ref().and_then(|m| m.get(1)) {
            let joins = JOINING_WORDS.contains(&surname.to_lowercase().as_str());
            if !joins && !goes_with_a_month(surname) {
                return true;
            }
        }
    }
    let owned = POSSESSIVE.at(next, 0);
    owned.is_some_and(|m| m.get(1).is_some_and(|noun| !goes_with_a_month(noun)))
}

pub fn opens_with_a_capital(text: &str) -> bool {
    text.starts_with(char::is_uppercase)
}
