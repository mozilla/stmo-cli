mod api;
mod commands;
mod config;
mod models;

use anyhow::{Context, Result};
use api::RedashClient;
use clap::{CommandFactory, Parser, Subcommand};
use moz_cli_version_check::VersionChecker;

#[derive(Parser)]
#[command(name = "stmo-cli", version)]
#[command(about = "Turn AI coding assistants into data analysts on sql.telemetry.mozilla.org", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    #[command(
        about = "List queries and dashboards from Redash",
        long_about = "List queries and dashboards from Redash.\n\nWithout --search, lists your own queries.\nWith --search, performs a full-text search across all queries and dashboards."
    )]
    Discover {
        #[arg(long, short = 'q', help = "Search queries and dashboards by text")]
        search: Option<String>,
        #[arg(long, default_value_t = 50, help = "Max results per section")]
        limit: usize,
    },

    #[command(about = "Scaffold a new query/dashboard repository")]
    Init {
        #[arg(help = "Directory to scaffold into (default: current directory)")]
        path: Option<std::path::PathBuf>,
    },

    #[command(about = "Fetch queries from Redash")]
    Fetch {
        #[arg(help = "Query IDs to fetch (e.g., <query-id> <query-id>)")]
        query_ids: Vec<u64>,
        #[arg(
            long,
            help = "Fetch all queries currently tracked in queries/ directory"
        )]
        all: bool,
    },

    #[command(about = "Deploy local changes to Redash (only changed queries by default)")]
    Deploy {
        #[arg(help = "Query IDs to deploy (e.g., <query-id> <query-id>)")]
        query_ids: Vec<u64>,
        #[arg(long, help = "Deploy all queries instead of only changed ones")]
        all: bool,
    },

    #[command(about = "Execute a tracked query, or run ad-hoc SQL against a data source")]
    Execute {
        #[arg(
            help = "Query ID to execute (must be fetched locally first); omit and use \
                    --data-source to run ad-hoc SQL"
        )]
        query_id: Option<u64>,

        #[arg(
            long,
            help = "Data source ID to run ad-hoc SQL against (no tracked query is created); \
                    SQL comes from --file or stdin"
        )]
        data_source: Option<u64>,

        #[arg(
            long,
            help = "Path to a .sql file to read the ad-hoc SQL from; pass '-' or omit to read \
                    SQL from stdin (e.g. echo 'SELECT 1' | stmo-cli execute --data-source ID)"
        )]
        file: Option<String>,

        #[arg(
            long,
            help = "Query parameter in format: name=value (can be used multiple times)"
        )]
        param: Vec<String>,

        #[arg(
            long,
            short = 'f',
            default_value = "json",
            help = "Output format: json or table"
        )]
        format: String,

        #[arg(
            long,
            short = 'i',
            help = "Prompt for missing parameters interactively"
        )]
        interactive: bool,

        #[arg(long, default_value = "300", help = "Timeout in seconds")]
        timeout: u64,

        #[arg(long, help = "Limit number of rows displayed (default: all)")]
        limit: Option<usize>,
    },

    #[command(about = "List and explore data sources")]
    DataSources {
        #[arg(help = "Optional: Data source ID to inspect")]
        data_source_id: Option<u64>,

        #[arg(long, help = "Show table schema for the data source")]
        schema: bool,

        #[arg(
            long,
            help = "Force refresh schema from data source (slower but always up-to-date)"
        )]
        refresh: bool,

        #[arg(
            long,
            short = 'f',
            default_value = "json",
            help = "Output format: json or table"
        )]
        format: String,
    },

    #[command(about = "Archive queries in Redash and remove local files")]
    Archive {
        #[arg(help = "Query IDs to archive (e.g., <query-id> <query-id>)")]
        query_ids: Vec<u64>,

        #[arg(
            long,
            help = "Remove local files for queries already archived in Redash"
        )]
        cleanup: bool,
    },

    #[command(about = "Restore archived queries")]
    Unarchive {
        #[arg(help = "Query IDs to unarchive (e.g., <query-id> <query-id>)")]
        query_ids: Vec<u64>,
    },

    #[command(about = "Manage dashboards")]
    Dashboards {
        #[command(subcommand)]
        command: DashboardCommands,
    },

    #[command(about = "Manage Redash query snippets")]
    Snippets {
        #[command(subcommand)]
        command: SnippetCommands,
    },

    #[command(
        about = "Share edit access on queries and dashboards with another Redash user",
        long_about = "Share edit access on queries and dashboards with another Redash user.\n\nOnly the owner or an admin can change access. Each ID is handled separately: a failed ID is reported and the rest still run, and the command exits non-zero if any ID failed.\n\nExamples:\n  stmo-cli access list dashboard <dashboard-id>\n  stmo-cli access grant query <query-id> [<query-id>...] --user <email>\n  stmo-cli access revoke dashboard <dashboard-id> --user <email>"
    )]
    Access {
        #[command(subcommand)]
        command: AccessCommands,
    },

    #[command(
        about = "Set or clear a query's refresh schedule (updates local YAML; run 'deploy' to push to Redash)",
        long_about = "Set or clear a query's refresh schedule.\n\nUpdates the schedule field in each query's local YAML file. The change is not pushed to Redash until you run 'stmo-cli deploy'.\n\nExamples:\n  stmo-cli schedule <query-id> [<query-id>...] --interval 86400 --time 07:15\n  stmo-cli schedule <query-id> --clear"
    )]
    Schedule {
        #[arg(help = "Query IDs to update (e.g., <query-id> <query-id>)")]
        query_ids: Vec<u64>,

        #[arg(
            long,
            help = "Refresh interval in seconds (e.g., 86400 for daily)",
            conflicts_with = "clear"
        )]
        interval: Option<u64>,

        #[arg(
            long,
            help = "Time of day for the refresh in HH:MM format (e.g., 07:15)",
            requires = "interval"
        )]
        time: Option<String>,

        #[arg(
            long,
            help = "Day of week for the refresh (0=Sunday through 6=Saturday)",
            requires = "interval"
        )]
        day_of_week: Option<String>,

        #[arg(long, help = "Clear the refresh schedule", conflicts_with = "interval")]
        clear: bool,
    },

    #[command(
        about = "Print a query's own API key (not your REDASH_API_KEY) to stdout",
        long_about = "Print a query's own Redash API key to stdout, exactly one line.\n\nThis is not your personal REDASH_API_KEY. The key only grants access to this one query.\n\nThe key is never written to queries/ or any other file."
    )]
    QueryApiKey {
        #[arg(help = "Query ID whose own API key to print (not your REDASH_API_KEY)")]
        query_id: u64,
    },

    #[command(about = "Update stmo-cli to the latest version")]
    Update,

    #[command(about = "Store your Redash API key in the macOS Keychain")]
    Login,

    #[command(about = "Print agent instructions and a command reference for this CLI version")]
    Guide,

    #[command(
        about = "Check that the stored Redash API key is found and accepted by the server",
        long_about = "Check that the stored Redash API key is found and accepted by the server, with one live request. Never prompts and never prints the key.\n\nExit codes: 0 logged in; 3 no key found; 4 key rejected by the server; 5 server unreachable or unexpected response; 1 Keychain unreadable, for example locked."
    )]
    Status,
}

