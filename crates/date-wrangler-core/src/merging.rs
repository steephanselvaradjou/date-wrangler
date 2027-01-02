//! Joined periods as one span: "Q1 to Q3", "from March to June", "between March and June".

use crate::connectors::{Diagnostic, Notes, Raw, RANGE_LEAD};
use crate::date::Date;
use crate::linking::unify;
use crate::modifiers::{apply_modifier, Free};
use crate::pipeline::{emit, weekday_clash, Asked, DOUBTFUL, TO_DATE_END, YEAR_GUESSED};
use crate::resolve::{apply_mod, default_year_for, resolve, to_date_ending};
use crate::spec::{Kind, Spec};
use crate::text::{back, part, quoted, strip};
use crate::types::{DateMatch, DateRange, Grain};

/// The two ends of a span, in order.
struct Ends {
    first: DateRange,
    last: DateRange,
    /// Whether the first is a year before the one it would be in by itself.
    went_back: bool,
    /// Whether a year that was said may be that of either end.
    either_year: bool,
}

/// Why there is no span. None if there is nothing wrong with the two dates.
type NoSpan = Option<&'static str>;

const NOT_FORWARD: NoSpan = Some("range does not end after it starts");

impl Asked<'_> {
    /// The periods of `chain` as one range, from the start of the first to the end of the last,
    /// wrapping a year if they invert.
    ///
    /// A list -- "Q1 and Q3" -- never gets here: "and" without "between" links its periods as a list,
    /// and each comes back on its own.
    ///
    /// `suspect` is the period, counted from the end of the chain, that the last chain could not run
    /// through. A chain that is no span is tried again from its second period, and then its third,
    /// so in a long one the same period is in the way each time.
    pub fn merge(
        &self,
        chain: &[Raw],
        free: Free,
        suspect: &mut Option<usize>,
        notes: &mut Notes,
    ) -> Option<DateMatch> {
        let body = &*self.body;
        let (a, b) = (chain[0], chain[chain.len() - 1]);
        let mut say = |start: usize, why: &str| {
            notes.add(|| Diagnostic::new(body, start, b.end, "range", why));
        };
        let (sa, sb) = unify(a.spec, b.spec, a.rule == "year_first");
        let to_date = if chain.len() == 2 { self.to_date_ends(&a, &b, &sa, &sb) } else { None };
        let ends = match to_date {
            Some(ends) => Ok(ends),
            None => self.resolved(&sa).and_then(|first| Ok((first, self.resolved(&sb)?))),
        };
        let ends = ends.and_then(|(first, last)| {
            let gap = part(body, a.end, b.start);
            let ends = self.in_order((&a, &sa, first), (&b, &sb, last), gap, to_date.is_some());
            ends.map_err(|why| why.map(str::to_string))
        });
        let ends = match ends {
            Ok(ends) => ends,
            Err(why) => {
                if let Some(why) = why {
                    say(a.start, &why);
                }
                return None;
            }
        };
        let against = |at: usize| !self.runs_through(&chain[at], &sb, &ends);
        let middle = 1..chain.len() - 1;
        let known = suspect.and_then(|from_the_end| chain.len().checked_sub(from_the_end));
        let known = known.filter(|at| middle.contains(at) && against(*at));
        if let Some(at) = known.or_else(|| middle.clone().find(|at| against(*at))) {
            *suspect = Some(chain.len() - at);
            say(a.start, "range does not run forward through its middle");
            return None;
        }
        let Ends { first, last, .. } = ends;
        let grain = first.grain.max(last.grain);
        let merged = DateRange {
            // "weeks 3-5 of FY25" runs from one counted week to another, so it is counted too.
            counted_in_period: first.counted_in_period && last.counted_in_period,
            ..DateRange::of(first.start, last.end, grain, first.basis)
        };
        if to_date.is_some() {
            // "before YTD to March" is before that year to date, as "before YTD March" is.
            let whole = apply_modifier(&Raw { end: b.end, ..a }, body, free);
            if whole.spec.modifier.is_some() {
                let bounded = apply_mod(merged, whole.spec.modifier, self.day).ok()?;
                let span = (whole.start, whole.end);
                return Some(emit(bounded, span, self.norm, whole.spec.confidence, None));
            }
        }
        let mut confidence = a.spec.confidence.min(b.spec.confidence);
        // A relative end fixes the other's year: "Q1 to last month" is this year's Q1.
        let guessed =
            |one: &Spec, other: &Spec| !other.is_relative() && self.year_guessed(one, self.day);
        if ends.either_year || guessed(&sa, &sb) || guessed(&sb, &sa) {
            confidence = confidence.min(YEAR_GUESSED);
        }
        if let Some(clash) = weekday_clash(&sa, &first).or_else(|| weekday_clash(&sb, &last)) {
            confidence = confidence.min(DOUBTFUL);
            say(a.start, &clash);
        }
        let window = back(body, a.start, 12).max(free.from);
        let lead = RANGE_LEAD.search(part(body, window, a.start), 0);
        let start = lead.map_or(a.start, |lead| window + lead.start());
        if adds_nothing(&first, &last) {
            confidence = confidence.min(DOUBTFUL);
            let said = quoted(&body[start..b.end]);
            let why = format!(
                "read {said} as {merged}, but it ends inside the period it starts with, so the \
                 first period adds nothing"
            );
            say(start, &why);
        }
        Some(emit(merged, (start, b.end), self.norm, confidence, Some((first, last))))
    }

    fn resolved(&self, spec: &Spec) -> Result<DateRange, Option<String>> {
        resolve(spec, self.day, self.cfg).map_err(|why| Some(why.message().to_string()))
    }

    fn to_date_ends(
        &self,
        a: &Raw,
        b: &Raw,
        sa: &Spec,
        sb: &Spec,
    ) -> Option<(DateRange, DateRange)> {
        let (to_date, month) = to_date_ending(sa, sb, self.day, self.cfg)?;
        let gap = part(&self.body, a.end, b.start);
        let straight_after = TO_DATE_END.whole(gap).is_some_and(|gap| gap.get(1).is_none());
        if straight_after && b.spec.kind == Kind::AbsMonth && month.contains(self.day) {
            // "MTD June", in June, is June so far: the month it names is the one it is in.
            let end = Some(self.day.plus_days(1)?);
            return Some((DateRange { end, ..to_date }, DateRange { end, ..month }));
        }
        Some((to_date, month))
    }

    /// The two ends with a year moved where they are out of order.
    ///
    /// The far end must finish strictly after the near end begins. Testing only for "ends before it
    /// starts" misses adjacency: in "Q2 to Q1" the end of Q1 is exactly the start of Q2, giving an
    /// empty range that quietly matches no rows.
    fn in_order(
        &self,
        (a, sa, first): (&Raw, &Spec, DateRange),
        (b, sb, last): (&Raw, &Spec, DateRange),
        gap: &str,
        to_date: bool,
    ) -> Result<Ends, NoSpan> {
        let ends = Ends { first, last, went_back: false, either_year: false };
        let Some((near, far)) = first.start.zip(last.end).filter(|(near, far)| far <= near) else {
            return Ok(ends);
        };
        // Which end to shift depends on which one the writer pinned. "Q4 2024 to Q1" means the Q1
        // after it; "from H2 to H1 2025" means the H2 before it. Only an inferred year may move, so
        // "Mar 2024 to Jan 2024" stays rejected.
        //
        // The year comes from the unified spec: a fiscal label cannot be read off the dates.
        //
        // An end counted from today -- "last month", "today", "Friday" -- has no year to move, so
        // the start moves instead: "15 March to last month" began last March.
        //
        // With no year on either, it is the latest one begun: "November to January", asked in June
        // 2026, began in November 2025. And "November to January last year" is the one that ended
        // last year, as with a year written. It may be the one that began then; "last year's
        // November" says so.
        let year_first = a.rule == "year_first";
        let ends = Ends { either_year: sb.year_offset.is_some() && !year_first, ..ends };
        if !to_date && !year_first {
            if let Some(first) = self.latest_begun(sa, sb, &first, &last) {
                return Ok(Ends { first, went_back: true, ..ends });
            }
        }
        let may_move = !no_such_end(sa, sb);
        let year = sb.year.or_else(|| default_year_for(sb, self.day, self.cfg));
        if let Some(year) = year.filter(|_| may_move && !b.spec.names_another_year()) {
            let later = Spec { year: Some(year + 1), ..*sb };
            let last = resolve(&later, self.day, self.cfg).ok();
            let last = last.filter(|last| last.end.is_some_and(|end| end > near));
            let last = last.ok_or(NOT_FORWARD)?;
            let days = last.end.map_or(0, |end| end.days_since(near));
            if is_a_far_week(sa, sb, gap, days) {
                return Err(None); // two dates, and nothing wrong with either
            }
            return Ok(Ends { last, ..ends });
        }
        if may_move && !a.spec.names_another_year() {
            let back = self.a_year_back(sa);
            if let Some(first) = back.filter(|r| r.start.is_some_and(|start| far > start)) {
                return Ok(Ends { first, went_back: true, ..ends });
            }
        }
        Err(NOT_FORWARD)
    }

    /// The start of a span that names no year, a year back, where the start in the year in progress
    /// is still to come: `first` and `last` are its two ends there, out of order.
    ///
    /// None where a year is said, an end counts from today, or the span has begun -- or where a
    /// weekday written with a day says it is another year: "Monday 16 November to 10 January", asked
    /// in June 2026, is the November to come, whose 16th is a Monday.
    fn latest_begun(
        &self,
        a: &Spec,
        b: &Spec,
        first: &DateRange,
        last: &DateRange,
    ) -> Option<DateRange> {
        if a.is_relative()
            || b.is_relative()
            || first.start.is_none_or(|start| start <= self.day)
            || a.names_another_year()
            || b.names_another_year()
        {
            return None;
        }
        let back = self.a_year_back(a)?;
        let runs = back.start.zip(last.end).is_some_and(|(start, end)| start < end);
        let clash = weekday_clash(a, &back).is_some() || weekday_clash(b, last).is_some();
        (runs && !clash).then_some(back)
    }

    /// `spec` a year before the one it would be read in, if there is such a day.
    fn a_year_back(&self, spec: &Spec) -> Option<DateRange> {
        let year = spec.year.or_else(|| default_year_for(spec, self.day, self.cfg))?;
        resolve(&Spec { year: Some(year - 1), ..*spec }, self.day, self.cfg).ok()
    }

    /// Whether a span runs forward through `mid`, a period between its ends: "1Q to yesterday to
    /// 2000" does not.
    fn runs_through(&self, mid: &Raw, last: &Spec, ends: &Ends) -> bool {
        let spec = unify(mid.spec, *last, false).0;
        let mut found = resolve(&spec, self.day, self.cfg).ok();
        let past_the_end = |start: Date| ends.last.end.is_some_and(|end| start >= end);
        if ends.went_back && found.and_then(|r| r.start).is_some_and(past_the_end) {
            found = self.a_year_back(&spec); // "November to December to January"
        }
        let Some(mid) = found else { return false };
        let Some((from, to)) = ends.first.start.zip(ends.last.end) else { return true };
        mid.start.is_none_or(|start| start >= from) && mid.end.is_none_or(|end| end <= to)
    }
}

