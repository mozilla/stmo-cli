#![allow(clippy::missing_errors_doc)]

use crate::{firefox, stmo_cli, treeherder};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::fmt::Write;
use std::fs;
use std::path::Path;
use std::time::Duration;

pub const CRATES_VERSIONS_URL: &str = "https://crates.io/api/v1/crates/stmo-cli/versions";
pub const BUGZILLA_REST_URL: &str = "https://bugzilla.mozilla.org/rest";
const USER_AGENT: &str = "stmo-cli-release-script";
pub const TOOLCHAINS_REL: &str = "taskcluster/kinds/fetch/toolchains.yml";
const BLOCK_HEADER: &str = "stmo-cli:\n";
const FIELDS: [&str; 4] = ["description", "url", "sha256", "size"];
const BUGZILLA_PRODUCT: &str = "Firefox Build System";
const BUGZILLA_COMPONENT: &str = "Toolchains";
pub const TRY_QUERY: &str = "stmo-cli";
pub const POLL_INTERVAL: Duration = Duration::from_secs(60);
pub const WATCH_TIMEOUT: Duration = Duration::from_hours(3);

pub struct ToolchainSync<'a> {
    pub repo_root: &'a Path,
    pub firefox_checkout: &'a Path,
    pub mach: &'a Path,
    pub treeherder_cli: &'a Path,
    pub moz_phab: &'a Path,
    pub poll_interval: Duration,
    pub watch_timeout: Duration,
    pub versions_url: &'a str,
    pub bugzilla_url: &'a str,
    pub api_key: Option<&'a str>,
}

pub enum Outcome {
    AlreadyPinned(String),
    Submitted(Commit),
}

pub struct Commit {
    pub bug_id: u64,
    pub sha: String,
    pub subject: String,
    pub try_url: String,
    pub test_plan: String,
}

#[derive(Deserialize)]
struct VersionsResponse {
    versions: Vec<CrateVersion>,
}

#[derive(Deserialize)]
struct CrateVersion {
    num: String,
    checksum: String,
    crate_size: u64,
}

#[derive(Deserialize)]
struct CreatedBug {
    id: u64,
}

struct Release {
    checksum: String,
    size: u64,
}

pub async fn sync(config: &ToolchainSync<'_>) -> Result<Outcome> {
    let version = stmo_cli::package_version(config.repo_root)?;
    firefox::ensure_checkout(config.firefox_checkout)?;
    let toolchains = config.firefox_checkout.join(TOOLCHAINS_REL);
    if !toolchains.is_file() {
        bail!("{} not found", toolchains.display());
    }
    firefox::ensure_file_unchanged(config.firefox_checkout, TOOLCHAINS_REL)?;

    let client = reqwest::Client::builder().user_agent(USER_AGENT).build()?;
    let release = fetch_release(&client, config.versions_url, &version).await?;
    let text = fs::read_to_string(&toolchains)?;
    let updated = rewrite_stmo_cli_block(&text, &version, &release)?;
    if updated == text {
        return Ok(Outcome::AlreadyPinned(version));
    }

    let api_key = config
        .api_key
        .filter(|key| !key.is_empty())
        .context("BUGZILLA_API_KEY is not set; it is needed to file the toolchain bug")?;
    let bug_id = create_bug(&client, config.bugzilla_url, api_key, &version).await?;
    fs::write(&toolchains, updated)?;

    let subject = format!("Bug {bug_id} - Update stmo-cli toolchain to {version}.");
    let sha = firefox::commit_paths(config.firefox_checkout, &[TOOLCHAINS_REL], &subject)?;
    try_and_submit(config, &version, bug_id, sha, subject).map(Outcome::Submitted)
}

