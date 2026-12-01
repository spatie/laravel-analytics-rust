use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::{Error, ReportError};

/// Active users and pageviews over the entire period, without a date breakdown.
/// Active users are deduplicated by GA4; summing daily users does not give this total.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisitorsAndPageViews {
    /// Distinct active users in the requested period.
    pub active_users: u64,
    /// Screen and page view events.
    pub screen_page_views: u64,
}

/// A recorded day, in chronological order. Unrecorded dates are not fabricated.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyVisitorsAndPageViews {
    /// Calendar date in the property's timezone.
    pub date: Date,
    /// Active users on this day (not additive across days).
    pub active_users: u64,
    /// Screen and page view events on this day.
    pub screen_page_views: u64,
}

/// A page-title and full-URL combination, ranked by pageviews descending.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MostVisitedPage {
    /// Recorded page title.
    pub page_title: String,
    /// GA4 fullPageUrl, which can omit the scheme and include a query string.
    pub full_page_url: String,
    /// Screen and page view events for this title/URL combination.
    pub screen_page_views: u64,
}

/// A referring URL ranked by pageviews descending.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Referrer {
    /// Recorded referring URL; an empty string is a valid GA4 value.
    pub page_referrer: String,
    /// Screen and page view events.
    pub screen_page_views: u64,
}

/// A country ranked by pageviews descending.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Country {
    /// Country label returned by GA4, including `(not set)`.
    pub country: String,
    /// Screen and page view events.
    pub screen_page_views: u64,
}

/// Visitors and pageviews grouped by page title.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageVisitorsAndPageViews {
    /// Recorded page title.
    pub page_title: String,
    /// Distinct active users.
    pub active_users: u64,
    /// Screen and page view events.
    pub screen_page_views: u64,
}

/// Visitors and pageviews grouped by page title and date.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyPageVisitorsAndPageViews {
    /// Recorded page title.
    pub page_title: String,
    /// Date in the property's timezone.
    pub date: Date,
    /// Distinct active users on this day.
    pub active_users: u64,
    /// Screen and page view events.
    pub screen_page_views: u64,
}

/// A browser ranked by pageviews.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Browser {
    /// Browser label returned by GA4.
    pub browser: String,
    /// Screen and page view events.
    pub screen_page_views: u64,
}

/// An operating system ranked by pageviews.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperatingSystem {
    /// Operating system label returned by GA4.
    pub operating_system: String,
    /// Screen and page view events.
    pub screen_page_views: u64,
}

/// Active users grouped by new/returning classification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserType {
    /// GA4 classification, including `(not set)`.
    pub new_vs_returning: String,
    /// Distinct active users.
    pub active_users: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Response {
    #[serde(default)]
    pub dimension_headers: Vec<Header>,
    #[serde(default)]
    pub metric_headers: Vec<Header>,
    #[serde(default)]
    pub rows: Vec<Row>,
    #[serde(default)]
    pub row_count: u64,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Header {
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Row {
    #[serde(default)]
    pub dimension_values: Vec<Value>,
    pub metric_values: Vec<Value>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Value {
    pub value: String,
}

impl Row {
    pub fn take_dimension(&mut self, index: usize) -> String {
        std::mem::take(&mut self.dimension_values[index].value)
    }

    pub fn date(&self, index: usize) -> Result<Date, Error> {
        Date::strptime("%Y%m%d", &self.dimension_values[index].value)
            .map_err(|_| ReportError::Date.into())
    }

    pub fn count(&self, index: usize) -> Result<u64, Error> {
        self.metric_values[index]
            .value
            .parse()
            .map_err(|_| ReportError::Count.into())
    }
}
