use anyhow::Result;
use chrono::Local;
use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use xtask::skill_sync::{self, Outcome, SkillSync};
use xtask::toolchain_sync::{self, TOOLCHAINS_REL, ToolchainSync};
use xtask::{changelog, release, stmo_cli};

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print the CHANGELOG.md section for a released version
    ExtractChangelog { version: String },
    /// Bump Cargo.toml, date the CHANGELOG Unreleased section, run the gate, and commit
    PrepareRelease { version: String },
    /// Push the release branch and open a draft PR against mozilla/stmo-cli main
    CutRelease { version: String },
    /// Copy the canonical stmo skill into a Firefox checkout and commit it
    SyncFirefoxSkill {
        firefox_checkout: PathBuf,
        bug_number: Option<String>,
    },
    /// Pin the published stmo-cli release in a Firefox checkout, filing its Bugzilla bug
    SyncFirefoxToolchain { firefox_checkout: PathBuf },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let repo_root = std::env::current_dir()?;
    match cli.command {
        Command::ExtractChangelog { version } => {
            let changelog = std::fs::read_to_string("CHANGELOG.md")?;
            let section = changelog::extract_changelog_section(&changelog, &version)?;
            print!("{section}");
        }
        Command::PrepareRelease { version } => {
            let today = Local::now().format("%Y-%m-%d").to_string();
            release::prepare_release(&repo_root, &version, &today)?;
        }
        Command::CutRelease { version } => {
            release::cut_release(&repo_root, &version)?;
        }
        Command::SyncFirefoxSkill {
            firefox_checkout,
            bug_number,
        } => {
            let outcome = skill_sync::sync(&SkillSync {
                repo_root: &repo_root,
                firefox_checkout: &firefox_checkout,
                bug_number: bug_number.as_deref(),
                upstream_url: stmo_cli::UPSTREAM_REPO_URL,
            })?;
            print_skill_outcome(&firefox_checkout, outcome);
        }
        Command::SyncFirefoxToolchain { firefox_checkout } => {
            let versions_url =
                env_override("STMO_CLI_VERSIONS_URL", toolchain_sync::CRATES_VERSIONS_URL);
            let bugzilla_url =
                env_override("STMO_BUGZILLA_API_URL", toolchain_sync::BUGZILLA_REST_URL);
            let api_key = std::env::var("BUGZILLA_API_KEY").ok();
            let mach = firefox_checkout.join("mach");
            let outcome = toolchain_sync::sync(&ToolchainSync {
                repo_root: &repo_root,
                firefox_checkout: &firefox_checkout,
                mach: &mach,
                treeherder_cli: Path::new("treeherder-cli"),
                moz_phab: Path::new("moz-phab"),
                poll_interval: toolchain_sync::POLL_INTERVAL,
                watch_timeout: toolchain_sync::WATCH_TIMEOUT,
                versions_url: &versions_url,
                bugzilla_url: &bugzilla_url,
                api_key: api_key.as_deref(),
            })
            .await?;
            print_toolchain_outcome(&firefox_checkout, outcome);
        }
    }
    Ok(())
}

fn env_override(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default.to_owned())
}

fn print_skill_outcome(checkout: &Path, outcome: Outcome) {
    let Outcome::Committed(commit) = outcome else {
        println!("SKILL.md is already up to date in {}", checkout.display());
        return;
    };
    if commit.permalink.is_none() {
        eprintln!(
            "warning: {} is not on mozilla/stmo-cli main yet, so the test plan has no source permalink. Merge to main first, then re-run to get one.",
            commit.sha
        );
    }
    println!(
        "\nCommitted {} in {}:\n  {}\n\nNext step (not run automatically):\n  moz-phab submit --no-wip --single {} --test-plan \"{}\"\n\nThen set the \"testing-exception-unchanged\" Testing Policy project tag on the\nrevision via the Phabricator web UI (docs-only change, no behavior change).",
        commit.sha,
        checkout.display(),
        commit.subject,
        commit.sha,
        commit.test_plan
    );
}

fn print_toolchain_outcome(checkout: &Path, outcome: toolchain_sync::Outcome) {
    match outcome {
        toolchain_sync::Outcome::AlreadyPinned(version) => println!(
            "{TOOLCHAINS_REL} already pins stmo-cli {version} in {}",
            checkout.display()
        ),
        toolchain_sync::Outcome::Submitted(commit) => println!(
            "\nFiled Bug {bug}: https://bugzilla.mozilla.org/show_bug.cgi?id={bug}\nCommitted {sha} in {dir}:\n  {subject}\nTry push went green: {try_url}\nSubmitted to Phabricator. Set reviewers and the Testing Policy tag in the web UI.",
            bug = commit.bug_id,
            sha = commit.sha,
            dir = checkout.display(),
            subject = commit.subject,
            try_url = commit.try_url,
        ),
    }
}
