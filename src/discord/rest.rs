//! Requests to Discord. The token never shows up in an error.

use crate::config::Secret;
use anyhow::Result;
use reqwest::{Method, StatusCode};
use serde_json::Value;
use std::time::Duration;

/// Why a request did not work.
#[derive(Debug, PartialEq)]
pub enum Problem {
    /// Too many requests, for this long.
    Wait(Duration),
    /// Discord does not answer, or not well.
    Down(String),
    /// The token is not valid any more.
    Token,
    /// Asking again gives the same answer.
    Refused(u16, String),
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Problem::Wait(time) => write!(f, "too many requests, wait {} s", time.as_secs()),
            Problem::Down(why) => write!(f, "no answer: {why}"),
            Problem::Token => write!(f, "the token is not valid"),
            Problem::Refused(status, why) => write!(f, "refused ({status}): {why}"),
        }
    }
}

#[derive(Clone)]
pub struct Rest {
    http: reqwest::Client,
    api: String,
    token: Secret,
}

pub fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        // Discord wants this form, with an address.
        .user_agent(concat!("DiscordBot (https://localhost, ", env!("CARGO_PKG_VERSION"), ") Warden-Controller"))
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()?)
}

impl Rest {
    pub fn new(http: reqwest::Client, api: &str, token: Secret) -> Self {
        Self { http, api: api.trim_end_matches('/').to_owned(), token }
    }

    pub fn token(&self) -> &str {
        &self.token.0
    }

    pub async fn get(&self, path: &str) -> Result<Value, Problem> {
        self.call(Method::GET, path, None).await.map(|(value, _)| value)
    }

    /// With the time to wait before the next one of this kind.
    pub async fn call(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(Value, Option<Duration>), Problem> {
        let mut request = self
            .http
            .request(method, format!("{}{path}", self.api))
            .header("Authorization", format!("Bot {}", self.token.0));
        if let Some(body) = body {
            request = request.json(body);
        }
        // The address may hold the secret of an answer.
        let down = |e: reqwest::Error| Problem::Down(e.without_url().to_string());
        let answer = request.send().await.map_err(down)?;
        let status = answer.status();
        let header = |name: &str| answer.headers().get(name)?.to_str().ok()?.parse::<f64>().ok();
        let pause = |seconds: f64| Duration::from_secs_f64(seconds.clamp(0.0, 3600.0));
        let next = header("x-ratelimit-remaining")
            .filter(|n| *n < 1.0)
            .and_then(|_| header("x-ratelimit-reset-after"))
            .map(pause);
        let retry = header("retry-after").map(pause);
        let value: Value = serde_json::from_slice(&answer.bytes().await.map_err(down)?).unwrap_or(Value::Null);
        match status {
            s if s.is_success() => Ok((value, next)),
            StatusCode::TOO_MANY_REQUESTS => {
                let time = value["retry_after"].as_f64().map(pause).or(retry).unwrap_or(Duration::from_secs(5));
                Err(Problem::Wait(time.max(Duration::from_millis(100))))
            }
            StatusCode::UNAUTHORIZED => Err(Problem::Token),
            s if s.is_client_error() => {
                Err(Problem::Refused(s.as_u16(), value["message"].as_str().unwrap_or("no reason").to_owned()))
            }
            s => Err(Problem::Down(format!("status {}", s.as_u16()))),
        }
    }
}