#[derive(Subcommand)]
enum DashboardCommands {
    #[command(about = "List all dashboards from Redash")]
    Discover,

    #[command(about = "Fetch dashboards from Redash")]
    Fetch {
        #[arg(
            help = "Dashboard slugs to fetch (e.g., example-dashboard another-example-dashboard)"
        )]
        slugs: Vec<String>,
    },

    #[command(about = "Deploy dashboard changes to Redash")]
    Deploy {
        #[arg(
            help = "Dashboard slugs to deploy (e.g., example-dashboard another-example-dashboard)"
        )]
        slugs: Vec<String>,
        #[arg(long, help = "Deploy all tracked dashboards")]
        all: bool,
    },

    #[command(about = "Archive dashboards in Redash and remove local files")]
    Archive {
        #[arg(
            help = "Dashboard slugs to archive (e.g., example-dashboard another-example-dashboard)"
        )]
        slugs: Vec<String>,
    },

    #[command(about = "Restore archived dashboards")]
    Unarchive {
        #[arg(
            help = "Dashboard slugs to unarchive (e.g., example-dashboard another-example-dashboard)"
        )]
        slugs: Vec<String>,
    },
}

#[derive(Subcommand)]
enum SnippetCommands {
    #[command(about = "List query snippets from Redash")]
    List,

