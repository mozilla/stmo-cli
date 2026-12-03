mod common;

use common::{commit_file, git, init_repo};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use xtask::skill_sync::{self, Commit, Outcome, SkillSync};

const SKILL_BODY: &str = "---\nname: stmo\n---\n\nstmo skill body\n";
const SOURCE_REL: &str = ".agents/skills/stmo/SKILL.md";
const MIRROR_RELS: [&str; 2] = [
    ".claude/skills/stmo/SKILL.md",
    ".agents/skills/stmo/SKILL.md",
];
const CARGO_TOML: &str = "[package]\nname = \"stmo-cli\"\nversion = \"0.16.0\"\n";

struct Fixture {
    root: TempDir,
    stmo_cli: PathBuf,
    firefox: PathBuf,
    unrelated_upstream: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();

        let stmo_cli = root.path().join("stmo-cli");
        init_repo(&stmo_cli);
        commit_file(&stmo_cli, "Cargo.toml", CARGO_TOML, "Initial");
        commit_file(&stmo_cli, SOURCE_REL, SKILL_BODY, "Add skill");

        let firefox = root.path().join("firefox");
        init_repo(&firefox);
        commit_file(&firefox, "README.md", "firefox\n", "Initial");

        let unrelated_upstream = root.path().join("upstream");
        init_repo(&unrelated_upstream);
        commit_file(&unrelated_upstream, "README.md", "elsewhere\n", "Unrelated");

        Self {
            root,
            stmo_cli,
            firefox,
            unrelated_upstream,
        }
    }

    fn sync_into(
        &self,
        checkout: &Path,
        upstream: &Path,
        bug: Option<&str>,
    ) -> anyhow::Result<Outcome> {
        skill_sync::sync(&SkillSync {
            repo_root: &self.stmo_cli,
            firefox_checkout: checkout,
            bug_number: bug,
            upstream_url: upstream.to_str().unwrap(),
        })
    }

    fn sync(&self, upstream: &Path, bug: Option<&str>) -> anyhow::Result<Outcome> {
        self.sync_into(&self.firefox, upstream, bug)
    }
}

fn committed(outcome: Outcome) -> Commit {
    match outcome {
        Outcome::Committed(commit) => commit,
        Outcome::UpToDate => panic!("expected a new commit"),
    }
}

#[test]
fn copies_skill_into_both_mirrors_and_commits_only_those_files() {
    let fixture = Fixture::new();
    fs::write(fixture.firefox.join("README.md"), "edited\n").unwrap();

    let commit = committed(
        fixture
            .sync(&fixture.unrelated_upstream, Some("1900000001"))
            .unwrap(),
    );

    assert_eq!(
        commit.subject,
        "Bug 1900000001 - Update stmo skill to match stmo-cli 0.16.0"
    );
    for rel in MIRROR_RELS {
        assert_eq!(
            fs::read_to_string(fixture.firefox.join(rel)).unwrap(),
            SKILL_BODY
        );
    }
    assert_eq!(
        git(
            &fixture.firefox,
            &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"]
        ),
        format!("{}\n{}", MIRROR_RELS[1], MIRROR_RELS[0])
    );
    assert_eq!(
        git(&fixture.firefox, &["status", "--porcelain"]),
        "M README.md"
    );
}

#[test]
fn second_run_is_a_no_op() {
    let fixture = Fixture::new();
    committed(fixture.sync(&fixture.unrelated_upstream, None).unwrap());

    let outcome = fixture.sync(&fixture.unrelated_upstream, None).unwrap();

    assert!(matches!(outcome, Outcome::UpToDate));
    assert_eq!(git(&fixture.firefox, &["rev-list", "--count", "HEAD"]), "2");
}

#[test]
fn subject_has_no_bug_prefix_without_bug_number() {
    let fixture = Fixture::new();

    let commit = committed(fixture.sync(&fixture.unrelated_upstream, None).unwrap());

    assert_eq!(commit.subject, "Update stmo skill to match stmo-cli 0.16.0");
    assert_eq!(
        git(&fixture.firefox, &["log", "-1", "--format=%s"]),
        commit.subject
    );
}

#[test]
fn test_plan_links_source_when_commit_is_on_upstream_main() {
    let fixture = Fixture::new();
    let stmo_sha = git(&fixture.stmo_cli, &["rev-parse", "HEAD"]);

    let commit = committed(fixture.sync(&fixture.stmo_cli, None).unwrap());

    let expected_link = format!("https://github.com/mozilla/stmo-cli/blob/{stmo_sha}/{SOURCE_REL}");
    assert_eq!(commit.permalink.as_deref(), Some(expected_link.as_str()));
    assert!(commit.test_plan.contains(&expected_link));
}

#[test]
fn test_plan_omits_source_when_commit_is_not_on_upstream_main() {
    let fixture = Fixture::new();

    let commit = committed(fixture.sync(&fixture.unrelated_upstream, None).unwrap());

    assert!(commit.permalink.is_none());
    assert!(!commit.test_plan.contains("blob/"));
}

#[test]
fn accepts_worktree_checkout_with_git_file() {
    let fixture = Fixture::new();
    let worktree = fixture.root.path().join("firefox-worktree");
    git(
        &fixture.firefox,
        &["worktree", "add", "--detach", worktree.to_str().unwrap()],
    );
    assert!(worktree.join(".git").is_file());

    let commit = committed(
        fixture
            .sync_into(&worktree, &fixture.unrelated_upstream, None)
            .unwrap(),
    );

    assert_eq!(
        git(&worktree, &["log", "-1", "--format=%s"]),
        commit.subject
    );
}

#[test]
fn fails_without_git_checkout() {
    let fixture = Fixture::new();
    let plain = TempDir::new().unwrap();

    let error = fixture
        .sync_into(plain.path(), &fixture.unrelated_upstream, None)
        .err()
        .expect("directory without .git must be rejected");

    assert!(
        error
            .to_string()
            .contains("does not look like a git checkout")
    );
}
