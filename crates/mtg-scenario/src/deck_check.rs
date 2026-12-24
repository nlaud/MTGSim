use crate::parser::{CardDefLine, ScenarioCmd};
use crate::setup::color_indicators;
use anyhow::{Result, anyhow};
use mtg_ir::mana::Color;
use std::collections::HashMap;

fn color_letter(color: Color) -> String {
    match color {
        Color::White => "W",
        Color::Blue => "U",
        Color::Black => "B",
        Color::Red => "R",
        Color::Green => "G",
    }
    .to_string()
}

pub(crate) fn check_format_deck(
    cards: &[&CardDefLine],
    multifaces: &[&ScenarioCmd],
    steps: &[&ScenarioCmd],
    seat: usize,
    format_name: &str,
    expected_legal: bool,
) -> Result<()> {
    let fk = mtg_cards::FormatKey::from_str_key(format_name)
        .ok_or_else(|| anyhow!("Unknown format '{format_name}'"))?;
    let db = mtg_cards::CardDatabase::open_in_memory()
        .map_err(|e| anyhow!("Failed to open in-memory card DB: {e}"))?;

    let mut cards_by_name: HashMap<String, &CardDefLine> = HashMap::new();
    for c in cards {
        cards_by_name.insert(c.name.clone(), c);
    }

    let color_indicators: HashMap<String, Vec<String>> = color_indicators(steps.iter().copied())
        .into_iter()
        .map(|(name, colors)| (name, colors.into_iter().map(color_letter).collect()))
        .collect();
    let mut not_legal_in: HashMap<String, Vec<String>> = HashMap::new();
    let mut commander_colors: Vec<String> = Vec::new();
    let mut deck_lines: Vec<String> = Vec::new();
    let mut commander_lines: Vec<String> = Vec::new();
    let mut sideboard_lines: Vec<String> = Vec::new();
    let mut companion_lines: Vec<String> = Vec::new();

    for cmd in steps {
        match cmd {
            ScenarioCmd::Option { name, value } => {
                if name == "not_legal_in"
                    && let Some((fmt, card_name)) = value.split_once('=')
                {
                    not_legal_in
                        .entry(card_name.trim().trim_matches('"').to_string())
                        .or_default()
                        .push(fmt.trim().to_ascii_lowercase());
                } else if name == "commander_color"
                    && let Some((s_str, col)) = value.split_once('=')
                    && s_str.trim().parse::<usize>().ok() == Some(seat)
                {
                    commander_colors.push(col.trim().to_string());
                }
            }
            ScenarioCmd::ZoneSetup {
                seat: z_seat,
                zone,
                items,
            } if *z_seat == seat => {
                let target = match zone.as_str() {
                    "commander" => Some(&mut commander_lines),
                    "deck" => Some(&mut deck_lines),
                    "sideboard" => Some(&mut sideboard_lines),
                    "companion" => Some(&mut companion_lines),
                    _ => None,
                };
                if let Some(buf) = target {
                    for item in items {
                        buf.push(format!("{} {}", item.qty, item.name));
                    }
                }
            }
            _ => {}
        }
    }

    let make_legalities = |card_name: &str| {
        let mut map = HashMap::new();
        let banned_or_not = not_legal_in.get(card_name);
        for fmt in [
            "standard",
            "pioneer",
            "modern",
            "legacy",
            "vintage",
            "commander",
            "brawl",
            "pauper",
        ] {
            let status = if banned_or_not.is_some_and(|list| list.iter().any(|f| f == fmt)) {
                "not_legal"
            } else {
                "legal"
            };
            map.insert(fmt.to_string(), status.to_string());
        }
        map
    };

    for (idx, c) in cards.iter().enumerate() {
        let oracle = c.oracle_text.as_deref().unwrap_or("").replace("\\n", "\n");
        let cols = color_indicators.get(&c.name).cloned().unwrap_or_default();
        let detail = mtg_cards::CardDetail {
            oracle_id: format!("scen-oracle-{idx}"),
            name: c.name.clone(),
            layout: "normal".to_string(),
            mana_cost: c.mana_cost.as_deref().unwrap_or("").to_string(),
            cmc: mana_value(c.mana_cost.as_deref())?,
            type_line: c.type_line.clone(),
            oracle_text: oracle,
            colors: cols,
            color_identity: Vec::new(),
            keywords: Vec::new(),
            legalities: make_legalities(&c.name),
            power: c.power.clone(),
            toughness: c.toughness.clone(),
            loyalty: c.loyalty.clone(),
            defense: c.defense.clone(),
            default_printing_id: format!("scen-print-{idx}"),
            faces: Vec::new(),
            rulings: Vec::new(),
        };
        db.insert_card_detail(&detail)
            .map_err(|e| anyhow!("Failed to insert card '{}': {e}", c.name))?;
    }

    for (idx, mf) in multifaces.iter().enumerate() {
        if let ScenarioCmd::MultiFace {
            layout,
            name,
            faces,
        } = mf
        {
            let mut combined_colors = color_indicators.get(name).cloned().unwrap_or_default();
            let mut face_records = Vec::new();
            let mut front_type_line = String::new();
            for (f_idx, f_name) in faces.iter().enumerate() {
                let c = cards_by_name
                    .get(f_name)
                    .ok_or_else(|| anyhow!("Face '{f_name}' of '{name}' is not defined"))?;
                if f_idx == 0 {
                    front_type_line = c.type_line.clone();
                }
                if let Some(f_cols) = color_indicators.get(f_name) {
                    for col in f_cols {
                        if !combined_colors.contains(col) {
                            combined_colors.push(col.clone());
                        }
                    }
                }
                let oracle = c.oracle_text.as_deref().unwrap_or("").replace("\\n", "\n");
                face_records.push(mtg_cards::CardFaceRecord {
                    face_index: f_idx as u32,
                    name: c.name.clone(),
                    mana_cost: c.mana_cost.as_deref().unwrap_or("").to_string(),
                    type_line: c.type_line.clone(),
                    oracle_text: oracle,
                    power: c.power.clone(),
                    toughness: c.toughness.clone(),
                    loyalty: c.loyalty.clone(),
                    defense: c.defense.clone(),
                    color_indicator: color_indicators.get(f_name).cloned().unwrap_or_default(),
                });
            }
            let mf_id = format!("scen-mf-{idx}");
            let detail = mtg_cards::CardDetail {
                oracle_id: mf_id.clone(),
                name: name.clone(),
                layout: layout.clone(),
                mana_cost: String::new(),
                cmc: 0.0,
                type_line: front_type_line,
                oracle_text: String::new(),
                colors: combined_colors,
                color_identity: Vec::new(),
                keywords: Vec::new(),
                legalities: make_legalities(name),
                power: None,
                toughness: None,
                loyalty: None,
                defense: None,
                default_printing_id: format!("print-{mf_id}"),
                faces: face_records,
                rulings: Vec::new(),
            };
            db.insert_card_detail(&detail)
                .map_err(|e| anyhow!("Failed to insert multiface '{name}': {e}"))?;
        }
    }

    let mut raw_deck = String::new();
    if !commander_lines.is_empty() {
        raw_deck.push_str("Commander\n");
        for l in &commander_lines {
            raw_deck.push_str(l);
            raw_deck.push('\n');
        }
    }
    if !companion_lines.is_empty() {
        raw_deck.push_str("Companion\n");
        for l in &companion_lines {
            raw_deck.push_str(l);
            raw_deck.push('\n');
        }
    }
    if !deck_lines.is_empty() {
        raw_deck.push_str("Deck\n");
        for l in &deck_lines {
            raw_deck.push_str(l);
            raw_deck.push('\n');
        }
    }
    if !sideboard_lines.is_empty() {
        raw_deck.push_str("Sideboard\n");
        for l in &sideboard_lines {
            raw_deck.push_str(l);
            raw_deck.push('\n');
        }
    }

    let parsed = mtg_cards::parse_decklist(&raw_deck);
    if !parsed.errors.is_empty() {
        return Err(anyhow!("Decklist parse errors: {:?}", parsed.errors));
    }
    let chosen_refs: Vec<&str> = commander_colors.iter().map(String::as_str).collect();
    let report = mtg_cards::validate_deck_with(
        &parsed,
        fk,
        Some(&db),
        &mtg_cards::DeckChecks {
            commander_colors: &chosen_refs,
            ..Default::default()
        },
    );
    let actual_legal = report.problems.is_empty()
        && report.totals.illegal_count == 0
        && report.totals.unknown_count == 0;
    if actual_legal != expected_legal {
        let msgs: Vec<String> = report.problems.iter().map(|p| p.message.clone()).collect();
        return Err(anyhow!(
            "Seat {seat} {format_name} deck: expected legal={expected_legal}, got legal={actual_legal}; problems: {}",
            msgs.join("; ")
        ));
    }
    Ok(())
}

fn mana_value(cost: Option<&str>) -> Result<f64> {
    let parsed = mtg_text::mana::parse_mana_cost(cost.unwrap_or_default())
        .map_err(|e| anyhow!("Failed to read the mana cost: {e}"))?;
    Ok(parsed.map_or(0.0, |cost| f64::from(cost.mana_value())))
}
