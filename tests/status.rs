#![allow(clippy::missing_panics_doc)]

use serde_json::json;
use std::net::TcpListener;
use std::process::{Command, Output};
use tempfile::TempDir;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const ENV_KEY: &str = "env-key-abc";
const ENV_AUTH: &str = "Key env-key-abc";
const REJECTED_BODY: &str = r#"{"message": "Couldn't find resource. Please login and try again."}"#;
const MISSING_URL_BODY: &str = r#"{"message": "The requested URL was not found on the server. If you entered the URL manually please check your spelling and try again."}"#;

async fn server_answering(auth: &str, response: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/queries"))
        .and(query_param("page", "1"))
        .and(query_param("page_size", "1"))
        .and(header("Authorization", auth))
        .respond_with(response)
        .mount(&server)
        .await;
    server
}

fn queries_list() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "results": [],
        "count": 0,
        "page": 1,
        "page_size": 1
    }))
}

fn status_command(base_url: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_stmo-cli"));
    command.arg("status").env("REDASH_URL", base_url);
    command
}

fn run_with_env_key(base_url: &str) -> Output {
    status_command(base_url)
        .env("REDASH_API_KEY", ENV_KEY)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn assert_key_not_printed(output: &Output, secret: &str) {
    let combined = format!("{}{}", text(&output.stdout), text(&output.stderr));
    assert!(!combined.contains(secret), "{combined}");
}

#[cfg(target_os = "macos")]
fn keychain_file(dir: &TempDir, item: Option<&str>) -> String {
    let path = dir
        .path()
        .join("status.keychain-db")
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        Command::new("security")
            .args(["create-keychain", "-p", "", &path])
            .status()
            .unwrap()
            .success()
    );
    if let Some(secret) = item {
        assert!(
            Command::new("security")
                .args([
                    "add-generic-password",
                    "-A",
                    "-a",
                    "status-test",
                    "-s",
                    "stmo-cli",
                    "-w",
                    secret,
                    &path,
                ])
                .status()
                .unwrap()
                .success()
        );
    }
    path
}

#[cfg(not(target_os = "macos"))]
fn keychain_file(_dir: &TempDir, _item: Option<&str>) -> String {
    String::new()
}

#[tokio::test]
async fn accepted_env_key_exits_0_and_never_prints_the_key() {
    let server = server_answering(ENV_AUTH, queries_list()).await;

    let output = run_with_env_key(&server.uri());

    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains("key from env; server accepted it"),
        "{stdout}"
    );
    assert_key_not_printed(&output, ENV_KEY);
}

#[tokio::test]
async fn key_rejected_with_login_prompt_exits_4() {
    let server = server_answering(
        ENV_AUTH,
        ResponseTemplate::new(404).set_body_string(REJECTED_BODY),
    )
    .await;

    let output = run_with_env_key(&server.uri());

    assert_eq!(output.status.code(), Some(4), "{}", text(&output.stderr));
    assert!(text(&output.stderr).contains("Key rejected"));
    assert_key_not_printed(&output, ENV_KEY);
}

#[tokio::test]
async fn genuine_not_found_is_not_blamed_on_the_key_and_exits_5() {
    let server = server_answering(
        ENV_AUTH,
        ResponseTemplate::new(404).set_body_string(MISSING_URL_BODY),
    )
    .await;

    let output = run_with_env_key(&server.uri());

    assert_eq!(output.status.code(), Some(5));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("HTTP 404 Not Found"), "{stderr}");
    assert!(!stderr.contains("Key rejected"), "{stderr}");
}

#[tokio::test]
async fn server_error_exits_5_without_blaming_the_key() {
    let server = server_answering(
        ENV_AUTH,
        ResponseTemplate::new(500).set_body_string("<html>Internal Server Error</html>"),
    )
    .await;

    let output = run_with_env_key(&server.uri());

    assert_eq!(output.status.code(), Some(5));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("HTTP 500"), "{stderr}");
    assert!(!stderr.contains("Key rejected"), "{stderr}");
}

#[tokio::test]
async fn success_status_with_html_body_exits_5_and_points_at_redash_url() {
    let server = server_answering(
        ENV_AUTH,
        ResponseTemplate::new(200)
            .set_body_string("<!DOCTYPE html><html><title>Redash</title></html>"),
    )
    .await;

    let output = run_with_env_key(&server.uri());

    assert_eq!(output.status.code(), Some(5));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("check REDASH_URL"), "{stderr}");
    assert!(!text(&output.stdout).contains("server accepted it"));
}

#[test]
fn unreachable_server_exits_5() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();

    let output = run_with_env_key(&format!("http://127.0.0.1:{port}"));

    assert_eq!(output.status.code(), Some(5));
    assert!(text(&output.stderr).contains("Could not reach"));
    assert_key_not_printed(&output, ENV_KEY);
}

#[tokio::test]
async fn missing_key_exits_3_without_calling_the_server() {
    let server = MockServer::start().await;
    let dir = TempDir::new().unwrap();
    let keychain = keychain_file(&dir, None);

    let output = status_command(&server.uri())
        .env_remove("REDASH_API_KEY")
        .env("STMO_KEYCHAIN_PATH", &keychain)
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(3), "{}", text(&output.stderr));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn keychain_key_is_checked_and_reported_as_keychain() {
    let dir = TempDir::new().unwrap();
    let keychain = keychain_file(&dir, Some("keychain-key-xyz"));
    let server = server_answering("Key keychain-key-xyz", queries_list()).await;

    let output = status_command(&server.uri())
        .env_remove("REDASH_API_KEY")
        .env("STMO_KEYCHAIN_PATH", &keychain)
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("key from keychain; server accepted it"));
    assert_key_not_printed(&output, "keychain-key-xyz");
}