    #[command(about = "Fetch query snippets from Redash")]
    Fetch {
        #[arg(help = "Snippet IDs to fetch (e.g., <snippet-id> <snippet-id>)")]
        snippet_ids: Vec<u64>,
        #[arg(
            long,
            help = "Fetch all snippets currently tracked in snippets/ directory"
        )]
        all: bool,
    },

    #[command(about = "Deploy local changes to Redash (only changed snippets by default)")]
    Deploy {
        #[arg(help = "Snippet IDs to deploy (e.g., <snippet-id> <snippet-id>)")]
        snippet_ids: Vec<u64>,
        #[arg(long, help = "Deploy all snippets instead of only changed ones")]
        all: bool,
    },

    #[command(about = "Delete query snippets in Redash and remove local files")]
    Delete {
        #[arg(help = "Snippet IDs to delete (e.g., <snippet-id> <snippet-id>)")]
        snippet_ids: Vec<u64>,
    },
}

#[derive(Subcommand)]
enum AccessCommands {
    #[command(about = "List who has access to queries or dashboards")]
    List {
        #[arg(help = "Object type: query or dashboard")]
        kind: models::ObjectKind,
        #[arg(required = true, help = "IDs to list (e.g., <query-id> <query-id>)")]
        ids: Vec<u64>,
    },

    #[command(about = "Grant edit access on queries or dashboards to a user")]
    Grant {
        #[arg(help = "Object type: query or dashboard")]
        kind: models::ObjectKind,
        #[arg(required = true, help = "IDs to share (e.g., <query-id> <query-id>)")]
        ids: Vec<u64>,
        #[arg(long, value_name = "EMAIL", help = "Exact email of the Redash user")]
        user: String,
    },

    #[command(about = "Revoke edit access on queries or dashboards from a user")]
    Revoke {
        #[arg(help = "Object type: query or dashboard")]
        kind: models::ObjectKind,
        #[arg(required = true, help = "IDs to unshare (e.g., <query-id> <query-id>)")]
        ids: Vec<u64>,
        #[arg(long, value_name = "EMAIL", help = "Exact email of the Redash user")]
        user: String,
    },
}

