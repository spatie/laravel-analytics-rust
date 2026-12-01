use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{ConfigurationError, Date, Error, Period, ReportError};

/// A named report column. Unknown columns retain their original string values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ReportValue {
    /// A GA4 calendar date.
    Date(Date),
    /// A nonnegative count.
    Count(u64),
    /// A dimension or a metric without a built-in conversion.
    String(String),
}

/// A custom report row, indexed by the requested dimension and metric names.
pub type ReportRow = BTreeMap<String, ReportValue>;

/// Ordering for a dimension or metric in a custom report.
#[derive(Clone, Debug, Serialize)]
pub struct OrderBy {
    #[serde(flatten)]
    column: OrderColumn,
    desc: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
enum OrderColumn {
    Dimension {
        #[serde(rename = "dimensionName")]
        name: String,
    },
    Metric {
        #[serde(rename = "metricName")]
        name: String,
    },
}

impl OrderBy {
    /// Sort by a dimension; `descending = false` means ascending.
    pub fn dimension(name: impl Into<String>, descending: bool) -> Self {
        Self {
            column: OrderColumn::Dimension { name: name.into() },
            desc: descending,
        }
    }

    /// Sort by a metric; `descending = false` means ascending.
    pub fn metric(name: impl Into<String>, descending: bool) -> Self {
        Self {
            column: OrderColumn::Metric { name: name.into() },
            desc: descending,
        }
    }
}

/// A custom GA4 report. Filters use Google's JSON FilterExpression format.
#[derive(Clone, Debug)]
#[must_use]
pub struct Query {
    /// Metric names, in response order. At least one is required.
    pub metrics: Vec<String>,
    /// Dimension names, in response order.
    pub dimensions: Vec<String>,
    /// Maximum total rows returned across pages; defaults to ten.
    pub max_results: u32,
    /// Starting row for standard reports. Realtime reports do not support offsets.
    pub offset: u64,
    /// Sort precedence, first to last.
    pub order_by: Vec<OrderBy>,
    /// Optional dimension FilterExpression.
    pub dimension_filter: Option<Value>,
    /// Optional metric FilterExpression.
    pub metric_filter: Option<Value>,
    /// Include rows whose metrics are all zero (standard reports only).
    pub keep_empty_rows: bool,
}

impl Query {
    /// Create a query with metrics and optional dimensions.
    pub fn new(
        metrics: impl IntoIterator<Item = impl Into<String>>,
        dimensions: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            metrics: metrics.into_iter().map(Into::into).collect(),
            dimensions: dimensions.into_iter().map(Into::into).collect(),
            max_results: 10,
            offset: 0,
            order_by: Vec::new(),
            dimension_filter: None,
            metric_filter: None,
            keep_empty_rows: false,
        }
    }

    /// Set the total row limit across all pages. Defaults to ten.
    /// Invalid pagination is rejected when the query executes.
    pub fn max_results(mut self, maximum: u32) -> Self {
        self.max_results = maximum;
        self
    }

    /// Set the zero-based starting row for standard reports.
    pub fn offset(mut self, offset: u64) -> Self {
        self.offset = offset;
        self
    }

    /// Append a sort column, preserving the precedence of earlier columns.
    pub fn order_by(mut self, order: OrderBy) -> Self {
        self.order_by.push(order);
        self
    }

    /// Set a Google dimension FilterExpression.
    pub fn dimension_filter(mut self, filter: Value) -> Self {
        self.dimension_filter = Some(filter);
        self
    }

    /// Set a Google metric FilterExpression.
    pub fn metric_filter(mut self, filter: Value) -> Self {
        self.metric_filter = Some(filter);
        self
    }

    /// Include rows with zero-valued metrics in standard reports.
    pub fn keep_empty_rows(mut self, keep: bool) -> Self {
        self.keep_empty_rows = keep;
        self
    }

    pub(crate) fn request(&self, range: Range) -> Result<Value, Error> {
        if self.metrics.is_empty()
            || self
                .metrics
                .iter()
                .chain(&self.dimensions)
                .any(String::is_empty)
        {
            return Err(ConfigurationError::Columns.into());
        }
        if self.max_results == 0 || self.offset > (i64::MAX as u64) - u64::from(self.max_results) {
            return Err(ConfigurationError::Pagination.into());
        }
        let mut request = json!({
            "dimensions": self.dimensions.iter().map(|name| json!({"name": name})).collect::<Vec<_>>(),
            "metrics": self.metrics.iter().map(|name| json!({"name": name})).collect::<Vec<_>>(),
            "orderBys": self.order_by,
            "limit": self.max_results.to_string(),
        });
        match range {
            Range::Dates(period) => {
                request["dateRanges"] = json!([period]);
                request["offset"] = json!(self.offset.to_string());
                request["keepEmptyRows"] = json!(self.keep_empty_rows);
            }
            Range::Minutes(period) => {
                if self.offset != 0 || self.keep_empty_rows {
                    return Err(ConfigurationError::RealtimeOptions.into());
                }
                request["minuteRanges"] = json!([period]);
            }
        }
        if let Some(filter) = &self.dimension_filter {
            request["dimensionFilter"] = filter.clone();
        }
        if let Some(filter) = &self.metric_filter {
            request["metricFilter"] = filter.clone();
        }
        Ok(request)
    }
}

/// Inclusive minutes ago for realtime reports on a standard GA4 property.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MinuteRange {
    start_minutes_ago: u8,
    end_minutes_ago: u8,
}

impl MinuteRange {
    /// Select minutes from 0 (current minute) through 29. Start must be >= end.
    pub fn create(start_minutes_ago: u8, end_minutes_ago: u8) -> Result<Self, Error> {
        if start_minutes_ago > 29 || end_minutes_ago > start_minutes_ago {
            return Err(ConfigurationError::MinuteRange.into());
        }
        Ok(Self {
            start_minutes_ago,
            end_minutes_ago,
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Range {
    Dates(Period),
    Minutes(MinuteRange),
}

pub(crate) fn cast(name: &str, value: String) -> Result<ReportValue, Error> {
    match name {
        "date" => Date::strptime("%Y%m%d", &value)
            .map(ReportValue::Date)
            .map_err(|_| ReportError::Date.into()),
        "visitors" | "pageViews" | "activeUsers" | "newUsers" | "screenPageViews"
        | "active1DayUsers" | "active7DayUsers" | "active28DayUsers" => value
            .parse()
            .map(ReportValue::Count)
            .map_err(|_| ReportError::Count.into()),
        _ => Ok(ReportValue::String(value)),
    }
}
