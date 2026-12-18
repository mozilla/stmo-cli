# stmo-cli

Redash CLI that gives AI coding assistants direct access to sql.telemetry.mozilla.org — explore data sources, write and run queries, and deploy dashboards.

## Quick Reference

**Commands**: `discover [--search TEXT] [--limit N]` `init [PATH]` `guide` `fetch` `deploy` `execute [ID] [--data-source ID [--file PATH|-]]` `data-sources` `archive` `unarchive` `dashboards` `schedule` `snippets` `access list|grant|revoke` `query-api-key <query-id>` `login` `status`
**Env Vars**: `REDASH_API_KEY` (required unless stored via `login`), `REDASH_URL` (optional, defaults to sql.telemetry.mozilla.org)

On macOS, `REDASH_API_KEY` falls back to the `stmo-cli` item in the macOS Keychain
(`src/config.rs`) when unset. `stmo-cli login` stores it there via `security
add-generic-password` (hidden prompt, delegated to `security` so stmo-cli needs no code
signing/notarization for Keychain access — see `src/config.rs` module doc comment for
why). `STMO_KEYCHAIN_PATH` overrides the keychain file `security` targets; used by the
hermetic e2e in `tests/keychain.rs`, otherwise an advanced-only override.

## Key Constraints

- No docstrings (user preference)
- Borrowed strings preferred (`&str` vs `String`)
- Break complex logic into well-named functions
- Error handling via `anyhow`
- No redundant comments (clear naming instead)

## Testing Guidelines

### Test Isolation
Tests must NEVER touch production directories (`queries/`, `dashboards/`). Use `tempfile::TempDir`:

```rust
use tempfile::TempDir;

#[test]
fn test_something() {
    let temp_dir = TempDir::new().unwrap();
    // Use temp_dir.path() for all file operations
}
```

For integration tests needing current directory context, use mutex + TempWorkDir pattern (see `tests/dashboard_commands.rs`).

### Synthetic STMO Data
Never copy records, identifiers, names, slugs, snippets, or SQL from live STMO into source code, tests, documentation, or generated templates. Create minimal hand-written examples with fictional values. Use resource IDs in the reserved `900_000_000`–`1_999_999_999` range for fixtures; `0` remains the new-resource sentinel. Use `.invalid` addresses for example users and placeholders for IDs in command examples. The source guard cannot determine the origin of arbitrary SQL or names, so review their provenance as well.

Run `python3 scripts/check_synthetic_fixtures.py` locally. Pre-commit and CI enforce the same guard.

### API Error Handling
Route every response through the `ensure_success` helper in `api.rs`. It returns the
response on success and bails with a uniform `API error {status}: {body}` message
(status `Display` already includes the canonical reason, e.g. `404 Not Found`) on
failure, which helps debugging:

```rust
let response = ensure_success(response).await?;
```

For endpoints that return JSON, achieve this by using `get_json<T>` / `post_json<T, B>`
helpers: they send the request, route it through `ensure_success`, and parse the body
into `T`. The last parameter `ctx` is used for request and parse failure messages
(`Failed to request {ctx}` / `Failed to parse {ctx} response`):

```rust
let response: crate::models::MyResponse =
  self.get_json(&url, "my query").await?;

let request: crate::models::MyRequest = ...;
let response: crate::models::MyResponse =
  self.post_json(&url, &request, "my query").await?;
```

For wrapper responses, parse into the wrapper type then return the inner field. Endpoints
returning `()` (no body) or needing retries use `ensure_success` / `get_with_retry` directly.

## Redash API Development

**IMPORTANT: Always verify before planning**

1. **Test endpoints exist** - Don't assume an endpoint exists because a similar one does. Test with curl:
   ```bash
   curl -s -w "%{http_code}" "https://sql.telemetry.mozilla.org/api/<endpoint>" \
     -H "Authorization: Key ${REDASH_API_KEY}"
   ```

2. **Check actual response fields** - The models may not match what the API returns. Inspect raw JSON:
   ```bash
   curl -s "https://sql.telemetry.mozilla.org/api/<endpoint>?page=1&page_size=1" \
     -H "Authorization: Key ${REDASH_API_KEY}" | jq '.results[0]'
   ```

3. **Verify filter/mutation support** - A field in responses doesn't mean you can filter by it or set it via API. Test POST/query params explicitly.

4. **STMO may differ from upstream** - Mozilla's instance may have endpoints disabled or behave differently than Redash documentation suggests.

## Agent Workflow Guides

Workflow guides are maintained in `.agents/skills/`. When a task matches one of
these guides, read its `SKILL.md` and follow it:

- `stmo`: work with telemetry queries and dashboards
- `release`: prepare and publish an stmo-cli release
- `update-stmo-skill`: sync the CLI guidance to the Firefox repository

## Releasing

See the `release` skill (`.agents/skills/release/SKILL.md`) for the full changelog,
versioning, tagging, and publish flow.
