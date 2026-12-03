mod common;

use common::{commit_file, git, init_repo};
use std::fs;
use tempfile::TempDir;
use xtask::firefox;

#[test]
fn commit_paths_commits_only_named_files() {
    let root = TempDir::new().unwrap();
    let checkout = root.path().join("firefox");
    init_repo(&checkout);
    commit_file(&checkout, "a.txt", "a\n", "Initial");
    commit_file(&checkout, "b.txt", "b\n", "Add b");
    fs::write(checkout.join("a.txt"), "a changed\n").unwrap();
    fs::write(checkout.join("b.txt"), "b changed\n").unwrap();

    let sha = firefox::commit_paths(&checkout, &["a.txt"], "Bug 1 - Change a.").unwrap();

    assert_eq!(
        git(&checkout, &["log", "-1", "--format=%s"]),
        "Bug 1 - Change a."
    );
    assert_eq!(
        git(
            &checkout,
            &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"]
        ),
        "a.txt"
    );
    assert_eq!(git(&checkout, &["rev-parse", "--short", "HEAD"]), sha);
    assert_eq!(git(&checkout, &["status", "--porcelain"]), "M b.txt");
}

#[test]
fn ensure_file_unchanged_rejects_dirty_file() {
    let root = TempDir::new().unwrap();
    let checkout = root.path().join("firefox");
    init_repo(&checkout);
    commit_file(&checkout, "a.txt", "a\n", "Initial");
    fs::write(checkout.join("a.txt"), "a changed\n").unwrap();

    let error = firefox::ensure_file_unchanged(&checkout, "a.txt")
        .expect_err("dirty file must be rejected");
    assert!(error.to_string().contains("uncommitted changes"));

    fs::write(checkout.join("a.txt"), "a\n").unwrap();
    assert!(firefox::ensure_file_unchanged(&checkout, "a.txt").is_ok());
}

#[test]
fn ensure_checkout_rejects_directory_without_git() {
    let root = TempDir::new().unwrap();

    let error =
        firefox::ensure_checkout(root.path()).expect_err("directory without .git must be rejected");
    assert!(
        error
            .to_string()
            .contains("does not look like a git checkout")
    );
}
