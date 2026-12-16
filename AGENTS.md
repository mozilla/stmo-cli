# stmo-cli

Redash CLI that gives AI coding assistants direct access to sql.telemetry.mozilla.org — explore data sources, write and run queries, and deploy dashboards.

## Quick Reference

**Commands**: `discover [--search TEXT] [--limit N]` `init [PATH]` `guide` `fetch` `deploy` `execute [ID] [--data-source ID [--file PATH|-]]` `data-sources` `archive` `unarchive` `dashboards` `schedule` `snippets` `query-api-key <query-id>` `login` `status`
**Env Vars**: `REDASH_API_KEY` (required unless stored via `login`), `REDASH_URL` (optional, defaults to sql.telemetry.mozilla.org)

On macOS, `REDASH_API_KEY` falls back to the `stmo-cli` item in the macOS Keychain
(`src/config.rs`) when unset. `stmo-cli login` stores it there via `security
add-generic-password` (hidden prompt, delegated to `security` so stmo-cli needs no code
signing/notarization for Keychain access — see `src/config.rs` module doc comment for
why). `STMO_KEYCHAIN_PATH` overrides the keychain file `security` targets; used by the
hermetic e2e in `tests/keychain.rs`, otherwise an advanced-only override.

## Key Constraints

- All clippy::pedantic warnings = errors (pre-commit enforced)
- `cargo fmt` must pass (enforced pre-commit and in CI)
- No docstrings (user preference)
- Borrowed strings preferred (`&str` vs `String`)
- Break complex logic into well-named functions
- Error handling via `anyhow`
- No redundant comments (clear naming instead)

## Project Structure

```
src/
├── main.rs              # CLI entry point with clap
├── lib.rs               # Library exports for testing
├── api.rs               # Redash API client
├── models.rs            # Data structures
└── commands/
    ├── mod.rs           # OutputFormat enum
    ├── discover.rs      # List own queries or full-text search queries + dashboards
    ├── init.rs          # Interactive scaffold wizard (git/commit/linters/pre-commit/AGENTS.md all opt-in)
    ├── fetch.rs         # Download queries, slugify()
    ├── deploy.rs        # Upload changes
    ├── execute.rs       # Execute queries
    ├── dynamic_dates.rs # Resolve d_* date/range tokens client-side (port of Redash frontend)
    ├── guide.rs         # `guide`: prints agent instructions plus a command reference generated from clap
    ├── guide.md         # Hand-written workflow prose printed by `guide`
    ├── datasources.rs   # List/explore data sources
    ├── archive.rs       # Archive/unarchive queries
    ├── schedule.rs      # Set/clear query refresh schedules (local YAML only; deploy to push)
    ├── query_api_key.rs # Print one query's Redash API key to stdout (never saved)
    ├── dashboards.rs    # Dashboard management
    └── snippets.rs      # Query snippet management (no archive concept — delete is direct)
```

## Data Models

**Query**: Full Redash query (id, name, sql, data_source_id, options.parameters, visualizations, schedule, user)
**QueryMetadata**: YAML variant (excludes user, uses user_id; visualizations use VisualizationMetadata)
**VisualizationMetadata**: Like Visualization but id is `Option<u64>` — null/absent means create new
**CreateQuery**: For query id=0 workflow (new query creation)
**DataSource**: id, name, ds_type, syntax, paused, view_only
**JobStatus**: Pending=1, Started=2, Success=3, Failure=4, Cancelled=5
**QuerySnippet**: Full Redash snippet (id, trigger, description, snippet, user, timestamps)
**SnippetMetadata**: YAML variant (id, trigger, description only — no user/timestamps)
**CreateQuerySnippet**: For snippet id=0 workflow (new snippet creation)

## API Client (api.rs)

**Query**: list_my_queries, get_query, get_query_api_key, fetch_all_queries, create_query, create_or_update_query
**Search**: search_queries(q, limit), search_dashboards(q, limit); `query_url(id)` / `dashboard_url(slug)` build web UI links
**Visualization**: create_visualization, update_visualization
**Execution**: refresh_query, poll_job, get_query_result, execute_query_with_polling, refresh_adhoc_query, get_adhoc_query_result, execute_adhoc_with_polling
**Data Source**: list_data_sources, get_data_source, get_data_source_schema
**Archive**: archive_query, unarchive_query
**Widget**: create_widget, update_widget, delete_widget
**Query Snippet**: list_query_snippets, get_query_snippet, create_query_snippet, update_query_snippet, delete_query_snippet
**HTTP**: get_json, post_json
**Errors**: ensure_success

## Testing

**Run**: `cargo test` (wiremock for HTTP mocking)
**Locations**: tests/api_integration.rs, src/models.rs, src/commands/*.rs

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
