#![allow(clippy::missing_errors_doc)]

use crate::git;
use anyhow::{Context, Result, bail};
use std::path::Path;
use std::process::Command;

const TREEHERDER_JOBS_PREFIX: &str = "https://treeherder.mozilla.org/jobs?";
const REVIEWER: &str = "#ai4dev-reviewers";

pub fn ensure_checkout(checkout: &Path) -> Result<()> {
    if !checkout.join(".git").exists() {
        bail!(
            "{} does not look like a git checkout (no .git)",
            checkout.display()
        );
    }
    Ok(())
}

pub fn ensure_file_unchanged(checkout: &Path, rel: &str) -> Result<()> {
    if !git::succeeds(checkout, &["diff", "--quiet", "HEAD", "--", rel]) {
        bail!(
            "{rel} has uncommitted changes in {}; commit or stash them first",
            checkout.display()
        );
    }
    Ok(())
}

pub fn commit_paths(checkout: &Path, rels: &[&str], subject: &str) -> Result<String> {
    let mut add_args = vec!["add", "--"];
    add_args.extend_from_slice(rels);
    git::run(checkout, &add_args)?;

    let mut commit_args = vec!["commit", "--quiet", "-m", subject, "--"];
    commit_args.extend_from_slice(rels);
    git::run(checkout, &commit_args)?;

    git::output(checkout, &["rev-parse", "--short", "HEAD"])
}

pub fn push_to_try(checkout: &Path, mach: &Path, query: &str) -> Result<String> {
    let output = Command::new(mach)
        .current_dir(checkout)
        .args(["--no-interactive", "try", "fuzzy", "-e", "-q", query])
        .output()
        .with_context(|| format!("failed to run {}", mach.display()))?;
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if !output.status.success() {
        bail!("mach try exited with {}:\n{log}", output.status);
    }
    treeherder_url(&log).context("mach try printed no Treeherder URL")
}

pub fn submit_revision(checkout: &Path, moz_phab: &Path, sha: &str, test_plan: &str) -> Result<()> {
    let status = Command::new(moz_phab)
        .current_dir(checkout)
        .args([
            "submit",
            "--no-wip",
            "--yes",
            "--reviewer",
            REVIEWER,
            "--single",
            sha,
            "--test-plan",
            test_plan,
        ])
        .status()
        .with_context(|| format!("failed to run {}", moz_phab.display()))?;
    if !status.success() {
        bail!("moz-phab submit exited with {status}");
    }
    Ok(())
}

fn treeherder_url(log: &str) -> Option<String> {
    log.split_whitespace()
        .find(|word| word.starts_with(TREEHERDER_JOBS_PREFIX))
        .map(str::to_owned)
}
