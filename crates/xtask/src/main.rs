use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};

mod card_smoke;
mod cards_update;
mod content_check;
mod ir_lint;
mod ir_snapshot;
mod oracle_text_check;
mod parse_audit;
mod parse_coverage;
mod real_scenario;
mod rules;
mod rules_coverage;
mod smoke_groups;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("xtask crate must live in <root>/crates/xtask")
        .to_path_buf()
}

#[derive(Parser, Debug)]
#[command(name = "xtask", about = "MTGSim automation tasks")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Validates tracked repository files against content restrictions
    ContentCheck,

    /// Evaluates parser coverage over all cards in the local SQLite database
    ParseCoverage {
        /// Print up to five example cards whose unparsed span equals this text
        #[arg(long)]
        sample: Option<String>,

        /// Path to the SQLite card database (defaults to <repo_root>/.cache/cards.sqlite)
        #[arg(long)]
        db: Option<PathBuf>,

        /// Filter cards first printed in this set code
        #[arg(long)]
        set: Option<String>,

        /// Path to write coverage report as JSON (defaults to .cache/coverage/ directory)
        #[arg(long)]
        json: Option<PathBuf>,

        /// Compare coverage against a previous JSON baseline report
        #[arg(long)]
        compare: Option<PathBuf>,

        /// Inspect all decks in data/decks and report flagged distinct cards and reasons
        #[arg(long)]
        decks: bool,

        /// Filter unparsed gaps by grammar module: trigger, condition, effect, static_ability, cost,
        /// replacement, object_phrase or layout
        #[arg(long)]
        module: Option<String>,
    },

    /// Renders the IR of every supported card back to text and reports Oracle clauses it misses
    ParseAudit {
        /// Print example clauses for every mismatch pattern that contains this text
        #[arg(long)]
        sample: Option<String>,

        /// Print the Oracle text, rendered IR, mismatches and IR of the card with this name
        #[arg(long)]
        card: Option<String>,

        /// Path to the SQLite card database (defaults to <repo_root>/.cache/cards.sqlite)
        #[arg(long)]
        db: Option<PathBuf>,
    },

    /// Downloads and imports Scryfall card data into local SQLite database
    CardsUpdate {
        /// Optional API base URL (for pointing at fake Scryfall server in tests)
        #[arg(long)]
        api_base: Option<String>,
    },

    /// Downloads the latest Comprehensive Rules and prints diff against earlier version
    RulesUpdate {
        /// Optional URL to download directly instead of scraping the rules page
        #[arg(long)]
        url: Option<String>,
    },

    /// Diffs two local Comprehensive Rules files and reports added/removed/changed rules
    RulesDiff {
        /// Path to the older rules text file
        old: PathBuf,

        /// Path to the newer rules text file
        new: PathBuf,
    },

    /// Runs rules tests with an optional rule prefix filter (e.g. 702.19 or 5)
    RulesTest {
        /// Rule number prefix to run (e.g. "702.19" or "5")
        prefix: Option<String>,
        /// The folder of test files to run instead of tests/rules
        #[arg(long)]
        dir: Option<PathBuf>,
    },

    /// Evaluates rules coverage against local Comprehensive Rules text and tests/rules/manifest.toml
    RulesCoverage {
        /// Optional section to filter (e.g. "100" or "702")
        #[arg(long)]
        section: Option<String>,

        /// Optional path to write coverage report as JSON
        #[arg(long)]
        json: Option<PathBuf>,

        /// Automatically update manifest.toml tested/pending statuses based on .rules files
        #[arg(long)]
        fix: bool,
    },

    /// Runs smoke test over cards in local SQLite database
    CardSmoke {
        /// Path to the SQLite card database (defaults to <repo_root>/.cache/cards.sqlite)
        #[arg(long)]
        db: Option<PathBuf>,

        /// Limit the number of cards to test
        #[arg(long)]
        limit: Option<usize>,

        /// Specific card name to test. Named more than once, the cards meet in one game
        #[arg(long)]
        card: Vec<String>,

        /// Play this many games, each with two or three random cards that touch each other
        #[arg(long, value_name = "GAMES", conflicts_with = "card")]
        together: Option<usize>,

        /// Start no new game after this many seconds
        #[arg(long, value_name = "SECONDS")]
        time_limit: Option<u64>,

        /// Number of games played at the same time (defaults to the number of cores)
        #[arg(long)]
        threads: Option<usize>,

        /// Random seed for game setup and decisions
        #[arg(long, default_value_t = 42)]
        seed: u64,

        /// Number of decision steps to play per card
        #[arg(long, default_value_t = 30)]
        steps: usize,

        /// Write ability activity JSON report under target/ and print a summary
        #[arg(
            long,
            value_name = "PATH",
            num_args = 0..=1,
            default_missing_value = "target/card-smoke-activity.json"
        )]
        activity_report: Option<PathBuf>,
        /// Compare every Nth step with the same step played with every pile split into single
        /// objects (0 turns the comparison off)
        #[arg(long, default_value_t = 4)]
        pile_check_every: usize,
    },

    /// Runs a scenario file in which `realcard "Name"` lines load real cards from the local card
    /// database. Such a file names real cards, so it stays outside the repository.
    RealScenario {
        /// The scenario file
        path: PathBuf,

        /// Path to the SQLite card database (defaults to <repo_root>/.cache/cards.sqlite)
        #[arg(long)]
        db: Option<PathBuf>,

        /// Print the parsed abilities of each real card
        #[arg(long)]
        ir: bool,
    },

    /// Lints the IR of every supported card for references and abilities the engine cannot honor
    IrLint {
        /// Path to the SQLite card database (defaults to <repo_root>/.cache/cards.sqlite)
        #[arg(long)]
        db: Option<PathBuf>,

        /// Fail only on oracle id and lint pairs that this baseline file does not list
        #[arg(long)]
        baseline: Option<PathBuf>,

        /// Rewrite the baseline file from the current findings instead of comparing
        #[arg(long, requires = "baseline")]
        update_baseline: bool,

        /// Print the count of each lint kind and no individual finding
        #[arg(long)]
        summary: bool,
    },

    /// Verifies or updates the committed IR snapshot of all supported cards
    IrSnapshot {
        /// Update the snapshot file on disk instead of verifying against it
        #[arg(long)]
        update: bool,

        /// Path to the SQLite card database (defaults to <repo_root>/.cache/cards.sqlite)
        #[arg(long)]
        db: Option<PathBuf>,
    },
}