/// How many days on a week of the next year may end a span after a dash.
const FARTHEST_WEEK: i64 = 183;

/// Whether the dash in "1 March 2027 - week 1 kickoff" only sets the words apart: not in "November
/// 2027 - week 3", "week 30 - week 4" or "1 March 2027 to week 1".
fn is_a_far_week(a: &Spec, b: &Spec, gap: &str, days: i64) -> bool {
    let is_a_week = |spec: &Spec| matches!(spec.kind, Kind::IsoWeek | Kind::NumberedWeek);
    is_a_week(b)
        && !is_a_week(a)
        && days > FARTHEST_WEEK
        && matches!(strip(gap), "-" | "\u{2013}" | "\u{2014}")
}

/// Whether `b` may not move a year to make a span: "last MTD to March", asked in June, is not last
/// month to a March to come. "last QTD to May" runs forward as it stands.
fn no_such_end(a: &Spec, b: &Spec) -> bool {
    a.kind == Kind::ToDate
        && a.unit != Some(Grain::Year)
        && (a.direction < 0 || a.names_a_year())
        && matches!(b.kind, Kind::AbsMonth | Kind::AbsDay)
        && (b.year.is_none() || b.year == a.year)
}

/// "from the start of A to the end of B" is a sensible thing to ask even when B lies inside A --
/// "Q1 to 15 March" stops partway through Q1. It stops being sensible when B begins no later than A
/// does: "Q1 to January" is just January, and A has said nothing at all.
fn adds_nothing(first: &DateRange, last: &DateRange) -> bool {
    let (Some(a), Some(b)) = (first.start.zip(first.end), last.start.zip(last.end)) else {
        return false;
    };
    b.0 <= a.0 && b.1 < a.1
}
