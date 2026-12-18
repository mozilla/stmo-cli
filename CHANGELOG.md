# Changelog

## [Unreleased]

### Features
- `access list|grant|revoke`: list, grant, or revoke edit access on queries and dashboards for one user, matched by exact email. Only the owner or an admin can change access. Each ID is handled separately, failures are reported, and the command exits non-zero if any ID failed

## [0.18.0] - 2026-12-17

### Features
- `status`: check the stored Redash API key with one live request. Exit codes: 0 logged in, 3 no key found, 4 key rejected, 5 server unreachable or unexpected response. Never prompts and never prints the key
- `guide`: tells agents to run `stmo-cli status` once per session, before the first command

### Fixes
- macOS: a locked or unreadable Keychain reports the `security` error instead of "no key stored"
- macOS: the missing-key message points to `stmo-cli login`
- `init` and `--help`: next steps mention `stmo-cli login` on macOS before `REDASH_API_KEY`

## [0.17.0] - 2026-12-04

### Features
- `query-api-key <query-id>`: print a query's Redash API key to stdout (a credential, never written to disk)

## [0.16.0] - 2026-11-26

### Features
- `deploy` / `dashboards deploy`: print the STMO web URL of each deployed query and dashboard

## [0.15.0] - 2026-11-10

### Features
- `update`: the version notice points to `stmo-cli update`
- `guide`: agents recommend updating stmo-cli, and nudge users on older builds to upgrade

### Fixes
- `update`: fall back to `cargo install --locked` when the update path fails

## [0.14.0] - 2026-10-14

### Breaking Changes
- Saved query files are named by stable Redash ID: `queries/{id}.sql` and `queries/{id}.yaml` instead of `queries/{id}-{slug}.*`, so renaming a query no longer renames its local files. Existing `{id}-{slug}.*` files are still accepted; `fetch` migrates them to `{id}.*` only when they match Redash, and reports divergent ones untouched

### Fixes
- `deploy`: accept legacy query files with stale slugs
- `fetch`: report legacy query files it cannot remove
- `archive`: resolve all targets before archiving, and warn when cleanup skips incomplete query files
- `fetch` / `deploy`: name the local query file matching the Redash copy when ambiguous
- `fetch` / `deploy`: name the created query ID and fetch command after a collision

## [0.13.0] - 2026-10-14

### Features
- `guide`: print agent instructions and a command reference generated from the CLI
- `init`: write an `AGENTS.md` stub that points to `guide`

## [0.12.2] - 2026-10-09

### Fixes
- `dashboards deploy`: reject a widget with a missing or null `id` (or any other invalid widget) before anything is sent to Redash, naming the file and the widget, and suggesting `id: 0` for a new widget

## [0.12.1] - 2026-10-09

### Fixes
- `deploy`: reject a query's `schedule.time` that isn't `HH:MM` (e.g. `720` or `24:00`) before anything is sent to Redash, naming the file and the bad value, instead of deploying an invalid schedule

## [0.12.0] - 2026-10-06

### Features
- `init`: scaffold `AGENTS.md` with shared AI assistant instructions, while continuing to recognize existing `CLAUDE.md` scaffolds

### Fixes
- `dashboards deploy`: recreate a widget when its query or visualization selection changes, so the deployed widget matches the local YAML

## [0.11.2] - 2026-09-24

### Fixes
- `deploy`: the local `.yaml` is now written back after visualizations are deployed, so newly created visualizations keep their server-assigned ids and edited visualization options are reflected locally. Previously the yaml was written before visualizations were deployed, leaving new ones without an id.

## [0.11.1] - 2026-09-22

### Fixes
- `deploy` / `snippets deploy`: several new queries/snippets can now be created in one run — the duplicate-id check no longer treats the `id: 0` placeholder as a real id, so two pending files stopped looking like two copies of the same query.
- `deploy` / `snippets deploy`: a `.yaml` whose filename disagrees with the `id:` and `name:`/`trigger:` it declares is now reported by name, with the rename needed to fix it. Deploy addresses a resource by the identity inside the file, so such a file was previously unreachable and failed with a bare `Query SQL file not found` naming a path the user never typed.

## [0.11.0] - 2026-09-07

