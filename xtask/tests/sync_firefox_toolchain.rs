mod common;

use common::{commit_file, git, init_repo};
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;
use tempfile::TempDir;
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use xtask::toolchain_sync::{self, Outcome, ToolchainSync};

const API_KEY: &str = "test-key";
const BUG_ID: u64 = 1_900_000_003;
const MACH_TRY_URL: &str = "https://treeherder.mozilla.org/jobs?repo=try&revision=0123abcd";

const CARGO_TOML: &str = "[package]\nname = \"stmo-cli\"\nversion = \"0.16.0\"\n";

const VERSIONS_JSON: &str = r#"{"versions":[
  {"num":"0.12.0","checksum":"fa6b363ab846d1f637eb158fe90386378d1e5aa7c509e034c4e108963155bb86","crate_size":110603},
  {"num":"0.16.0","checksum":"883c05de09f79f50f2da4ebe984e45ba6c62c958fa2e14e2c29658cc36515553","crate_size":121157}
]}"#;

const TOOLCHAIN_JOBS: [&str; 6] = [
    "toolchain-linux64-stmo-cli",
    "toolchain-linux64-aarch64-stmo-cli",
    "toolchain-macosx64-stmo-cli",
    "toolchain-macosx64-aarch64-stmo-cli",
    "toolchain-win64-stmo-cli",
    "toolchain-win64-aarch64-stmo-cli",
];

const OLD_TOOLCHAINS: &str = "\
socorro-cli:
    description: socorro-cli 0.6.0 source code
    fetch:
        type: static-url
        url: https://crates.io/api/v1/crates/socorro-cli/0.6.0/download
        sha256: 44536ae58eb5a3c612becd0859f1e83ed0d0c4345f429e0380aed17995aecaf4
        size: 72287
        artifact-name: socorro-cli.tar.zst
        strip-components: 1
        add-prefix: socorro-cli/

stmo-cli:
    description: stmo-cli 0.12.0 source code
    fetch:
        type: static-url
        url: https://crates.io/api/v1/crates/stmo-cli/0.12.0/download
        sha256: fa6b363ab846d1f637eb158fe90386378d1e5aa7c509e034c4e108963155bb86
        size: 110603
        artifact-name: stmo-cli.tar.zst
        strip-components: 1
        add-prefix: stmo-cli/

treeherder-cli:
    description: treeherder-cli 0.4.0 source code
    fetch:
        type: static-url
        url: https://crates.io/api/v1/crates/treeherder-cli/0.4.0/download
        sha256: a3ed8a3e16a0106b08910c55808f325a7e570baee50da9c7fd8d17bebae932c1
        size: 1
";

const NEW_TOOLCHAINS: &str = "\
socorro-cli:
    description: socorro-cli 0.6.0 source code
    fetch:
        type: static-url
        url: https://crates.io/api/v1/crates/socorro-cli/0.6.0/download
        sha256: 44536ae58eb5a3c612becd0859f1e83ed0d0c4345f429e0380aed17995aecaf4
        size: 72287
        artifact-name: socorro-cli.tar.zst
        strip-components: 1
        add-prefix: socorro-cli/

stmo-cli:
    description: stmo-cli 0.16.0 source code
    fetch:
        type: static-url
        url: https://crates.io/api/v1/crates/stmo-cli/0.16.0/download
        sha256: 883c05de09f79f50f2da4ebe984e45ba6c62c958fa2e14e2c29658cc36515553
        size: 121157
        artifact-name: stmo-cli.tar.zst
        strip-components: 1
        add-prefix: stmo-cli/

treeherder-cli:
    description: treeherder-cli 0.4.0 source code
    fetch:
        type: static-url
        url: https://crates.io/api/v1/crates/treeherder-cli/0.4.0/download
        sha256: a3ed8a3e16a0106b08910c55808f325a7e570baee50da9c7fd8d17bebae932c1
        size: 1
";

fn write_mach(mach: &Path, args_log: &Path, head_log: &Path, exit_code: i32, output: &str) {
    let script = format!(
        "#!/bin/sh\necho \"$@\" > '{}'\nenv -u GIT_DIR -u GIT_INDEX_FILE -u GIT_WORK_TREE git rev-parse HEAD > '{}'\nprintf '%s\\n' '{output}'\nexit {exit_code}\n",
        args_log.display(),
        head_log.display(),
    );
    write_executable(mach, &script);
}

