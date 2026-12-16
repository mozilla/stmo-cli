#![allow(clippy::missing_errors_doc)]

use crate::api::RedashClient;
use crate::config::{self, KeySource};
use anyhow::Result;
use reqwest::StatusCode;
use serde_json::Value;

const EXIT_LOGGED_IN: i32 = 0;
const EXIT_KEY_MISSING: i32 = 3;
const EXIT_KEY_REJECTED: i32 = 4;
const EXIT_SERVER_PROBLEM: i32 = 5;

const REJECTED_KEY_MESSAGE: &str = "Couldn't find resource. Please login and try again.";

enum Verdict {
    Accepted,
    Rejected,
    Unexpected(String),
}

pub async fn check_login(base_url: &str) -> Result<i32> {
    let (source, key) = match config::key_source()? {
        KeySource::Env(key) => ("env", key),
        KeySource::Keychain(key) => ("keychain", key),
        KeySource::Missing => {
            eprintln!(
                "No Redash API key: REDASH_API_KEY is unset and no key is stored. Run \
                 `stmo-cli login` in your own terminal once (macOS), or set REDASH_API_KEY."
            );
            return Ok(EXIT_KEY_MISSING);
        }
    };
    let client = RedashClient::new(base_url.to_string(), &key)?;
    match client.probe_queries().await {
        Ok(probe) => Ok(report(base_url, source, verdict(probe.status, &probe.body))),
        Err(error) => {
            eprintln!("Could not reach {base_url}: {error:#}");
            Ok(EXIT_SERVER_PROBLEM)
        }
    }
}

fn report(base_url: &str, source: &str, verdict: Verdict) -> i32 {
    match verdict {
        Verdict::Accepted => {
            println!("Logged in to {base_url}: key from {source}; server accepted it.");
            EXIT_LOGGED_IN
        }
        Verdict::Rejected => {
            eprintln!(
                "Key rejected by {base_url} (key from {source}). Run `stmo-cli login` with a \
                 current key, or update REDASH_API_KEY."
            );
            EXIT_KEY_REJECTED
        }
        Verdict::Unexpected(reason) => {
            eprintln!("Could not confirm the login with {base_url}: {reason}");
            EXIT_SERVER_PROBLEM
        }
    }
}

fn verdict(status: StatusCode, body: &str) -> Verdict {
    if status.is_success() {
        return if is_queries_list(body) {
            Verdict::Accepted
        } else {
            Verdict::Unexpected(
                "the response is not a Redash queries list; check REDASH_URL".to_string(),
            )
        };
    }
    if is_rejected_key(status, body) {
        return Verdict::Rejected;
    }
    Verdict::Unexpected(format!("HTTP {status}"))
}

fn is_rejected_key(status: StatusCode, body: &str) -> bool {
    matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
        || (status == StatusCode::NOT_FOUND
            && error_message(body).as_deref() == Some(REJECTED_KEY_MESSAGE))
}

fn is_queries_list(body: &str) -> bool {
    serde_json::from_str::<Value>(body)
        .is_ok_and(|value| value.get("results").is_some_and(Value::is_array))
}

fn error_message(body: &str) -> Option<String> {
    serde_json::from_str::<Value>(body)
        .ok()?
        .get("message")?
        .as_str()
        .map(str::to_owned)
}