#[allow(clippy::too_many_lines)]
async fn run_command(client: RedashClient, command: Commands) -> Result<()> {
    match command {
        Commands::Discover { search, limit } => {
            commands::discover::discover(&client, search.as_deref(), limit).await?;
        }
        Commands::QueryApiKey { query_id } => {
            commands::query_api_key::show_query_api_key(&client, query_id).await?;
        }
        Commands::Init { .. }
        | Commands::Update
        | Commands::Login
        | Commands::Guide
        | Commands::Status => {
            unreachable!()
        }
        Commands::Fetch { query_ids, all } => {
            commands::fetch::fetch(&client, query_ids, all).await?;
        }
        Commands::Deploy { query_ids, all } => {
            commands::deploy::deploy(&client, query_ids, all).await?;
        }
        Commands::Execute {
            query_id,
            data_source,
            file,
            param,
            format,
            interactive,
            timeout,
            limit,
        } => {
            let output_format = format
                .parse::<commands::OutputFormat>()
                .context("Invalid output format")?;
            let args = commands::execute::ExecuteArgs {
                query_id,
                data_source,
                file,
                param_args: param,
                format: output_format,
                interactive,
                timeout_secs: timeout,
                limit_rows: limit,
            };
            commands::execute::execute(&client, args).await?;
        }
        Commands::DataSources {
            data_source_id,
            schema,
            refresh,
            format,
        } => {
            let output_format = format
                .parse::<commands::OutputFormat>()
                .context("Invalid output format")?;
            if let Some(id) = data_source_id {
                commands::datasources::show_data_source(
                    &client,
                    id,
                    schema,
                    refresh,
                    output_format,
                )
                .await?;
            } else {
                commands::datasources::list_data_sources(&client, output_format).await?;
            }
        }
        Commands::Archive { query_ids, cleanup } => {
            if cleanup {
                commands::archive::cleanup(&client).await?;
            } else if !query_ids.is_empty() {
                commands::archive::archive(&client, query_ids).await?;
            } else {
                anyhow::bail!(
                    "No query IDs specified. Use specific query IDs or --cleanup flag.\n\nExamples:\n  stmo-cli archive <query-id> [<query-id>...]\n  stmo-cli archive --cleanup"
                );
            }
        }
        Commands::Unarchive { query_ids } => {
            if query_ids.is_empty() {
                anyhow::bail!(
                    "No query IDs specified. Provide query IDs to unarchive.\n\nExample:\n  stmo-cli unarchive <query-id> [<query-id>...]"
                );
            }
            commands::archive::unarchive(&client, query_ids).await?;
        }
        Commands::Schedule {
            query_ids,
            interval,
            time,
            day_of_week,
            clear,
        } => {
            if query_ids.is_empty() {
                anyhow::bail!(
                    "No query IDs specified. Provide query IDs to update.\n\nExamples:\n  stmo-cli schedule <query-id> [<query-id>...] --interval 86400 --time 07:15\n  stmo-cli schedule <query-id> --clear"
                );
            }
            commands::schedule::schedule(
                &query_ids,
                interval,
                time.as_deref(),
                day_of_week.as_deref(),
                clear,
            )?;
        }
        Commands::Access { command } => match command {
            AccessCommands::List { kind, ids } => {
                commands::access::list(&client, kind, &ids).await?;
            }
            AccessCommands::Grant { kind, ids, user } => {
                commands::access::grant(&client, kind, &ids, &user).await?;
            }
            AccessCommands::Revoke { kind, ids, user } => {
                commands::access::revoke(&client, kind, &ids, &user).await?;
            }
        },
        Commands::Dashboards { command } => match command {
            DashboardCommands::Discover => commands::dashboards::discover(&client).await?,
            DashboardCommands::Fetch { slugs } => {
                commands::dashboards::fetch(&client, slugs).await?;
            }
            DashboardCommands::Deploy { slugs, all } => {
                commands::dashboards::deploy(&client, slugs, all).await?;
            }
            DashboardCommands::Archive { slugs } => {
                commands::dashboards::archive(&client, slugs).await?;
            }
            DashboardCommands::Unarchive { slugs } => {
                commands::dashboards::unarchive(&client, slugs).await?;
            }
        },
        Commands::Snippets { command } => match command {
            SnippetCommands::List => commands::snippets::list(&client).await?,
            SnippetCommands::Fetch { snippet_ids, all } => {
                commands::snippets::fetch(&client, snippet_ids, all).await?;
            }
            SnippetCommands::Deploy { snippet_ids, all } => {
                commands::snippets::deploy(&client, snippet_ids, all).await?;
            }
            SnippetCommands::Delete { snippet_ids } => {
                if snippet_ids.is_empty() {
                    anyhow::bail!(
                        "No snippet IDs specified. Provide snippet IDs to delete.\n\nExample:\n  stmo-cli snippets delete <snippet-id> [<snippet-id>...]"
                    );
                }
                commands::snippets::delete(&client, snippet_ids).await?;
            }
        },
    }
    Ok(())
}

fn is_llm_environment() -> bool {
    std::env::var("CLAUDECODE").is_ok()
        || std::env::var("CODEX_SANDBOX").is_ok()
        || std::env::var("GEMINI_CLI").is_ok()
        || std::env::var("OPENCODE").is_ok()
}

