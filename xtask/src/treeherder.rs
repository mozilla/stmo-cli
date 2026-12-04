#![allow(clippy::missing_errors_doc)]

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

const JOB_FILTER: &str = "stmo-cli";
const EXPECTED_JOBS: [&str; 6] = [
    "toolchain-linux64-stmo-cli",
    "toolchain-linux64-aarch64-stmo-cli",
    "toolchain-macosx64-stmo-cli",
    "toolchain-macosx64-aarch64-stmo-cli",
    "toolchain-win64-stmo-cli",
    "toolchain-win64-aarch64-stmo-cli",
];
const COMPLETED: &str = "completed";
const SUCCESS: &str = "success";

#[derive(Deserialize)]
struct Report {
    jobs: Vec<JobEntry>,
}

#[derive(Deserialize)]
struct JobEntry {
    job: Job,
}

#[derive(Deserialize)]
struct Job {
    #[serde(rename = "job_type_name")]
    name: String,
    state: String,
    result: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Status {
    Pending(String),
    Green,
    Red(Vec<String>),
}

pub fn wait_until_green(
    treeherder_cli: &Path,
    try_url: &str,
    poll: Duration,
    timeout: Duration,
) -> Result<()> {
    let started = Instant::now();
    loop {
        match observe(treeherder_cli, try_url)? {
            Status::Green => return Ok(()),
            Status::Red(names) => bail!("try push has failed jobs: {}", names.join(", ")),
            Status::Pending(progress) => {
                if started.elapsed() >= timeout {
                    bail!("try push still not green after {timeout:?}: {progress}");
                }
                eprintln!("try push not green yet ({progress}); checking again in {poll:?}");
                thread::sleep(poll);
            }
        }
    }
}

fn observe(treeherder_cli: &Path, try_url: &str) -> Result<Status> {
    let output = Command::new(treeherder_cli)
        .args([
            try_url,
            "--filter",
            JOB_FILTER,
            "--match-filter",
            "all",
            "--json",
        ])
        .output()
        .with_context(|| format!("failed to run {}", treeherder_cli.display()))?;
    let Ok(report) = serde_json::from_slice::<Report>(&output.stdout) else {
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return Ok(Status::Pending(format!("no report yet: {}", text.trim())));
    };
    Ok(judge(&report.jobs))
}

fn judge(entries: &[JobEntry]) -> Status {
    let failed: Vec<String> = entries
        .iter()
        .map(|entry| &entry.job)
        .filter(|job| job.state == COMPLETED && job.result != SUCCESS)
        .map(|job| job.name.clone())
        .collect();
    if !failed.is_empty() {
        return Status::Red(failed);
    }

    let completed = entries
        .iter()
        .filter(|entry| entry.job.state == COMPLETED)
        .count();
    if completed < entries.len() {
        return Status::Pending(format!(
            "{completed} of {} matched jobs completed",
            entries.len()
        ));
    }

    let all_expected_present = EXPECTED_JOBS
        .iter()
        .all(|expected| entries.iter().any(|entry| entry.job.name == *expected));
    if all_expected_present {
        Status::Green
    } else {
        Status::Pending("expected toolchain jobs not created yet".to_owned())
    }
}