### Features
- `init [PATH]`: scaffold a directory of your choice instead of always the current directory (defaults to `.` when omitted)
- `init` is now an interactive wizard: git repo, initial commit, linter configs, pre-commit hooks and `CLAUDE.md` are each opt-in questions instead of always happening, and it needs a real terminal to ask them in ([#2](https://github.com/mozilla/stmo-cli/issues/2))

### Fixes
- `init`: refuse to scaffold into a directory containing unrelated files (e.g. your home directory), which previously ran `git add .`/`git commit` over everything in it ([#42](https://github.com/mozilla/stmo-cli/issues/42))
- `deploy` / `snippets deploy`: no args now compares each tracked query/snippet against its server copy instead of asking git what changed — a freshly fetched, unmodified query or snippet no longer deploys just because it's untracked, and deploying twice in a row no longer redeploys everything the second time ([#22](https://github.com/mozilla/stmo-cli/issues/22))

## [0.10.0] - 2026-09-02

### Features
- `login`: store your Redash API key in the macOS Keychain; `REDASH_API_KEY` now falls back to it automatically (with a hidden first-run prompt in interactive terminals), so you no longer need to export the key in every shell/session

## [0.9.1] - 2026-07-17

### Fixes
- `execute`: cancel the Redash job when it times out or is interrupted (Ctrl-C), instead of leaving it running server-side with nobody waiting for the result ([#21](https://github.com/mozilla/stmo-cli/issues/21))
- `execute --format table`: fix a panic when truncating a cell containing multi-byte, non-ASCII characters near the truncation boundary

## [0.9.0] - 2026-07-16

### Features
- `execute --data-source ID`: run arbitrary SQL against a data source (stdin or `--file PATH`), creating no stored query
- `snippets list|fetch|deploy|delete`: manage Redash query snippets, mirroring the queries/dashboards file model (`snippets/{id}-{trigger}.sql` + `.yaml`)

### Fixes
- `execute ID`: deploy local changes automatically before executing, so it never silently runs a stale server copy (previously it always ran whatever was last deployed, ignoring unsynced local edits)
- `execute`: tolerate a null column `type` in query results (some data sources, e.g. Postgres, don't always report a type; previously caused a deserialization error)

## [0.8.0] - 2026-07-02

### Features
- `schedule <IDs> --interval <SECONDS> [--time HH:MM] [--day-of-week N]`: set a query's refresh schedule in the local YAML (run `deploy` to push to Redash)
- `schedule <IDs> --clear`: remove the refresh schedule from the local YAML
- `discover --search`/`-q`: full-text search across all queries and dashboards (with `--limit`, default 50)
- `execute` now resolves dynamic date tokens client-side

### Fixes
- `discover`/`fetch`: tolerate string `interval` values in query schedules returned by Redash (previously caused a deserialization error)

## [0.7.0] - 2026-05-27

### Features
- Add LLM-optimized `--help` output when running inside an AI coding assistant

### Fixes
- `execute --interactive`: fall back to parameter defaults when no TTY is available, instead of blocking
- `update`: detect `~/.cargo/` write restrictions and show a clear error with instructions
- `init`: produce a single clean initial commit (no more `git commit --amend`); clear inherited git environment variables so commands work correctly inside worktrees

## [0.6.1] - 2026-05-22

### Fixes
- `execute`: coerce numeric `--param` values to strings for text/date parameters (fixes Redash 400 errors)

## [0.6.0] - 2026-05-22

### Features
- Add `cargo binstall` support for pre-built binary installation
- Replace custom update checker with `moz-cli-version-check` (shared cache with other Mozilla CLI tools)
- `update` subcommand now tries `cargo binstall` first, falling back to `cargo install`
- Add CI workflow for tests, formatting, clippy checks, and cross-platform release builds

### Fixes
- `init`: skip pre-commit setup and "Next steps" message when repository is already initialized

## [0.5.4] - 2026-04-29

### Fixes
- Switch reqwest TLS backend from `native-tls` to `rustls-tls` to fix HTTPS connections through HTTP CONNECT proxies on macOS (`OSStatus -26276`)

## [0.5.3] - 2026-04-02

### Fixes
- `dashboards deploy`: update existing widgets (non-zero ID) when `visualization_name` or `position` changes in the YAML

## [0.5.2] - 2026-03-25

### Fixes
- `dashboards deploy`: resolve `visualization_id` from `query_id` + `visualization_name` so query-backed widgets are no longer created as empty widgets

## [0.5.1] - 2026-03-24

### Fixes
- `deploy`: fix visualizations with explicit IDs being overwritten when adding a new visualization of the same type

## [0.5.0] - 2026-03-18

### Features
- Track `Cargo.lock` for reproducible binary builds
- `execute`: output a plain JSON rows array; progress messages go to stderr for clean piping; no default row limit
- `deploy`: use `null` visualization id to signal new visualizations (replaces id=0 convention; existing YAMLs with `id: 0` still work)
- `deploy`: no longer requires git — falls back gracefully when git is unavailable or outside a repo

### Fixes
- Add `width` field to `Widget` and `WidgetMetadata` for correct API/YAML round-trips
- Fix `Widget.text` deserialization when API returns `null`
- Fix `dashboards archive` — use POST by ID instead of DELETE (DELETE returns 500)

## [0.4.1] - 2026-03-04

### Fixes
- Fix text widget creation by serializing `visualization_id` as `null` instead of omitting it

## [0.4.0] - 2026-03-03

### Features
- Add `--version` flag to CLI
- Add automatic update check on invocation (checks crates.io, cached for 24h)
- Add `update` subcommand to update stmo-cli via `cargo install`
- Sort visualizations by ID and rewrite YAML on deploy

## [0.3.0] - 2026-02-27

### Features
- Auto-populate `parameterMappings` with `type: dashboard-level` for new widgets during dashboard deploy
- Auto-enable `dashboard_filters_enabled` when any new widget has parameters

## [0.2.0] - 2026-02-27

### Features
- Reuse auto-created visualizations when deploying new queries
- Auto-favorite dashboards after creating with id: 0
- Auto-rename query files after deploying with id: 0

### Fixes
- Fix `archive_dashboard` to use slug instead of ID
- Fix widget creation: add required `width` and `text` fields
- Include response body in API error messages

### Docs
- Improve deploy docs: default behavior and commit ordering
- Add `cargo install stmo-cli` to template Quick Reference
- Update installation docs to use `cargo install stmo-cli`

## [0.1.0] - 2026-02-26

Initial release.
