use anyhow::Result;
use chrono::Local;
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use xtask::skill_sync::{self, Outcome, SkillSync};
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
}

fn main() -> Result<()> {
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
    }
    Ok(())
}

fn print_skill_outcome(checkout: &std::path::Path, outcome: Outcome) {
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
