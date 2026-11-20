pub mod parser;
pub mod runner;

pub use parser::{ScenarioCmd, parse_scenario};
pub use runner::run_scenario_commands;

use anyhow::Result;
use std::path::Path;

pub fn run_scenario_str(script: &str) -> Result<()> {
    let cmds = parse_scenario(script)?;
    run_scenario_commands(cmds)
}

pub fn run_scenario_file(path: &Path) -> Result<()> {
    let content = std::fs::read_to_string(path)?;
    run_scenario_str(&content)
}
