//! The clock of the machine, and the time zones of the world.

use jiff::civil;
use jiff::tz::{self, TimeZone};
use jiff::ZonedDateTime;

use crate::date::Date;
use crate::error::NoZone;

/// The day it is now in `zone`, by its IANA name, or where this runs if none is given.
///
/// On a server the day of the person who asks is seldom that of the machine.
///
/// ```
/// use date_wrangler::{parse_one, today, Config};
///
/// let here = today(None)?;
/// let there = today(Some("Asia/Kolkata"))?;
/// assert!(there.days_since(here).abs() <= 1);
/// assert!(parse_one("yesterday", there, &Config::default()).is_some());
/// # Ok::<(), date_wrangler::NoZone>(())
/// ```
pub fn today(zone: Option<&str>) -> Result<Date, NoZone> {
    let now = ZonedDateTime::now();
    let Some(name) = zone else { return day(now.date()) };
    let there = tz::db().get(name).map_err(|_| NoZone::default())?;
    // Found whatever its capitals are, and a name has only one way to be written.
    match there.iana_name().filter(|written| *written != name) {
        Some(written) => Err(NoZone { near: Some(written.into()) }),
        None => day(at(&now, there)),
    }
}

fn at(now: &ZonedDateTime, zone: TimeZone) -> civil::Date {
    now.with_time_zone(zone).date()
}

fn day(day: civil::Date) -> Result<Date, NoZone> {
    let (year, month) = (i64::from(day.year()), i64::from(day.month()));
    Date::new(year, month, i64::from(day.day())).ok_or_else(NoZone::default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zone_is_found_by_its_name_alone() {
        // 14 hours before UTC to 12 after: never the same day.
        let days = ["Pacific/Kiritimati", "Etc/GMT+12"].map(|zone| today(Some(zone)).unwrap());
        assert_eq!(days[0].days_since(days[1]), 1);
        assert!(today(None).unwrap().days_since(days[1]) <= 1);
        let near = |name: &str| today(Some(name)).map_err(|none| none.near);
        assert_eq!(near("asia/kolkata"), Err(Some("Asia/Kolkata".into())));
        for name in ["IST", "America", "Not/AZone", "../etc", "+05:30"] {
            assert_eq!(near(name), Err(None), "{name}");
        }
        assert!(near("UTC").is_ok() && near("Asia/Calcutta").is_ok());
    }
}