fn write_treeherder(cli: &Path, calls: &Path, marker: &Path, first: &Path, later: &Path) {
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> '{}'\nif [ -e '{}' ]; then cat '{}'; else touch '{}'; cat '{}'; fi\n",
        calls.display(),
        marker.display(),
        later.display(),
        marker.display(),
        first.display(),
    );
    write_executable(cli, &script);
}

fn write_moz_phab(moz_phab: &Path, args_log: &Path, exit_code: i32) {
    let script = format!(
        "#!/bin/sh\necho \"$@\" > '{}'\nexit {exit_code}\n",
        args_log.display()
    );
    write_executable(moz_phab, &script);
}

fn write_executable(path: &Path, script: &str) {
    fs::write(path, script).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn job(name: &str, state: &str, result: &str) -> Value {
    json!({"job": {"job_type_name": name, "state": state, "result": result}})
}

fn report(entries: &[Value]) -> String {
    json!({"matched_jobs": entries.len(), "jobs": entries}).to_string()
}

fn green_entries() -> Vec<Value> {
    TOOLCHAIN_JOBS
        .iter()
        .map(|name| job(name, "completed", "success"))
        .chain([job("fetch-stmo-cli", "completed", "success")])
        .collect()
}

fn green_report() -> String {
    report(&green_entries())
}

fn red_report() -> String {
    let mut entries = green_entries();
    entries[0] = job(TOOLCHAIN_JOBS[0], "completed", "testfailed");
    report(&entries)
}

fn read_lines(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

struct Fixture {
    root: TempDir,
    stmo_cli: PathBuf,
    firefox: PathBuf,
    mach: PathBuf,
    mach_args: PathBuf,
    mach_head: PathBuf,
    treeherder: PathBuf,
    treeherder_calls: PathBuf,
    moz_phab: PathBuf,
    moz_phab_args: PathBuf,
    watch_timeout: Duration,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();

        let stmo_cli = root.path().join("stmo-cli");
        init_repo(&stmo_cli);
        commit_file(&stmo_cli, "Cargo.toml", CARGO_TOML, "Initial");

        let firefox = root.path().join("firefox");
        init_repo(&firefox);
        commit_file(
            &firefox,
            toolchain_sync::TOOLCHAINS_REL,
            OLD_TOOLCHAINS,
            "Initial",
        );

        let mach = root.path().join("mach");
        let mach_args = root.path().join("mach-args");
        let mach_head = root.path().join("mach-head");
        write_mach(
            &mach,
            &mach_args,
            &mach_head,
            0,
            &format!("View push in Treeherder:\n {MACH_TRY_URL}"),
        );

        let fixture = Self {
            treeherder: root.path().join("treeherder-cli"),
            treeherder_calls: root.path().join("treeherder-calls"),
            moz_phab: root.path().join("moz-phab"),
            moz_phab_args: root.path().join("moz-phab-args"),
            root,
            stmo_cli,
            firefox,
            mach,
            mach_args,
            mach_head,
            watch_timeout: Duration::from_secs(30),
        };
        fixture.install_treeherder(&green_report(), &green_report());
        fixture.install_moz_phab(0);
        fixture
    }

    fn toolchains(&self) -> PathBuf {
        self.firefox.join(toolchain_sync::TOOLCHAINS_REL)
    }

    fn install_mach(&self, exit_code: i32, output: &str) {
        write_mach(
            &self.mach,
            &self.mach_args,
            &self.mach_head,
            exit_code,
            output,
        );
    }

    fn install_treeherder(&self, first: &str, later: &str) {
        let first_path = self.root.path().join("treeherder-first");
        let later_path = self.root.path().join("treeherder-later");
        let marker = self.root.path().join("treeherder-polled");
        fs::write(&first_path, first).unwrap();
        fs::write(&later_path, later).unwrap();
        let _ = fs::remove_file(&marker);
        let _ = fs::remove_file(&self.treeherder_calls);
        write_treeherder(
            &self.treeherder,
            &self.treeherder_calls,
            &marker,
            &first_path,
            &later_path,
        );
    }

    fn install_moz_phab(&self, exit_code: i32) {
        write_moz_phab(&self.moz_phab, &self.moz_phab_args, exit_code);
    }

    async fn sync(&self, server: &MockServer, api_key: Option<&str>) -> anyhow::Result<Outcome> {
        self.sync_with(
            &format!("{}/versions", server.uri()),
            &format!("{}/rest", server.uri()),
            api_key,
        )
        .await
    }

    async fn sync_with(
        &self,
        versions_url: &str,
        bugzilla_url: &str,
        api_key: Option<&str>,
    ) -> anyhow::Result<Outcome> {
        let config = ToolchainSync {
            repo_root: &self.stmo_cli,
            firefox_checkout: &self.firefox,
            mach: &self.mach,
            treeherder_cli: &self.treeherder,
            moz_phab: &self.moz_phab,
            poll_interval: Duration::ZERO,
            watch_timeout: self.watch_timeout,
            versions_url,
            bugzilla_url,
            api_key,
        };
        toolchain_sync::sync(&config).await
    }
}

async fn mount_versions(server: &MockServer, body: &str) {
    Mock::given(method("GET"))
        .and(path("/versions"))
        .respond_with(ResponseTemplate::new(200).set_body_string(body))
        .mount(server)
        .await;
}

fn bug_creation_mock(response: ResponseTemplate) -> Mock {
    Mock::given(method("POST"))
        .and(path("/rest/bug"))
        .and(header("X-BUGZILLA-API-KEY", API_KEY))
        .and(body_partial_json(json!({
            "product": "Firefox Build System",
            "component": "Toolchains",
            "summary": "Update stmo-cli toolchain to 0.16.0",
            "version": "unspecified",
            "type": "task"
        })))
        .respond_with(response)
}

fn bug_created_response() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({ "id": BUG_ID }))
}

