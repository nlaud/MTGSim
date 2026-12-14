use clap::{Parser, Subcommand};
use mtg_sim::cli::{self, BenchCheckArgs, ReplayExportArgs, RunArgs};

#[derive(Parser, Debug)]
#[command(
    name = "mtg-sim",
    version = mtg_core::ENGINE_VERSION,
    about = "Magic: The Gathering simulator",
    arg_required_else_help = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Play a batch of bot games and write statistics and replays.
    Run(Box<RunArgs>),
    /// Work with the replays of a run folder.
    #[command(subcommand)]
    Replay(ReplayCommand),
    /// Play a fixed release workload and fail when games per second fall below the budget.
    BenchCheck(BenchCheckArgs),
}

#[derive(Subcommand, Debug)]
enum ReplayCommand {
    /// Write one game of a run folder as a .mtgr or .json replay file.
    Export(ReplayExportArgs),
}

fn main() {
    if matches!(
        mtg_sim::stdio_bot::dispatch(),
        mtg_sim::stdio_bot::DispatchOutcome::RanStdioBot
    ) {
        return;
    }
    let result = match Cli::parse().command {
        Command::Run(args) => cli::run(*args),
        Command::Replay(ReplayCommand::Export(args)) => cli::replay_export(args),
        Command::BenchCheck(args) => cli::bench_check(args),
    };
    if let Err(message) = result {
        eprintln!("error: {message}");
        std::process::exit(1);
    }
}
