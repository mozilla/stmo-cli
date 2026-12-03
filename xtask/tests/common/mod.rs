#![allow(dead_code)]
#![allow(clippy::missing_panics_doc)]

use std::fs;
use std::path::Path;
use xtask::git;

pub fn git(dir: &Path, args: &[&str]) -> String {
    git::output(dir, args).unwrap()
}

pub fn init_repo(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "--quiet", "--initial-branch=main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.invalid"]);
    git(dir, &["config", "commit.gpgsign", "false"]);
}

pub fn commit_file(dir: &Path, rel: &str, contents: &str, message: &str) {
    let path = dir.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
    git(dir, &["add", "--", rel]);
    git(dir, &["commit", "--quiet", "-m", message]);
}
