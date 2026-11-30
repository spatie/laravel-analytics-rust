#![doc = include_str!("../README.md")]

mod analytics;
mod auth;
mod error;
mod period;
mod report;

pub use analytics::{Analytics, Config};
pub use error::Error;
pub use jiff::civil::Date;
pub use period::Period;
pub use report::{
    Country, DailyVisitorsAndPageViews, MostVisitedPage, Referrer, VisitorsAndPageViews,
};

#[cfg(doctest)]
mod guide {
    include!(concat!(env!("OUT_DIR"), "/documentation.rs"));
}
