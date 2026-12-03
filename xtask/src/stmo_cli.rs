#![allow(clippy::missing_errors_doc)]

use anyhow::{Context, Result};
use std::fs;
use std::path::Path;

pub const UPSTREAM_REPO_URL: &str = "https://github.com/mozilla/stmo-cli.git";

pub fn package_version(repo_root: &Path) -> Result<String> {
    let cargo_toml =
        fs::read_to_string(repo_root.join("Cargo.toml")).context("failed to read Cargo.toml")?;
    cargo_toml
        .lines()
        .find_map(|line| line.strip_prefix("version = \"")?.strip_suffix('"'))
        .map(str::to_owned)
        .context("no version found in Cargo.toml")
}