fn try_and_submit(
    config: &ToolchainSync<'_>,
    version: &str,
    bug_id: u64,
    sha: String,
    subject: String,
) -> Result<Commit> {
    let try_url = firefox::push_to_try(config.firefox_checkout, config.mach, TRY_QUERY)
        .with_context(|| {
            format!("try push of {sha} failed; Bug {bug_id} is filed and {sha} is committed")
        })?;
    treeherder::wait_until_green(
        config.treeherder_cli,
        &try_url,
        config.poll_interval,
        config.watch_timeout,
    )
    .with_context(|| {
        format!(
            "try push {try_url} did not go green; Bug {bug_id} is filed and {sha} is committed but not submitted"
        )
    })?;
    let plan = test_plan(version, &try_url);
    firefox::submit_revision(config.firefox_checkout, config.moz_phab, &sha, &plan).with_context(
        || {
            format!(
                "moz-phab submit of {sha} failed; Bug {bug_id} is filed and {sha} is committed but not submitted"
            )
        },
    )?;
    Ok(Commit {
        bug_id,
        sha,
        subject,
        try_url,
        test_plan: plan,
    })
}

async fn fetch_release(
    client: &reqwest::Client,
    versions_url: &str,
    version: &str,
) -> Result<Release> {
    let response: VersionsResponse = client
        .get(versions_url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let matches: Vec<&CrateVersion> = response
        .versions
        .iter()
        .filter(|entry| entry.num == version)
        .collect();
    let [entry] = matches.as_slice() else {
        bail!("stmo-cli {version} not found at {versions_url}");
    };
    if !is_sha256_hex(&entry.checksum) {
        bail!(
            "malformed checksum for stmo-cli {version}: {}",
            entry.checksum
        );
    }
    Ok(Release {
        checksum: entry.checksum.clone(),
        size: entry.crate_size,
    })
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn rewrite_stmo_cli_block(text: &str, version: &str, release: &Release) -> Result<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let start = lines
        .iter()
        .position(|line| *line == BLOCK_HEADER)
        .context("no stmo-cli block in toolchains file")?;
    let end = lines[start + 1..]
        .iter()
        .position(|line| !line.starts_with(char::is_whitespace))
        .map_or(lines.len(), |offset| start + 1 + offset);

    let mut rewritten = String::with_capacity(text.len());
    let mut replaced = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        match field_in_block(line, index > start && index < end) {
            Some((indent, key)) => {
                writeln!(
                    rewritten,
                    "{indent}{key}: {}",
                    field_value(key, version, release)
                )?;
                replaced.push(key);
            }
            None => rewritten.push_str(line),
        }
    }

    let mut expected = FIELDS;
    expected.sort_unstable();
    replaced.sort_unstable();
    if replaced != expected {
        bail!("stmo-cli block has fields {replaced:?}, expected {expected:?}");
    }
    Ok(rewritten)
}

fn field_in_block(line: &str, inside_block: bool) -> Option<(&str, &'static str)> {
    if !inside_block {
        return None;
    }
    let content = line.trim_start();
    let indent = &line[..line.len() - content.len()];
    if indent.is_empty() {
        return None;
    }
    let key = FIELDS.into_iter().find(|key| {
        content
            .strip_prefix(key)
            .is_some_and(|rest| rest.starts_with(": "))
    })?;
    Some((indent, key))
}

fn field_value(key: &str, version: &str, release: &Release) -> String {
    match key {
        "description" => format!("stmo-cli {version} source code"),
        "url" => format!("https://crates.io/api/v1/crates/stmo-cli/{version}/download"),
        "sha256" => release.checksum.clone(),
        _ => release.size.to_string(),
    }
}

async fn create_bug(
    client: &reqwest::Client,
    bugzilla_url: &str,
    api_key: &str,
    version: &str,
) -> Result<u64> {
    let body = serde_json::json!({
        "product": BUGZILLA_PRODUCT,
        "component": BUGZILLA_COMPONENT,
        "summary": format!("Update stmo-cli toolchain to {version}"),
        "description": format!(
            "Update the stmo-cli pin in {TOOLCHAINS_REL} to stmo-cli {version}, published on crates.io."
        ),
        "version": "unspecified",
        "type": "task",
    });
    let created: CreatedBug = client
        .post(format!("{bugzilla_url}/bug"))
        .header("X-BUGZILLA-API-KEY", api_key)
        .json(&body)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(created.id)
}

fn test_plan(version: &str, try_url: &str) -> String {
    format!(
        "Bumped stmo-cli toolchain pin to {version}; url, sha256 and size come from the crates.io versions API. Try push for the stmo-cli toolchain tasks: {try_url}"
    )
}
