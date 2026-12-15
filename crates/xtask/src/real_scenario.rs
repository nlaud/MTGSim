use mtg_cards::CardDatabase;
use std::path::Path;

pub fn run_real_scenario(
    repo_root: &Path,
    path: &Path,
    db_path: Option<&Path>,
    show_ir: bool,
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
        if show_ir {
            println!("{:#?}", def.face.abilities);
        }
        cards.push((name.to_string(), def));
    }

    if !script
        .lines()
        .any(|line| line.trim_start().starts_with("test \""))
    {
        let cmds = mtg_scenario::parse_scenario(&script)?;
        mtg_scenario::run_scenario_commands_with_cards(cmds, cards)?;
        println!("Scenario passed: {}", path.display());
        return Ok(());
    }

    let rules = mtg_scenario::parse_rules(&script, path.to_path_buf())?;
    let mut failed = 0;
    for result in mtg_scenario::run_rules_with_cards(&rules, &cards)? {
        match result.status {
            mtg_scenario::TestStatus::Failed {
                error,
                line_num,
                step_text,
                side_by_side,
                board_state,
            } => {
                failed += 1;
                println!(
                    "FAIL {} (line {line_num}: {step_text})
{error}
{side_by_side}
{board_state}",
                    result.name
                );
            }
            status => println!("{status:?} {}", result.name),
        }
    }
    if failed > 0 {
        anyhow::bail!("{failed} test(s) failed in {}", path.display());
    }
    Ok(())
}
