//! MTGSim binary.

use clap::{CommandFactory, Parser};

#[derive(Parser, Debug)]
#[command(
    name = "mtg-sim",
    version = mtg_core::ENGINE_VERSION,
    about = "Magic: The Gathering simulator"
)]
struct Cli {}

fn main() {
    if mtg_sim::stdio_bot::dispatch() {
        return;
    }
    if std::env::args_os().len() <= 1 {
        let mut cmd = Cli::command();
        let _ = cmd.print_help();
        println!();
        return;
    }
    let _cli = Cli::parse();
}
