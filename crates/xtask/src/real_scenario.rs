//! Runs a scenario with real cards from the local card database, to reproduce a report about a
//! real card. A `realcard "Name"` line loads that card under its name; the rest of the file is
//! an ordinary scenario. These files name real cards, so they are never committed.

use mtg_cards::CardDatabase;
use std::path::Path;

pub fn run_real_scenario(
    repo_root: &Path,
    path: &Path,
    db_path: Option<&Path>,
) -> anyhow::Result<()> {
    let db_file = db_path.map_or_else(|| repo_root.join(".cache/cards.sqlite"), Path::to_path_buf);
    if !db_file.exists() {
        anyhow::bail!("Card database not found at {}", db_file.display());
    }
    let db = CardDatabase::open(&db_file)?;
    db.prime_subtype_registry();

    let text = std::fs::read_to_string(path)?;
    let mut script = String::new();
    let mut cards = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("realcard ") else {
            script.push_str(line);
            script.push('\n');
            continue;
        };
        let name = rest.trim().trim_matches('"');
        let ids = db.find_by_name(name)?;
        let Some(oracle_id) = ids.first() else {
            anyhow::bail!("No card named '{name}' in the card database");
        };
        let (def, status) = db.get_or_parse_card_def(oracle_id)?;
        println!("{name}: {status:?}");
        cards.push((name.to_string(), def));
    }

    let cmds = mtg_scenario::parse_scenario(&script)?;
    mtg_scenario::run_scenario_commands_with_cards(cmds, cards)?;
    println!("Scenario passed: {}", path.display());
    Ok(())
}