const STACK_BYTES: usize = 16 * 1024 * 1024;

fn main() -> anyhow::Result<()> {
    std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(run)?
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

fn run() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::ContentCheck => {
            content_check::run_content_check(&repo_root())?;
        }
        Commands::ParseCoverage {
            sample,
            db,
            set,
            json,
            compare,
            decks,
            module,
        } => {
            let args = parse_coverage::CoverageCliArgs {
                sample: sample.as_deref(),
                db_override: db.as_deref(),
                set: set.as_deref(),
                json_path: json.as_deref(),
                compare_path: compare.as_deref(),
                decks,
                module: module.as_deref(),
            };
            parse_coverage::run_parse_coverage(&repo_root(), args)?;
        }
        Commands::ParseAudit { sample, card, db } => {
            parse_audit::run_parse_audit(
                &repo_root(),
                db.as_deref(),
                sample.as_deref(),
                card.as_deref(),
            )?;
        }
        Commands::CardsUpdate { api_base } => {
            cards_update::run_cards_update(&repo_root(), api_base.as_deref())?;
        }
        Commands::RulesUpdate { url } => {
            rules::run_rules_update(&repo_root(), url.as_deref())?;
        }
        Commands::RulesDiff { old, new } => {
            rules::run_rules_diff(&old, &new)?;
        }
        Commands::RulesTest { prefix, dir } => {
            let dir = dir.unwrap_or_else(|| repo_root().join("tests/rules"));
            rules::run_rules_test(&dir, prefix.as_deref())?;
        }
        Commands::RulesCoverage { section, json, fix } => {
            rules_coverage::run_rules_coverage(
                &repo_root(),
                section.as_deref(),
                json.as_deref(),
                fix,
            )?;
        }
        Commands::CardSmoke {
            db,
            limit,
            card,
            together,
            time_limit,
            threads,
            seed,
            steps,
            activity_report,
            pile_check_every,
        } => {
            card_smoke::run_card_smoke(
                &repo_root(),
                db.as_deref(),
                card_smoke::SmokeOptions {
                    limit,
                    card_names: &card,
                    together,
                    time_limit: time_limit.map(std::time::Duration::from_secs),
                    threads,
                    seed,
                    steps,
                    activity_report_path: activity_report.as_deref(),
                    pile_check_every,
                },
            )?;
        }
        Commands::RealScenario { path, db, ir } => {
            real_scenario::run_real_scenario(&repo_root(), &path, db.as_deref(), ir)?;
        }
        Commands::IrLint {
            db,
            baseline,
            update_baseline,
            summary,
        } => {
            ir_lint::run_ir_lint(
                &repo_root(),
                db.as_deref(),
                baseline.as_deref(),
                update_baseline,
                summary,
            )?;
        }
        Commands::IrSnapshot { update, db } => {
            ir_snapshot::run_ir_snapshot(&repo_root(), db.as_deref(), update)?;
        }
    }

    Ok(())
}
