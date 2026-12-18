#![allow(clippy::missing_errors_doc)]

use crate::api::RedashClient;
use crate::models::{ObjectAccess, ObjectKind, User};
use anyhow::{Result, anyhow, bail};

pub async fn list(client: &RedashClient, kind: ObjectKind, object_ids: &[u64]) -> Result<()> {
    let mut failed = 0;

    for &object_id in object_ids {
        match client.list_object_access(kind, object_id).await {
            Ok(access) => println!("{}", format_access_line(kind, object_id, &access)),
            Err(error) => {
                eprintln!(
                    "✗ Failed to list access on {} {object_id}: {error}",
                    kind.label()
                );
                failed += 1;
            }
        }
    }

    report_outcome("Listed access on", kind, object_ids.len(), failed)
}

pub async fn grant(
    client: &RedashClient,
    kind: ObjectKind,
    object_ids: &[u64],
    email: &str,
) -> Result<()> {
    let user = find_user(client, email).await?;
    let mut failed = 0;

    for &object_id in object_ids {
        match client.grant_object_access(kind, object_id, user.id).await {
            Ok(()) => println!(
                "✓ Granted edit access on {} {object_id} to {}",
                kind.label(),
                user.email
            ),
            Err(error) => {
                eprintln!(
                    "✗ Failed to grant edit access on {} {object_id}: {error}",
                    kind.label()
                );
                failed += 1;
            }
        }
    }

    report_outcome("Granted edit access on", kind, object_ids.len(), failed)
}

pub async fn revoke(
    client: &RedashClient,
    kind: ObjectKind,
    object_ids: &[u64],
    email: &str,
) -> Result<()> {
    let user = find_user(client, email).await?;
    let mut failed = 0;

    for &object_id in object_ids {
        match client.revoke_object_access(kind, object_id, user.id).await {
            Ok(()) => println!(
                "✓ Revoked edit access on {} {object_id} from {}",
                kind.label(),
                user.email
            ),
            Err(error) => {
                eprintln!(
                    "✗ Failed to revoke edit access on {} {object_id}: {error}",
                    kind.label()
                );
                failed += 1;
            }
        }
    }

    report_outcome("Revoked edit access on", kind, object_ids.len(), failed)
}

async fn find_user(client: &RedashClient, email: &str) -> Result<User> {
    client
        .find_user_by_email(email)
        .await?
        .ok_or_else(|| anyhow!("No Redash user has the exact email {email}"))
}

fn report_outcome(action: &str, kind: ObjectKind, total: usize, failed: usize) -> Result<()> {
    let succeeded = total - failed;
    println!("\n✓ {action} {succeeded}/{total} {}", kind.api_segment());

    if failed > 0 {
        bail!("Failed for {failed} of {total} {}", kind.api_segment());
    }

    Ok(())
}

#[must_use]
pub fn format_access_line(kind: ObjectKind, object_id: u64, access: &ObjectAccess) -> String {
    let grants = if access.is_empty() {
        "no grants".to_string()
    } else {
        access
            .iter()
            .map(|(access_type, users)| format!("{access_type}: {}", format_users(users)))
            .collect::<Vec<_>>()
            .join("; ")
    };

    format!("{} {object_id}: {grants}", kind.label())
}

fn format_users(users: &[User]) -> String {
    if users.is_empty() {
        return "none".to_string();
    }

    users
        .iter()
        .map(|user| format!("{} <{}>", user.name, user.email))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn user(id: u64, name: &str, email: &str) -> User {
        User {
            id,
            name: name.to_string(),
            email: email.to_string(),
            profile_image_url: None,
        }
    }

    #[test]
    fn access_line_lists_each_access_type_with_its_users() {
        let mut access = BTreeMap::new();
        access.insert(
            "modify".to_string(),
            vec![user(
                900_000_010,
                "Example Editor",
                "editor@example.invalid",
            )],
        );
        access.insert(
            "view".to_string(),
            vec![user(
                900_000_011,
                "Example Viewer",
                "viewer@example.invalid",
            )],
        );

        assert_eq!(
            format_access_line(ObjectKind::Query, 900_000_101, &access),
            "query 900000101: modify: Example Editor <editor@example.invalid>; view: Example Viewer <viewer@example.invalid>"
        );
    }

    #[test]
    fn access_line_reports_an_object_without_grants() {
        assert_eq!(
            format_access_line(ObjectKind::Dashboard, 900_000_201, &BTreeMap::new()),
            "dashboard 900000201: no grants"
        );
    }
}