fn truncated_versions_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let _ = stream.read(&mut request);
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n{\"versions\":[")
            .unwrap();
    });
    format!("http://{address}/versions")
}

#[tokio::test]
async fn files_bug_rewrites_block_submits_when_green_and_commits_only_toolchains_file() {
    let fixture = Fixture::new();
    let server = MockServer::start().await;
    mount_versions(&server, VERSIONS_JSON).await;
    bug_creation_mock(bug_created_response())
        .expect(1)
        .mount(&server)
        .await;

    let Outcome::Submitted(commit) = fixture.sync(&server, Some(API_KEY)).await.unwrap() else {
        panic!("expected a submitted commit");
    };

    assert_eq!(commit.bug_id, BUG_ID);
    assert_eq!(
        commit.subject,
        "Bug 1900000003 - Update stmo-cli toolchain to 0.16.0."
    );
    assert_eq!(commit.try_url, MACH_TRY_URL);
    assert!(commit.test_plan.contains(MACH_TRY_URL));
    assert_eq!(
        fs::read_to_string(&fixture.mach_args).unwrap().trim(),
        "--no-interactive try fuzzy -e -q stmo-cli"
    );
    assert_eq!(
        fs::read_to_string(&fixture.mach_head).unwrap().trim(),
        git(&fixture.firefox, &["rev-parse", "HEAD"])
    );
    assert_eq!(
        read_lines(&fixture.treeherder_calls),
        [format!(
            "{MACH_TRY_URL} --filter stmo-cli --match-filter all --json"
        )]
    );
    assert_eq!(
        read_lines(&fixture.moz_phab_args),
        [format!(
            "submit --no-wip --yes --reviewer #ai4dev-reviewers --single {} --test-plan {}",
            commit.sha, commit.test_plan
        )]
    );
    assert_eq!(
        fs::read_to_string(fixture.toolchains()).unwrap(),
        NEW_TOOLCHAINS
    );
    assert_eq!(
        git(&fixture.firefox, &["log", "-1", "--format=%s"]),
        commit.subject
    );
    assert_eq!(
        git(
            &fixture.firefox,
            &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"]
        ),
        toolchain_sync::TOOLCHAINS_REL
    );
    assert_eq!(git(&fixture.firefox, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn second_run_is_a_no_op_and_files_no_second_bug() {
    let fixture = Fixture::new();
    let server = MockServer::start().await;
    mount_versions(&server, VERSIONS_JSON).await;
    bug_creation_mock(bug_created_response())
        .expect(1)
        .mount(&server)
        .await;
    fixture.sync(&server, Some(API_KEY)).await.unwrap();

    let Outcome::AlreadyPinned(version) = fixture.sync(&server, Some(API_KEY)).await.unwrap()
    else {
        panic!("expected no change");
    };

    assert_eq!(version, "0.16.0");
    assert_eq!(git(&fixture.firefox, &["rev-list", "--count", "HEAD"]), "2");
}

#[tokio::test]
async fn fails_without_filing_bug_when_version_is_missing_from_index() {
    let fixture = Fixture::new();
    let server = MockServer::start().await;
    mount_versions(
        &server,
        r#"{"versions":[{"num":"0.12.0","checksum":"fa6b363ab846d1f637eb158fe90386378d1e5aa7c509e034c4e108963155bb86","crate_size":110603}]}"#,
    )
    .await;
    bug_creation_mock(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;

    let error = fixture
        .sync(&server, Some(API_KEY))
        .await
        .err()
        .expect("missing version must fail");

    assert!(error.to_string().contains("not found"));
    assert_eq!(
        fs::read_to_string(fixture.toolchains()).unwrap(),
        OLD_TOOLCHAINS
    );
    assert_eq!(git(&fixture.firefox, &["rev-list", "--count", "HEAD"]), "1");
}

#[tokio::test]
async fn refuses_to_overwrite_uncommitted_toolchains_edits_without_filing_bug() {
    let fixture = Fixture::new();
    let server = MockServer::start().await;
    mount_versions(&server, VERSIONS_JSON).await;
    bug_creation_mock(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;
    let local_edit = format!("{OLD_TOOLCHAINS}# local edit\n");
    fs::write(fixture.toolchains(), &local_edit).unwrap();

    let error = fixture
        .sync(&server, Some(API_KEY))
        .await
        .err()
        .expect("uncommitted edits must fail");

    assert!(error.to_string().contains("uncommitted changes"));
    assert_eq!(
        fs::read_to_string(fixture.toolchains()).unwrap(),
        local_edit
    );
}

#[tokio::test]
async fn fails_before_touching_checkout_when_api_key_is_missing() {
    let fixture = Fixture::new();
    let server = MockServer::start().await;
    mount_versions(&server, VERSIONS_JSON).await;
    bug_creation_mock(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;

    let error = fixture
        .sync(&server, None)
        .await
        .err()
        .expect("missing API key must fail");

    assert!(error.to_string().contains("BUGZILLA_API_KEY"));
    assert_eq!(
        fs::read_to_string(fixture.toolchains()).unwrap(),
        OLD_TOOLCHAINS
    );
    assert_eq!(git(&fixture.firefox, &["rev-list", "--count", "HEAD"]), "1");
}

#[tokio::test]
async fn leaves_checkout_untouched_when_bug_filing_fails() {
    let fixture = Fixture::new();
    let server = MockServer::start().await;
    mount_versions(&server, VERSIONS_JSON).await;
    bug_creation_mock(ResponseTemplate::new(500))
        .expect(1)
        .mount(&server)
        .await;

    let error = fixture
        .sync(&server, Some(API_KEY))
        .await
        .err()
        .expect("bug filing failure must fail");

    assert!(error.to_string().contains("500"));
    assert_eq!(
        fs::read_to_string(fixture.toolchains()).unwrap(),
        OLD_TOOLCHAINS
    );
    assert_eq!(git(&fixture.firefox, &["rev-list", "--count", "HEAD"]), "1");
}

#[tokio::test]
async fn reports_truncated_versions_response_as_error() {
    let fixture = Fixture::new();
    let server = MockServer::start().await;
    bug_creation_mock(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;
    let versions_url = truncated_versions_server();
    let bugzilla_url = format!("{}/rest", server.uri());

    let result = fixture
        .sync_with(&versions_url, &bugzilla_url, Some(API_KEY))
        .await;

    assert!(result.is_err());
    assert_eq!(
        fs::read_to_string(fixture.toolchains()).unwrap(),
        OLD_TOOLCHAINS
    );
}

#[tokio::test]
async fn fails_after_commit_when_try_push_prints_no_treeherder_url() {
    let fixture = Fixture::new();
    let server = MockServer::start().await;
    mount_versions(&server, VERSIONS_JSON).await;
    bug_creation_mock(bug_created_response())
        .expect(1)
        .mount(&server)
        .await;
    fixture.install_mach(0, "try push accepted");

    let error = fixture
        .sync(&server, Some(API_KEY))
        .await
        .err()
        .expect("try push without a URL must fail");

    assert!(error.to_string().contains("try push"));
    assert_eq!(git(&fixture.firefox, &["rev-list", "--count", "HEAD"]), "2");
    assert!(!fixture.moz_phab_args.exists());
}

#[tokio::test]
async fn fails_after_commit_when_try_push_exits_non_zero() {
    let fixture = Fixture::new();
    let server = MockServer::start().await;
    mount_versions(&server, VERSIONS_JSON).await;
    bug_creation_mock(bug_created_response())
        .expect(1)
        .mount(&server)
        .await;
    fixture.install_mach(1, MACH_TRY_URL);

    let error = fixture
        .sync(&server, Some(API_KEY))
        .await
        .err()
        .expect("failed try push must fail");

    assert!(error.to_string().contains("try push"));
    assert_eq!(git(&fixture.firefox, &["rev-list", "--count", "HEAD"]), "2");
    assert!(!fixture.moz_phab_args.exists());
}

#[tokio::test]
async fn waits_through_pending_jobs_before_submitting() {
    let fixture = Fixture::new();
    fixture.install_treeherder("filter matched no jobs on this push", &green_report());
    let server = MockServer::start().await;
    mount_versions(&server, VERSIONS_JSON).await;
    bug_creation_mock(bug_created_response())
        .expect(1)
        .mount(&server)
        .await;

    let outcome = fixture.sync(&server, Some(API_KEY)).await.unwrap();

    assert!(matches!(outcome, Outcome::Submitted(_)));
    assert_eq!(read_lines(&fixture.treeherder_calls).len(), 2);
    assert_eq!(read_lines(&fixture.moz_phab_args).len(), 1);
}

#[tokio::test]
async fn does_not_submit_when_a_toolchain_job_fails() {
    let fixture = Fixture::new();
    fixture.install_treeherder(&red_report(), &red_report());
    let server = MockServer::start().await;
    mount_versions(&server, VERSIONS_JSON).await;
    bug_creation_mock(bug_created_response())
        .expect(1)
        .mount(&server)
        .await;

    let error = fixture
        .sync(&server, Some(API_KEY))
        .await
        .err()
        .expect("failed toolchain job must fail");

    assert!(format!("{error:#}").contains(TOOLCHAIN_JOBS[0]));
    assert!(!fixture.moz_phab_args.exists());
    assert_eq!(git(&fixture.firefox, &["rev-list", "--count", "HEAD"]), "2");
}

#[tokio::test]
async fn does_not_submit_when_try_push_never_goes_green() {
    let mut fixture = Fixture::new();
    fixture.watch_timeout = Duration::ZERO;
    fixture.install_treeherder(&report(&[]), &report(&[]));
    let server = MockServer::start().await;
    mount_versions(&server, VERSIONS_JSON).await;
    bug_creation_mock(bug_created_response())
        .expect(1)
        .mount(&server)
        .await;

    let error = fixture
        .sync(&server, Some(API_KEY))
        .await
        .err()
        .expect("a try push that never goes green must fail");

    assert!(format!("{error:#}").contains("did not go green"));
    assert!(!fixture.moz_phab_args.exists());
    assert_eq!(git(&fixture.firefox, &["rev-list", "--count", "HEAD"]), "2");
}

#[tokio::test]
async fn reports_moz_phab_failure_after_green_try_push() {
    let fixture = Fixture::new();
    fixture.install_moz_phab(1);
    let server = MockServer::start().await;
    mount_versions(&server, VERSIONS_JSON).await;
    bug_creation_mock(bug_created_response())
        .expect(1)
        .mount(&server)
        .await;

    let error = fixture
        .sync(&server, Some(API_KEY))
        .await
        .err()
        .expect("moz-phab failure must fail");

    assert!(format!("{error:#}").contains("not submitted"));
    assert_eq!(git(&fixture.firefox, &["rev-list", "--count", "HEAD"]), "2");
}
