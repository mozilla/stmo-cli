#![allow(clippy::missing_errors_doc)]

use crate::{firefox, git, stmo_cli};
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::Path;

const SOURCE_REL: &str = ".agents/skills/stmo/SKILL.md";
// Firefox mirrors the skill under both paths and its agent-skills-sync linter requires them to
// stay byte-identical, so every destination is written and committed together.
const MIRROR_RELS: [&str; 2] = [
    ".claude/skills/stmo/SKILL.md",
    ".agents/skills/stmo/SKILL.md",
];

pub struct SkillSync<'a> {
    pub repo_root: &'a Path,
    pub firefox_checkout: &'a Path,
    pub bug_number: Option<&'a str>,
    pub upstream_url: &'a str,
}

pub enum Outcome {
    UpToDate,
    Committed(Commit),
}

pub struct Commit {
    pub sha: String,
    pub subject: String,
    pub test_plan: String,
    pub permalink: Option<String>,
}

pub fn sync(config: &SkillSync) -> Result<Outcome> {
    let source = config.repo_root.join(SOURCE_REL);
    if !source.is_file() {
        bail!("canonical skill not found at {}", source.display());
    }
    firefox::ensure_checkout(config.firefox_checkout)?;

    let skill = fs::read(&source).context("failed to read canonical skill")?;
    let stale = MIRROR_RELS
        .iter()
        .any(|rel| !matches!(fs::read(config.firefox_checkout.join(rel)), Ok(existing) if existing == skill));
    if !stale {
        return Ok(Outcome::UpToDate);
    }
    write_mirrors(config.firefox_checkout, &skill)?;

    let version = stmo_cli::package_version(config.repo_root)?;
    let repo_sha = git::output(config.repo_root, &["rev-parse", "HEAD"])?;
    let permalink = is_on_upstream_main(config, &repo_sha)
        .then(|| format!("https://github.com/mozilla/stmo-cli/blob/{repo_sha}/{SOURCE_REL}"));

    let subject = commit_subject(&version, config.bug_number);
    let sha = firefox::commit_paths(config.firefox_checkout, &MIRROR_RELS, &subject)?;
    Ok(Outcome::Committed(Commit {
        sha,
        subject,
        test_plan: test_plan(&version, permalink.as_deref()),
        permalink,
    }))
}

fn write_mirrors(checkout: &Path, skill: &[u8]) -> Result<()> {
    for rel in MIRROR_RELS {
        let dest = checkout.join(rel);
        let parent = dest
            .parent()
            .context("mirror path has no parent directory")?;
        fs::create_dir_all(parent)?;
        fs::write(&dest, skill)?;
    }
    Ok(())
}

// The test plan links to the source only once the commit is an ancestor of mozilla/stmo-cli main.
// GitHub's API reports fork-only commits as present, so ancestry is checked with a real fetch.
fn is_on_upstream_main(config: &SkillSync, repo_sha: &str) -> bool {
    git::succeeds(
        config.repo_root,
        &["fetch", "--quiet", config.upstream_url, "main"],
    ) && git::succeeds(
        config.repo_root,
        &["merge-base", "--is-ancestor", repo_sha, "FETCH_HEAD"],
    )
}

fn commit_subject(version: &str, bug_number: Option<&str>) -> String {
    let subject = format!("Update stmo skill to match stmo-cli {version}");
    match bug_number {
        Some(bug) => format!("Bug {bug} - {subject}"),
        None => subject,
    }
}

fn test_plan(version: &str, permalink: Option<&str>) -> String {
    let [claude_mirror, agents_mirror] = MIRROR_RELS;
    let base = format!(
        "Docs-only change: synced {claude_mirror} and {agents_mirror} from stmo-cli {version}"
    );
    match permalink {
        Some(link) => format!("{base} ([SKILL.md]({link}))."),
        None => format!("{base}."),
    }
}
