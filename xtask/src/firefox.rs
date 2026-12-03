#![allow(clippy::missing_errors_doc)]

use crate::git;
use anyhow::{Result, bail};
use std::path::Path;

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
