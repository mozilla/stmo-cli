#![allow(clippy::missing_errors_doc)]
#![allow(clippy::missing_panics_doc)]

mod common;

use common::*;
use serde_json::json;
use stmo_cli::api::RedashClient;
use stmo_cli::commands::access;
use stmo_cli::models::ObjectKind;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const EDITOR_ID: u64 = 900_000_010;
const EDITOR_EMAIL: &str = "editor@example.invalid";
const FIRST_QUERY_ID: u64 = 900_000_101;
const SECOND_QUERY_ID: u64 = 900_000_102;
const DASHBOARD_ID: u64 = 900_000_201;

fn client_for(server: &MockServer) -> RedashClient {
    RedashClient::new(server.uri(), "test-key").unwrap()
}

fn editor_search_result() -> serde_json::Value {
    json!([{"id": EDITOR_ID, "name": "Example Editor", "email": EDITOR_EMAIL}])
}

fn list_forbidden(kind: ObjectKind, object_id: u64) -> Mock {
    Mock::given(method("GET"))
        .and(path(format!("/api/{}/{object_id}/acl", kind.api_segment())))
        .respond_with(ResponseTemplate::new(403))
}

#[tokio::test]
async fn grant_shares_each_query_with_the_matched_user() {
    let server = MockServer::start().await;
    mock_find_users_by_email(EDITOR_EMAIL, &editor_search_result())
        .mount(&server)
        .await;
    mock_grant_object_access(ObjectKind::Query, FIRST_QUERY_ID, EDITOR_ID)
        .expect(1)
        .mount(&server)
        .await;
    mock_grant_object_access(ObjectKind::Query, SECOND_QUERY_ID, EDITOR_ID)
        .expect(1)
        .mount(&server)
        .await;

    access::grant(
        &client_for(&server),
        ObjectKind::Query,
        &[FIRST_QUERY_ID, SECOND_QUERY_ID],
        EDITOR_EMAIL,
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn grant_keeps_going_after_a_failed_object_and_reports_the_failure() {
    let server = MockServer::start().await;
    mock_find_users_by_email(EDITOR_EMAIL, &editor_search_result())
        .mount(&server)
        .await;
    mock_grant_object_access_forbidden(ObjectKind::Query, FIRST_QUERY_ID)
        .expect(1)
        .mount(&server)
        .await;
    mock_grant_object_access(ObjectKind::Query, SECOND_QUERY_ID, EDITOR_ID)
        .expect(1)
        .mount(&server)
        .await;

    let error = access::grant(
        &client_for(&server),
        ObjectKind::Query,
        &[FIRST_QUERY_ID, SECOND_QUERY_ID],
        EDITOR_EMAIL,
    )
    .await
    .unwrap_err();

    assert_eq!(error.to_string(), "Failed for 1 of 2 queries");
}

#[tokio::test]
async fn grant_changes_nothing_when_no_user_has_the_exact_email() {
    let server = MockServer::start().await;
    mock_find_users_by_email(EDITOR_EMAIL, &json!([]))
        .mount(&server)
        .await;
    mock_grant_object_access(ObjectKind::Dashboard, DASHBOARD_ID, EDITOR_ID)
        .expect(0)
        .mount(&server)
        .await;

    let error = access::grant(
        &client_for(&server),
        ObjectKind::Dashboard,
        &[DASHBOARD_ID],
        EDITOR_EMAIL,
    )
    .await
    .unwrap_err();

    assert!(
        error
            .to_string()
            .contains("No Redash user has the exact email")
    );
}

#[tokio::test]
async fn revoke_removes_edit_access_from_each_dashboard() {
    let server = MockServer::start().await;
    mock_find_users_by_email(EDITOR_EMAIL, &editor_search_result())
        .mount(&server)
        .await;
    mock_revoke_object_access(ObjectKind::Dashboard, DASHBOARD_ID, EDITOR_ID)
        .expect(1)
        .mount(&server)
        .await;

    access::revoke(
        &client_for(&server),
        ObjectKind::Dashboard,
        &[DASHBOARD_ID],
        EDITOR_EMAIL,
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn list_succeeds_for_an_object_without_grants() {
    let server = MockServer::start().await;
    mock_list_object_access(ObjectKind::Dashboard, DASHBOARD_ID, &json!({}))
        .expect(1)
        .mount(&server)
        .await;

    access::list(&client_for(&server), ObjectKind::Dashboard, &[DASHBOARD_ID])
        .await
        .unwrap();
}

#[tokio::test]
async fn list_reports_failed_objects_and_still_lists_the_rest() {
    let server = MockServer::start().await;
    list_forbidden(ObjectKind::Query, FIRST_QUERY_ID)
        .expect(1)
        .mount(&server)
        .await;
    mock_list_object_access(ObjectKind::Query, SECOND_QUERY_ID, &json!({}))
        .expect(1)
        .mount(&server)
        .await;

    let error = access::list(
        &client_for(&server),
        ObjectKind::Query,
        &[FIRST_QUERY_ID, SECOND_QUERY_ID],
    )
    .await
    .unwrap_err();

    assert_eq!(error.to_string(), "Failed for 1 of 2 queries");
}
