use jiff::{Span, civil::Date};
use serde::Serialize;

use crate::Error;

/// Inclusive calendar dates interpreted in the GA4 property's timezone.
///
/// Supply `today` explicitly in the property's timezone, not the server's timezone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Period {
    start_date: Date,
    end_date: Date,
}

impl Period {
    /// Create an inclusive date range. Rejects a start after the end.
    pub fn create(start_date: Date, end_date: Date) -> Result<Self, Error> {
        if start_date > end_date {
            return Err(Error::Configuration("start date is after end date".into()));
        }
        Ok(Self {
            start_date,
            end_date,
        })
    }

    /// The preceding `days` days plus `today`. Zero means today only.
    ///
    /// `Period::days(30, today)` includes 31 calendar dates.
    pub fn days(days: u64, today: Date) -> Result<Self, Error> {
        let days = i64::try_from(days)
            .map_err(|_| Error::Configuration("days exceed date range".into()))?;
        let span = Span::new()
            .try_days(days)
            .map_err(|_| Error::Configuration("days exceed date range".into()))?;
        let start = today
            .checked_sub(span)
            .map_err(|_| Error::Configuration("days exceed date range".into()))?;
        Self::create(start, today)
    }

    /// The preceding calendar months through today, clamping to month end.
    pub fn months(months: u32, today: Date) -> Result<Self, Error> {
        let span = Span::new()
            .try_months(months)
            .map_err(|_| Error::Configuration("months exceed date range".into()))?;
        let start = today
            .checked_sub(span)
            .map_err(|_| Error::Configuration("months exceed date range".into()))?;
        Self::create(start, today)
    }

    /// The preceding calendar years through today, clamping leap days.
    pub fn years(years: u32, today: Date) -> Result<Self, Error> {
        let months = years
            .checked_mul(12)
            .ok_or_else(|| Error::Configuration("years exceed date range".into()))?;
        Self::months(months, today)
    }

    /// First included date.
    #[must_use]
    pub fn start_date(self) -> Date {
        self.start_date
    }

    /// Last included date.
    #[must_use]
    pub fn end_date(self) -> Date {
        self.end_date
    }
}
