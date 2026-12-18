#![allow(clippy::missing_errors_doc)]
#![allow(clippy::missing_panics_doc)]

mod common;

use common::*;
use serde_json::json;
use stmo_cli::api::RedashClient;
use stmo_cli::models::ObjectKind;
use wiremock::MockServer;

const EDITOR_ID: u64 = 900_000_010;
const VIEWER_ID: u64 = 900_000_011;
const LEAD_EDITOR_ID: u64 = 900_000_012;
const QUERY_ID: u64 = 900_000_101;
const DASHBOARD_ID: u64 = 900_000_201;

fn client_for(server: &MockServer) -> RedashClient {
    RedashClient::new(server.uri(), "test-key").unwrap()
}

#[tokio::test]
async fn list_object_access_groups_users_by_access_type() {
    let server = MockServer::start().await;
    mock_list_object_access(
        ObjectKind::Query,
        QUERY_ID,
        &json!({
            "modify": [{
                "id": EDITOR_ID,
                "name": "Example Editor",
                "email": "editor@example.invalid",
                "groups": []
            }],
            "view": [{
                "id": VIEWER_ID,
                "name": "Example Viewer",
                "email": "viewer@example.invalid",
                "groups": []
            }]
        }),
    )
    .mount(&server)
    .await;

    let access = client_for(&server)
        .list_object_access(ObjectKind::Query, QUERY_ID)
        .await
        .unwrap();

    assert_eq!(access["modify"][0].id, EDITOR_ID);
    assert_eq!(access["view"][0].email, "viewer@example.invalid");
}

#[tokio::test]
async fn list_object_access_accepts_an_object_without_grants() {
    let server = MockServer::start().await;
    mock_list_object_access(ObjectKind::Dashboard, DASHBOARD_ID, &json!({}))
        .mount(&server)
        .await;

    let access = client_for(&server)
        .list_object_access(ObjectKind::Dashboard, DASHBOARD_ID)
        .await
        .unwrap();

    assert!(access.is_empty());
}

#[tokio::test]
async fn grant_object_access_posts_modify_request_for_query() {
    let server = MockServer::start().await;
    mock_grant_object_access(ObjectKind::Query, QUERY_ID, EDITOR_ID)
        .expect(1)
        .mount(&server)
        .await;

    client_for(&server)
        .grant_object_access(ObjectKind::Query, QUERY_ID, EDITOR_ID)
        .await
        .unwrap();
}

#[tokio::test]
async fn grant_object_access_reports_forbidden_response() {
    let server = MockServer::start().await;
    mock_grant_object_access_forbidden(ObjectKind::Dashboard, DASHBOARD_ID)
        .mount(&server)
        .await;

    let error = client_for(&server)
        .grant_object_access(ObjectKind::Dashboard, DASHBOARD_ID, EDITOR_ID)
        .await
        .unwrap_err();

    assert!(error.to_string().contains("403"));
}

#[tokio::test]
async fn revoke_object_access_sends_modify_delete_for_dashboard() {
    let server = MockServer::start().await;
    mock_revoke_object_access(ObjectKind::Dashboard, DASHBOARD_ID, EDITOR_ID)
        .expect(1)
        .mount(&server)
        .await;

    client_for(&server)
        .revoke_object_access(ObjectKind::Dashboard, DASHBOARD_ID, EDITOR_ID)
        .await
        .unwrap();
}

#[tokio::test]
async fn find_user_by_email_returns_only_the_exact_match() {
    let server = MockServer::start().await;
    mock_find_users_by_email(
        "editor@example.invalid",
        &json!([
            {"id": LEAD_EDITOR_ID, "name": "Lead Editor", "email": "lead-editor@example.invalid"},
            {"id": EDITOR_ID, "name": "Example Editor", "email": "editor@example.invalid"}
        ]),
    )
    .mount(&server)
    .await;

    let user = client_for(&server)
        .find_user_by_email("editor@example.invalid")
        .await
        .unwrap()
        .unwrap();

    assert_eq!(user.id, EDITOR_ID);
}

#[tokio::test]
async fn find_user_by_email_returns_none_without_an_exact_match() {
    let server = MockServer::start().await;
    mock_find_users_by_email(
        "editor@example.invalid",
        &json!([
            {"id": LEAD_EDITOR_ID, "name": "Lead Editor", "email": "lead-editor@example.invalid"}
        ]),
    )
    .mount(&server)
    .await;

    let user = client_for(&server)
        .find_user_by_email("editor@example.invalid")
        .await
        .unwrap();

    assert!(user.is_none());
}
