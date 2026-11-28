//! MTGSim binary: a thin dispatcher over the subcommands in `mtg_sim::cli`.

use clap::{Parser, Subcommand};
use mtg_sim::cli::{self, ReplayExportArgs, RunArgs};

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
}

#[derive(Subcommand, Debug)]
enum ReplayCommand {
    /// Write one game of a run folder as a .mtgr or .json replay file.
    Export(ReplayExportArgs),
}

fn main() {
    let result = match Cli::parse().command {
        Command::Run(args) => cli::run(*args),
        Command::Replay(ReplayCommand::Export(args)) => cli::replay_export(args),
    };
    if let Err(message) = result {
        eprintln!("error: {message}");
        std::process::exit(1);
    }
}
