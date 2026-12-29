//! Web services. Nothing here can block the game.

pub mod activity;
pub mod dedimania;
pub mod gbx;
pub mod karma;
pub mod ranking;
pub mod replay;
pub mod tmrpg;
pub mod tmx;

use anyhow::Result;
use std::time::Duration;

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
