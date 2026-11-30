//! Calendar period contracts.

use spatie_analytics::{Date, Period};

fn date(value: &str) -> Date {
    value.parse().unwrap()
}

// Ported from PHP PeriodTest.php with an explicit property-local "today".
#[test]
fn creates_day_month_year_and_explicit_periods() {
    for (period, start, end) in [
        (
            Period::days(10, date("2016-01-01")).unwrap(),
            "2015-12-22",
            "2016-01-01",
        ),
        (
            Period::months(10, date("2016-01-10")).unwrap(),
            "2015-03-10",
            "2016-01-10",
        ),
        (
            Period::years(2, date("2016-01-12")).unwrap(),
            "2014-01-12",
            "2016-01-12",
        ),
        (
            Period::create(date("2015-12-22"), date("2016-01-01")).unwrap(),
            "2015-12-22",
            "2016-01-01",
        ),
    ] {
        assert_eq!(
            (period.start_date(), period.end_date()),
            (date(start), date(end))
        );
    }
}

#[test]
fn inclusive_lookbacks_cross_calendar_boundaries_and_clamp_month_ends() {
    let today = date("2024-03-31");
    assert_eq!(
        Period::days(30, today).unwrap().start_date(),
        date("2024-03-01")
    );
    assert_eq!(Period::days(0, today).unwrap().start_date(), today);
    assert_eq!(
        Period::months(1, today).unwrap().start_date(),
        date("2024-02-29")
    );
    assert_eq!(
        Period::years(1, date("2024-02-29")).unwrap().start_date(),
        date("2023-02-28")
    );
    assert_eq!(
        Period::days(2, date("2026-01-01")).unwrap().start_date(),
        date("2025-12-30")
    );
    assert_eq!(Period::months(0, today).unwrap().end_date(), today);
}

#[test]
fn rejects_reversed_and_overflowing_periods() {
    assert!(Period::create(date("2026-11-30"), date("2026-11-29")).is_err());
    assert!(Period::days(u64::MAX, date("2026-11-30")).is_err());
    assert!(Period::months(u32::MAX, date("2026-11-30")).is_err());
    assert!(Period::years(u32::MAX, date("2026-11-30")).is_err());
}
