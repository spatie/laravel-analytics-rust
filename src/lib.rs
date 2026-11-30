#![doc = include_str!("../README.md")]

mod analytics;
mod auth;
mod config;
mod error;
mod period;
mod query;
mod report;
mod transport;

pub use analytics::Analytics;
pub use config::Config;
pub use error::Error;
pub use jiff::civil::Date;
pub use period::Period;
pub use query::{MinuteRange, OrderBy, Query, ReportRow, ReportValue};
pub use report::{
    Browser, Country, DailyPageVisitorsAndPageViews, DailyVisitorsAndPageViews, MostVisitedPage,
    OperatingSystem, PageVisitorsAndPageViews, Referrer, UserType, VisitorsAndPageViews,
};

#[cfg(doctest)]
mod guide {
    include!(concat!(env!("OUT_DIR"), "/documentation.rs"));
}
