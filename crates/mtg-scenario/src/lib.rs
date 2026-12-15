mod deck_check;
pub mod game_steps;
pub mod parser;
pub mod rules;
pub mod runner;
mod setup;

pub use parser::{ScenarioCmd, parse_scenario};
pub use rules::{
    RulesFile, RulesFileResult, RulesStep, RulesSuiteResult, RulesTest, StepKind, TestResult,
    TestStatus, parse_rules, parse_rules_file, run_rules_file, run_rules_suite,
    run_rules_with_cards,
};
pub use runner::{
    dump_board_state, execute_step, format_side_by_side, run_scenario_commands,
    run_scenario_commands_with_cards,
};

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
