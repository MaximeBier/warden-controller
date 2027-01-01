//! Web services. Nothing here can block the game.

pub mod activity;
pub mod dedimania;
pub mod gbx;
pub mod karma;
pub mod nations;
pub mod pages;
pub mod ranking;
pub mod replay;
pub mod saved;
pub mod tmrpg;
pub mod tmx;

use crate::server::now;
use anyhow::Result;
use reqwest::{Response, StatusCode};
use std::time::Duration;
use time::{OffsetDateTime, format_description::well_known::Rfc2822};

const DAY: i64 = 24 * 3600;

/// Why a delivery did not work.
#[derive(Debug)]
pub enum Failure {
    /// Try again later.
    Retry(String),
    /// The service answered with an error: a few more tries, no more.
    Refused(String),
    /// Trying again cannot help.
    Final(String),
}

impl From<reqwest::Error> for Failure {
    fn from(e: reqwest::Error) -> Self {
        // Addresses can hold signatures: leave them out of the logs.
        Failure::Retry(e.without_url().to_string())
    }
}

pub fn http() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(concat!("Warden-Controller/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::limited(3))
        .cookie_store(true)
        .build()?)
}

/// How many times a service may refuse the same thing.
pub const MAX_REFUSALS: u32 = 5;

/// Seconds to wait after a failure: one minute, then twice as long each time,
/// up to one hour.
pub fn retry_delay(attempts: u32) -> i64 {
    (60 << attempts.min(6)).min(3600)
}

/// For how many seconds a site that refused must be left alone in the background: a day, or as
/// long as it says.
fn refusal(response: &Response) -> Option<i64> {
    let refused = matches!(response.status(), StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS);
    refused.then(|| rest(response.headers().get("retry-after").and_then(|h| h.to_str().ok()), now()))
}

/// `Retry-After` is in seconds or a date.
fn rest(after: Option<&str>, now: i64) -> i64 {
    let date = |s: &str| Some(OffsetDateTime::parse(s, &Rfc2822).ok()?.unix_timestamp() - now);
    let asked = after.and_then(|s| s.trim().parse().ok().or_else(|| date(s.trim())));
    asked.unwrap_or(0).clamp(DAY, 30 * DAY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_lasts_a_day_or_longer() {
        assert_eq!([None, Some("60"), Some("soon")].map(|s| rest(s, 0)), [DAY; 3]);
        assert_eq!(rest(Some("172800"), 0), 2 * DAY);
        assert_eq!(rest(Some("Sun, 04 Jan 1970 00:00:00 GMT"), 0), 3 * DAY);
        assert_eq!(rest(Some("99999999999"), 0), 30 * DAY);
    }
}