const LLM_HELP: &str = r#"stmo-cli — Redash CLI for sql.telemetry.mozilla.org. Explore data sources, run queries, deploy dashboards.
API key: on macOS, the 'stmo-cli' Keychain item from `stmo-cli login` (run once in your own terminal); REDASH_API_KEY is the alternative and wins when set. REDASH_URL optional (default: https://sql.telemetry.mozilla.org)
If stmo-cli reports a newer version, tell the user and recommend running `stmo-cli update` before deploying.
Check the key with `stmo-cli status` (never prompts, never prints it). An AI coding assistant session may not have an interactive terminal, so ask the user to run `stmo-cli login` themselves.
`init` is an interactive wizard (git repo? initial commit? linters? pre-commit hooks? AGENTS.md?) and likewise needs a real terminal — run it yourself, not from an AI coding assistant session.
API key: https://sql.telemetry.mozilla.org/users/me → API Key section

discover [--search TEXT] [--limit N] | fetch [IDs] [--all] | deploy [IDs] [--all] | execute ID [--format table|json] [--param k=v]... [--interactive] [--limit N] [--timeout SECS]
execute --data-source ID [--file PATH|-] [--param k=v]...: ad-hoc SQL from a file or stdin ('-' or omit --file = read stdin), no tracked query created (no schema, so no d_* dates or multi-value expansion — inline values in the SQL)
data-sources [ID] [--schema] [--refresh] [--format table|json] | archive IDs | archive --cleanup | unarchive IDs | init [PATH] | update | login | guide (agent instructions for this version)
status: one live check of the stored key; never prompts, never prints the key. Exit codes: see `stmo-cli status --help`. Run it once per session instead of asking the user for REDASH_API_KEY.
query-api-key ID: prints that query's own Redash API key to stdout, one line. It is not your REDASH_API_KEY and only grants access to that one query; never write it to queries/ or any other file
dashboards discover|fetch SLUGS|deploy SLUGS [--all]|archive SLUGS|unarchive SLUGS
access list KIND IDS | access grant KIND IDS --user EMAIL | access revoke KIND IDS --user EMAIL: KIND is query or dashboard; grant and revoke change only edit access; EMAIL must match a Redash user exactly; only the owner or an admin can change access
snippets list|fetch [IDs] [--all]|deploy [IDs] [--all]|delete IDs

schedule IDs --interval SECS [--time HH:MM] [--day-of-week N] | schedule IDs --clear (writes YAML; run deploy to push)
deploy: no args = only queries that differ from the server-stored copy (no git needed); --all deploys regardless of differences
execute ID: deploys local .sql/.yaml first if it differs from the server-stored query, then always runs the up-to-date server copy
archive IDs: archives on server + deletes local | archive --cleanup: deletes local only for already-archived (does NOT archive on server)
dashboards: addressed by slug not ID; only favorited dashboards appear in dashboards discover

Files: queries/<id>.sql + .yaml (legacy queries/<id>-<slug>.* are migrated on fetch/deploy), dashboards/<id>-<slug>.yaml, snippets/<id>-<trigger>.sql + .yaml | query id=0 drafts use 0-<slug> and become ID-only after deploy
snippets: no archive concept in Redash — delete IDs removes on server + local files (irreversible, unlike archive)
Required YAML fields: id name data_source_id options.parameters(can be []) visualizations(can be [])
Slug from name: lowercase, non-alphanum→'-', collapse dashes (used for new query drafts and dashboards; e.g. "Mozilla's .rpm"→"mozilla-s-rpm")
enumOptions: use YAML multiline (|-), NOT escaped \n or deploy fails
Multi-value enum params require JSON array: --param channels='["release","beta"]'
Dynamic date tokens resolved client-side (tracked queries only): d_now/d_yesterday (date types); d_today/d_last_7_days/d_last_month/d_this_week/... (range types)
JSON export: stmo-cli execute ID --format json 2>/dev/null > data.json
"#;

fn print_llm_help() {
    print!("{LLM_HELP}");
}

fn base_url() -> String {
    std::env::var("REDASH_URL").unwrap_or_else(|_| "https://sql.telemetry.mozilla.org".to_string())
}

#[tokio::main]
async fn main() -> Result<()> {
    let version_checker = VersionChecker::new("stmo-cli", env!("CARGO_PKG_VERSION"))
        .with_update_command("stmo-cli update")
        .with_extra_notice("ACTION REQUIRED: stmo-cli is out of date. Update it before deploying.");
    version_checker.check_async();

    if is_llm_environment() && std::env::args().any(|arg| arg == "--help" || arg == "-h") {
        print_llm_help();
        version_checker.print_warning();
        return Ok(());
    }

    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) => {
            e.print()?;
            if e.kind() == clap::error::ErrorKind::DisplayVersion {
                version_checker.print_warning_sync();
            } else {
                version_checker.print_warning();
            }
            std::process::exit(e.exit_code());
        }
    };

    if let Commands::Init { path } = cli.command {
        let result = commands::init::init(path);
        version_checker.print_warning();
        return result;
    }

    if let Commands::Update = cli.command {
        let result = commands::update::update();
        version_checker.print_warning();
        return result;
    }

    if let Commands::Login = cli.command {
        let result = config::login();
        version_checker.print_warning();
        return result;
    }

    if let Commands::Guide = cli.command {
        print!("{}", commands::guide::guide(&Cli::command()));
        version_checker.print_warning();
        return Ok(());
    }

    if let Commands::Status = cli.command {
        let exit_code = commands::status::check_login(&base_url()).await?;
        version_checker.print_warning();
        std::process::exit(exit_code);
    }

    let api_key = config::resolve_api_key()?;
    let client = RedashClient::new(base_url(), &api_key)?;

    run_command(client, cli.command).await?;
    version_checker.print_warning();
    Ok(())
}

#[cfg(test)]
mod guide_prose_guard {
    use super::Cli;
    use clap::{Command, CommandFactory};

    const PROSE: &str = include_str!("commands/guide.md");

    fn is_word(token: &str) -> bool {
        !token.is_empty() && token.chars().all(|c| c.is_ascii_lowercase() || c == '-')
    }

    fn resolve_path(root: &Command, tokens: &[&str]) -> Result<Command, String> {
        let mut current = root.clone();
        for token in tokens.iter().take_while(|t| is_word(t)) {
            if current.get_subcommands().next().is_none() {
                break;
            }
            current = current
                .find_subcommand(token)
                .cloned()
                .ok_or_else(|| format!("no subcommand `{token}`"))?;
        }
        Ok(current)
    }

    fn check_flags(command: &Command, tokens: &[&str]) -> Result<(), String> {
        for flag in tokens.iter().filter(|t| t.starts_with("--")) {
            let name = flag.trim_start_matches("--").trim_end_matches(',');
            let known = command
                .get_arguments()
                .any(|arg| arg.get_long() == Some(name));
            if !known {
                return Err(format!("no flag `{flag}` on `{}`", command.get_name()));
            }
        }
        Ok(())
    }

    fn check_snippet(root: &Command, snippet: &str) -> Result<(), String> {
        let tokens: Vec<&str> = snippet.split_whitespace().skip(1).collect();
        let leaf = resolve_path(root, &tokens)?;
        check_flags(&leaf, &tokens)
    }

    fn stmo_snippets(prose: &str) -> Vec<&str> {
        prose
            .lines()
            .filter(|line| !line.starts_with("```"))
            .flat_map(|line| line.split('`').skip(1).step_by(2))
            .filter(|segment| segment.starts_with("stmo-cli "))
            .collect()
    }

    #[test]
    fn every_stmo_cli_snippet_in_guide_prose_resolves_to_real_command() {
        let root = Cli::command();
        let snippets = stmo_snippets(PROSE);

        assert_ne!(snippets, [] as [&str; 0]);
        for snippet in snippets {
            if let Err(problem) = check_snippet(&root, snippet) {
                panic!("guide.md snippet `{snippet}`: {problem}");
            }
        }
    }
}

#[cfg(test)]
mod llm_help_guard {
    use super::{Cli, LLM_HELP};
    use clap::CommandFactory;

    fn collect_names(cmd: &clap::Command, names: &mut Vec<String>) {
        for sub in cmd.get_subcommands() {
            names.push(sub.get_name().to_string());
            for arg in sub.get_arguments() {
                if let Some(long) = arg.get_long()
                    && long != "help"
                    && long != "version"
                {
                    names.push(format!("--{long}"));
                }
            }
            collect_names(sub, names);
        }
    }

    #[test]
    fn llm_help_mentions_every_subcommand_and_flag() {
        let cmd = Cli::command();
        let mut names = Vec::new();
        collect_names(&cmd, &mut names);

        let missing: Vec<&String> = names
            .iter()
            .filter(|name| !LLM_HELP.contains(name.as_str()))
            .collect();

        assert!(
            missing.is_empty(),
            "LLM_HELP is missing these subcommands/flags: {missing:?}\n\
             Update the LLM_HELP const in src/main.rs to document them."
        );
    }

    #[test]
    fn skill_defers_to_help_for_the_command_catalog() {
        let skill = include_str!("../.agents/skills/stmo/SKILL.md");
        assert!(
            skill.contains("stmo-cli --help"),
            "The canonical SKILL.md (.agents/skills/stmo/SKILL.md) must instruct running \
             `stmo-cli --help` for the command/flag catalog, so it stays version-matched \
             instead of restating (and drifting from) LLM_HELP."
        );
    }
}
