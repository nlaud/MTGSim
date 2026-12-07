//! Parser from card text and Oracle text to mtg-ir CardFace.

#![allow(clippy::collapsible_if, clippy::large_enum_variant)]

pub mod ast;
pub mod audit;
pub mod error;
pub mod grammar;
pub mod lower;
pub mod mana;
pub mod normalize;
pub mod registry;
pub mod tokenize;
pub mod type_line;

pub use error::ParseError;
pub use mana::parse_mana_cost;
pub use normalize::normalize_oracle_text;
pub use type_line::{ParsedTypeLine, parse_type_line};

// Backwards-compatible re-exports for existing tests and call sites
pub use grammar::{
    parse_costs as parse_cost, parse_line as parse_oracle_line, parse_noun_phrase, parse_sentence,
    try_parse_keyword_line as parse_keyword_line,
};

use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::PlayerRef;
use mtg_ir::{Ability, CardFace};

/// How many modes a "choose ..." header allows.
fn parse_mode_selection(words: &[&str]) -> Option<mtg_ir::mode::ModeSelection> {
    use mtg_ir::mode::ModeSelection;
    let count = |w: &str| -> Option<usize> {
        tokenize::Token::Word(w.to_string())
            .as_amount()
            .and_then(|n| usize::try_from(n).ok())
    };
    match words {
        ["one", "or", "both"] => Some(ModeSelection::OneOrBoth),
        ["one", "or", "more"] => Some(ModeSelection::OneOrMore),
        ["any", "number"] => Some(ModeSelection::AnyNumber),
        ["up", "to", n] => count(n).map(ModeSelection::UpTo),
        [n, "or", "more"] => count(n).map(ModeSelection::AtLeast),
        [n] => count(n).map(ModeSelection::Exact),
        _ => None,
    }
}

type ModalHeader = (
    mtg_ir::mode::ModeSelection,
    Option<mtg_ir::mode::ModeSelection>,
    String,
);

/// Reads a modal header line ("Choose one -", "Choose one. If ~ was kicked, choose any number
/// instead."). Returns the selection, the selection when kicked, and any mode text written on
/// the same line. A line that starts like a modal header but says more is an error.
fn parse_modal_header(line: &str) -> Result<Option<ModalHeader>, ParseError> {
    let lower = line.to_lowercase();
    let Some(rest) = lower.strip_prefix("choose ") else {
        return Ok(None);
    };
    let (head, inline) = match rest.split_once(" - ") {
        Some((h, i)) => (h.trim(), line[line.len() - i.len()..].trim().to_string()),
        None => (rest.trim_end_matches(['-', ' ']), String::new()),
    };
    // "choose one. if ~ was kicked, choose any number instead."
    let (main, kicked) = match head.split_once(". if ~ was kicked, choose ") {
        Some((m, k)) => (
            m,
            Some(k.trim_end_matches('.').trim_end_matches(" instead")),
        ),
        None => (head.trim_end_matches('.'), None),
    };
    let words: Vec<&str> = main.split_whitespace().collect();
    let Some(selection) = parse_mode_selection(&words) else {
        return Ok(None);
    };
    let kicked_selection = match kicked {
        Some(k) => {
            let kw: Vec<&str> = k.split_whitespace().collect();
            Some(parse_mode_selection(&kw).ok_or_else(|| ParseError::Unparsed(line.to_string()))?)
        }
        None => None,
    };
    Ok(Some((selection, kicked_selection, inline)))
}

/// Parses one bullet of a modal spell. The whole bullet must become effects.
fn parse_mode(text: &str) -> Result<mtg_ir::mode::Mode, ParseError> {
    let tokens = tokenize::tokenize(text);
    let mut stream = grammar::TokenStream::new(&tokens, text);
    let mut additional = Vec::new();
    let parsed = grammar::parse_line(&mut stream, &mut additional)?;
    ensure_line_consumed(&mut stream)?;
    let Some(ast) = parsed else {
        return Err(ParseError::Unparsed(text.to_string()));
    };
    if !additional.is_empty() {
        return Err(ParseError::Unparsed(text.to_string()));
    }
    let mut effects = Vec::new();
    let mut targets = Vec::new();
    for a in ast.flatten() {
        let mut dummy_costs = Vec::new();
        match lower::lower_ability(&a, &mut dummy_costs)? {
            Ability::Spell(effs) => {
                for eff in effs {
                    if let Some(spec) = eff.target_spec() {
                        targets.push(spec.clone());
                    }
                    effects.push(eff);
                }
            }
            _ => return Err(ParseError::Unparsed(text.to_string())),
        }
    }
    if effects.is_empty() {
        return Err(ParseError::Unparsed(text.to_string()));
    }
    Ok(mtg_ir::mode::Mode {
        description: text.to_string(),
        effects,
        targets,
    })
}

/// Fails when a line was only partly turned into IR: every token must be accounted for.
/// Trailing periods are the only tokens that carry no rules meaning.
fn ensure_line_consumed(stream: &mut grammar::TokenStream) -> Result<(), ParseError> {
    while stream.peek_token() == Some(&tokenize::Token::Period) {
        stream.next();
    }
    if stream.has_more() {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    Ok(())
}

/// Parses a prototype characteristic line ("Prototype {cost} - P/T").
pub fn parse_prototype_line(line: &str) -> Option<(ManaCost, i32, i32)> {
    let s = line.trim();
    let lower = s.to_ascii_lowercase();
    if !lower.starts_with("prototype ") {
        return None;
    }
    let rest = s["prototype ".len()..].trim();
    let brace_end = rest.rfind('}')?;
    let cost_str = &rest[..=brace_end];
    let pt_str = rest[brace_end + 1..].trim();
    let pt_part = pt_str
        .trim_start_matches(|c: char| c == '-' || c as u32 == 0x2013 || c as u32 == 0x2014)
        .trim();
    let (p_str, t_str) = pt_part.split_once('/')?;
    let power = p_str.trim().parse::<i32>().ok()?;
    let toughness = t_str.trim().parse::<i32>().ok()?;
    let cost = crate::mana::parse_mana_cost(cost_str)
        .ok()?
        .unwrap_or_default();
    Some((cost, power, toughness))
}

/// Returns true if the line is a recognized deck-building ability (rules 702.124, 702.139, 903.3, 903.5b).
/// Deck-building abilities have no in-game effect; they govern deck construction only.
pub fn is_deckbuilding_ability_line(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }
    let without_paren = if let Some(idx) = trimmed.find('(') {
        trimmed[..idx].trim()
    } else {
        trimmed
    };
    let lower = without_paren.to_ascii_lowercase();
    let cleaned = lower.strip_suffix('.').unwrap_or(&lower).trim();

    if cleaned == "partner" {
        return true;
    }
    if cleaned.starts_with("partner with ") {
        return true;
    }
    if cleaned.starts_with("partner -")
        || cleaned.starts_with("partner-")
        || cleaned.starts_with("partner \u{2014}")
        || cleaned == "friends forever"
        || cleaned.starts_with("friends forever")
        || cleaned == "character select"
        || cleaned.starts_with("character select")
    {
        return true;
    }
    if cleaned == "choose a background" {
        return true;
    }
    if cleaned == "doctor's companion" {
        return true;
    }
    if cleaned.ends_with("can be your commander") {
        return true;
    }
    if cleaned.starts_with("a deck can have any number of cards named ") {
        return true;
    }
    if cleaned.starts_with("companion -")
        || cleaned.starts_with("companion-")
        || cleaned.starts_with("companion \u{2014}")
    {
        return true;
    }

    false
}

/// Parses card fields into a typed `CardFace`.
#[allow(clippy::too_many_arguments)]
pub fn parse_card(
    name: &str,
    mana_cost: Option<&str>,
    type_line: &str,
    oracle_text: Option<&str>,
    power: Option<&str>,
    toughness: Option<&str>,
    loyalty: Option<&str>,
    defense: Option<&str>,
) -> Result<CardFace, ParseError> {
    if type_line.contains("//")
        || mana_cost.is_some_and(|c| c.contains("//"))
        || name.contains("//")
    {
        let faces = parse_card_faces(
            name,
            mana_cost,
            type_line,
            oracle_text,
            power,
            toughness,
            loyalty,
            defense,
        )?;
        if faces.len() >= 2 {
            let is_split = faces.iter().all(|f| f.is_instant() || f.is_sorcery());
            if is_split {
                return Ok(CardFace::combine_split(&faces[0], &faces[1]));
            }
        }
        return Ok(faces
            .into_iter()
            .next()
            .unwrap_or_else(|| CardFace::inert(name)));
    }

    parse_single_face(
        name,
        mana_cost,
        type_line,
        oracle_text,
        power,
        toughness,
        loyalty,
        defense,
    )
}

/// Parses multi-face card fields into individual `CardFace`s.
#[allow(clippy::too_many_arguments)]
pub fn parse_card_faces(
    name: &str,
    mana_cost: Option<&str>,
    type_line: &str,
    oracle_text: Option<&str>,
    power: Option<&str>,
    toughness: Option<&str>,
    loyalty: Option<&str>,
    defense: Option<&str>,
) -> Result<Vec<CardFace>, ParseError> {
    if !type_line.contains("//")
        && !mana_cost.is_some_and(|c| c.contains("//"))
        && !name.contains("//")
    {
        // The prototype line carries reminder text, which normalization strips.
        let proto_info = oracle_text.and_then(|t| {
            let normalized = normalize_oracle_text(t, name);
            for l in normalized.lines() {
                if let Some(res) = parse_prototype_line(l.trim()) {
                    return Some(res);
                }
            }
            None
        });

        let face = parse_single_face(
            name,
            mana_cost,
            type_line,
            oracle_text,
            power,
            toughness,
            loyalty,
            defense,
        )?;

        if let Some((proto_cost, proto_power, proto_toughness)) = proto_info {
            let mut proto_face = face.clone();
            proto_face.name = format!("{} (Prototype)", face.name);
            proto_face.mana_cost = Some(proto_cost);
            proto_face.power = Some(proto_power);
            proto_face.toughness = Some(proto_toughness);
            return Ok(vec![face, proto_face]);
        }

        return Ok(vec![face]);
    }

    let names: Vec<&str> = name.split("//").map(str::trim).collect();
    let num_faces = names.len().max(2);

    let split_costs: Vec<Option<&str>> = match mana_cost {
        Some(c) => c
            .split("//")
            .map(|s| {
                let s = s.trim();
                if s.is_empty() { None } else { Some(s) }
            })
            .collect(),
        None => Vec::new(),
    };

    let split_types: Vec<&str> = type_line.split("//").map(str::trim).collect();

    let split_texts: Vec<Option<&str>> = match oracle_text {
        Some(t) => {
            let parts: Vec<&str> = if t.contains("\n//\n") {
                t.split("\n//\n").map(str::trim).collect()
            } else if t.contains("\n----\n") {
                t.split("\n----\n").map(str::trim).collect()
            } else if t.contains("//") {
                t.split("//").map(str::trim).collect()
            } else {
                vec![t.trim()]
            };
            parts
                .into_iter()
                .map(|s| if s.is_empty() { None } else { Some(s) })
                .collect()
        }
        None => Vec::new(),
    };

    let split_powers: Vec<Option<&str>> = match power {
        Some(p) => p
            .split("//")
            .map(|s| {
                let s = s.trim();
                if s.is_empty() { None } else { Some(s) }
            })
            .collect(),
        None => Vec::new(),
    };

    let split_toughnesses: Vec<Option<&str>> = match toughness {
        Some(t) => t
            .split("//")
            .map(|s| {
                let s = s.trim();
                if s.is_empty() { None } else { Some(s) }
            })
            .collect(),
        None => Vec::new(),
    };

    let split_loyalties: Vec<Option<&str>> = match loyalty {
        Some(l) => l
            .split("//")
            .map(|s| {
                let s = s.trim();
                if s.is_empty() { None } else { Some(s) }
            })
            .collect(),
        None => Vec::new(),
    };

    let split_defenses: Vec<Option<&str>> = match defense {
        Some(d) => d
            .split("//")
            .map(|s| {
                let s = s.trim();
                if s.is_empty() { None } else { Some(s) }
            })
            .collect(),
        None => Vec::new(),
    };

    let mut faces = Vec::new();
    for i in 0..num_faces {
        let face_name = names.get(i).copied().unwrap_or(name);
        let face_cost = split_costs.get(i).copied().flatten();
        let face_type = split_types.get(i).copied().unwrap_or(type_line);
        let face_text = split_texts.get(i).copied().flatten();
        let face_p = split_powers.get(i).copied().flatten();
        let face_t = split_toughnesses.get(i).copied().flatten();
        let face_l = split_loyalties.get(i).copied().flatten();
        let face_d = split_defenses.get(i).copied().flatten();

        let face = parse_single_face(
            face_name, face_cost, face_type, face_text, face_p, face_t, face_l, face_d,
        )?;
        faces.push(face);
    }

    Ok(faces)
}

/// Parses a single card face into a typed `CardFace`.
#[allow(clippy::too_many_arguments)]
pub fn parse_single_face(
    name: &str,
    mana_cost: Option<&str>,
    type_line: &str,
    oracle_text: Option<&str>,
    power: Option<&str>,
    toughness: Option<&str>,
    loyalty: Option<&str>,
    defense: Option<&str>,
) -> Result<CardFace, ParseError> {
    let parsed_cost = match mana_cost {
        Some(s) => parse_mana_cost(s)?,
        None => None,
    };

    let parsed_types = parse_type_line(type_line)?;

    let parsed_power = match power {
        Some(s) if !s.trim().is_empty() => {
            if s.trim() == "*" {
                Some(0)
            } else {
                let p = s.trim().parse::<i32>().map_err(|_| {
                    ParseError::InvalidPowerToughness(format!("Non-integer power: '{s}'"))
                })?;
                Some(p)
            }
        }
        _ => None,
    };

    let parsed_toughness = match toughness {
        Some(s) if !s.trim().is_empty() => {
            if s.trim() == "*" {
                Some(0)
            } else {
                let t = s.trim().parse::<i32>().map_err(|_| {
                    ParseError::InvalidPowerToughness(format!("Non-integer toughness: '{s}'"))
                })?;
                Some(t)
            }
        }
        _ => None,
    };

    let parsed_loyalty = match loyalty {
        Some(s) if !s.trim().is_empty() => {
            let l = s
                .trim()
                .parse::<i32>()
                .map_err(|_| ParseError::Unparsed(format!("Non-integer loyalty: '{s}'")))?;
            Some(l)
        }
        _ => None,
    };

    let parsed_defense = match defense {
        Some(s) if !s.trim().is_empty() => {
            let d = s
                .trim()
                .parse::<i32>()
                .map_err(|_| ParseError::Unparsed(format!("Non-integer defense: '{s}'")))?;
            Some(d)
        }
        _ => None,
    };

    if parsed_types.card_types.contains(&CardType::Dungeon) {
        return Ok(CardFace {
            name: name.to_string(),
            mana_cost: parsed_cost,
            card_types: parsed_types.card_types,
            supertypes: parsed_types.supertypes,
            subtypes: parsed_types.subtypes,
            rooms: parse_dungeon_rooms(oracle_text.unwrap_or_default())?,
            ..CardFace::default()
        });
    }

    let mut keywords: Vec<KeywordId> = Vec::new();
    let mut abilities: Vec<Ability> = Vec::new();
    // The text line each run of abilities came from, as (index of its first ability, line).
    let mut line_starts: Vec<(usize, String)> = Vec::new();
    let mut additional_costs: Vec<Cost> = Vec::new();
    let mut enchant_filter = None;

    // Basic land intrinsic mana ability (rule 305.6)
    if parsed_types.card_types.contains(&CardType::Land) {
        for sub in &parsed_types.subtypes {
            let lower = sub.to_lowercase();
            let produced = if lower.ends_with("plains") {
                Some(ManaCost {
                    white: 1,
                    ..Default::default()
                })
            } else if lower.ends_with("island") {
                Some(ManaCost {
                    blue: 1,
                    ..Default::default()
                })
            } else if lower.ends_with("swamp") {
                Some(ManaCost {
                    black: 1,
                    ..Default::default()
                })
            } else if lower.ends_with("mountain") {
                Some(ManaCost {
                    red: 1,
                    ..Default::default()
                })
            } else if lower.ends_with("forest") {
                Some(ManaCost {
                    green: 1,
                    ..Default::default()
                })
            } else {
                None
            };

            if let Some(cost) = produced {
                abilities.push(Ability::Activated {
                    costs: vec![Cost::Tap],
                    effects: vec![Effect::AddMana {
                        player: PlayerRef::You,
                        mana: ManaProduction::Fixed(cost),
                    }],
                    is_mana_ability: true,
                    restrictions: Vec::new(),
                });
            }
        }
    }

    let _x_guard = lower::enter_card(parsed_cost.as_ref().is_some_and(|c| c.x > 0));

    // Parse Oracle text if present
    if let Some(text) = oracle_text {
        // Step 1: Normalize (strip reminder text, replace card name and self references across ALL abilities)
        let normalized = normalize_oracle_text(text, name);

        let mut lines = normalized.lines().peekable();
        while let Some(raw_line) = lines.next() {
            let line = raw_line.trim();
            if line.is_empty()
                || parse_prototype_line(line).is_some()
                || is_deckbuilding_ability_line(line)
            {
                continue;
            }
            line_starts.push((abilities.len(), line.to_string()));

            if let Some((selection, kicked_selection, inline)) = parse_modal_header(line)? {
                let mut mode_texts: Vec<String> = Vec::new();
                for part in inline.split("; or ") {
                    let p = part.trim().trim_start_matches(['•', '*', '-', ' ']);
                    if !p.is_empty() {
                        mode_texts.push(p.to_string());
                    }
                }
                while let Some(&next_line) = lines.peek() {
                    let trimmed = next_line.trim();
                    if trimmed.starts_with('•')
                        || trimmed.starts_with('*')
                        || (trimmed.starts_with('-') && !trimmed.starts_with("--"))
                    {
                        let mode_text = trimmed.trim_start_matches(['•', '*', '-', ' ']).trim();
                        mode_texts.push(mode_text.to_string());
                        lines.next();
                    } else {
                        break;
                    }
                }
                if mode_texts.len() < 2 {
                    return Err(ParseError::Unparsed(line.to_string()));
                }
                let mut modes = Vec::new();
                for m_text in mode_texts {
                    modes.push(parse_mode(&m_text)?);
                }
                abilities.push(Ability::Spell(vec![Effect::Modal(mtg_ir::mode::Modes {
                    selection,
                    kicked_selection,
                    modes,
                })]));
                continue;
            }

            // Step 2: Tokenize
            let tokens = tokenize::tokenize(line);
            if tokens.is_empty() {
                continue;
            }

            let mut stream = grammar::TokenStream::new(&tokens, line);

            // Check if entire line is a keyword line (e.g. "Flying, first strike, vigilance")
            if let Some(kws) = grammar::try_parse_keyword_line(&mut stream) {
                for kw in kws {
                    if !keywords.contains(&kw) {
                        keywords.push(kw);
                    }
                    abilities.push(Ability::Keyword(kw));
                }
                continue;
            }

            // Step 3: Parse to AST with grammar
            let mut line_additional = Vec::new();
            let parsed_ab = grammar::parse_line(&mut stream, &mut line_additional)?;
            ensure_line_consumed(&mut stream)?;
            for c in line_additional {
                let mut dummy_ctx = lower::LoweringContext::new();
                additional_costs.push(lower::lower_cost(&c, &mut dummy_ctx)?);
            }

            if let Some(ast) = parsed_ab {
                // Step 4: Lower AST to IR with reference resolver
                for a in ast.flatten() {
                    if let ast::AbilityAst::Enchant(np) = a {
                        let filter = lower::lower_filter(&np)?;
                        enchant_filter = Some(filter);
                    } else {
                        let ab = lower::lower_ability(&a, &mut additional_costs)?;
                        if let Ability::Keyword(kw) = ab
                            && !keywords.contains(&kw)
                        {
                            keywords.push(kw);
                        }
                        abilities.push(ab);
                    }
                }
            }
        }
    }

    let mut real_additional = Vec::new();
    let mut alternative_costs = Vec::new();
    for c in additional_costs {
        match c {
            Cost::Flashback(mc) => alternative_costs.push(Cost::Flashback(mc)),
            Cost::Mana(mc) => alternative_costs.push(Cost::Mana(mc)),
            other => real_additional.push(other),
        }
    }

    let ability_texts = (0..abilities.len())
        .map(|i| {
            line_starts
                .iter()
                .rev()
                .find(|(start, _)| *start <= i)
                .map(|(_, line)| line.clone())
                .unwrap_or_default()
        })
        .collect();

    Ok(CardFace {
        name: name.to_string(),
        mana_cost: parsed_cost,
        additional_costs: real_additional,
        alternative_costs,
        card_types: parsed_types.card_types,
        supertypes: parsed_types.supertypes,
        subtypes: parsed_types.subtypes,
        power: parsed_power,
        toughness: parsed_toughness,
        loyalty: parsed_loyalty,
        defense: parsed_defense,
        enchant_filter,
        keywords,
        abilities,
        ability_texts,
        rooms: Vec::new(),
    })
}

/// Parses the rooms of a dungeon card (rule 309.4), one line per room, topmost first.
/// A line reads `Name: effect`, or `Name -> First, Second: effect` when the room has several
/// arrows. Without arrows a room leads to the room on the next line, and the last room leads
/// nowhere. A dash instead of the colon is accepted as well.
fn parse_dungeon_rooms(text: &str) -> Result<Vec<mtg_ir::DungeonRoom>, ParseError> {
    let mut heads: Vec<(String, Option<Vec<String>>, String)> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('(') {
            continue;
        }
        let cut = [line.find(": "), line.find(" - "), line.find(" \u{2014} ")]
            .into_iter()
            .flatten()
            .min()
            .ok_or_else(|| ParseError::Unparsed(line.to_string()))?;
        let head = line[..cut].trim();
        let effect = line[cut..]
            .trim_start_matches([':', '-', '\u{2014}', ' '])
            .trim()
            .to_string();
        let (name, exits) = match head.split_once("->") {
            Some((name, list)) => (
                name.trim().to_string(),
                Some(list.split(',').map(|e| e.trim().to_string()).collect()),
            ),
            None => (head.to_string(), None),
        };
        heads.push((name, exits, effect));
    }
    let mut rooms = Vec::new();
    for (index, (name, exits, effect)) in heads.iter().enumerate() {
        let exits = match exits {
            Some(list) => list
                .iter()
                .map(|wanted| {
                    heads
                        .iter()
                        .position(|(n, _, _)| n == wanted)
                        .ok_or_else(|| ParseError::Unparsed(format!("no room named '{wanted}'")))
                })
                .collect::<Result<Vec<_>, _>>()?,
            None if index + 1 < heads.len() => vec![index + 1],
            None => Vec::new(),
        };
        let face = parse_single_face(
            "Room",
            None,
            "Instant",
            Some(effect),
            None,
            None,
            None,
            None,
        )?;
        let effects = face
            .abilities
            .iter()
            .flat_map(|a| match a {
                Ability::Spell(effects) => effects.clone(),
                _ => Vec::new(),
            })
            .collect();
        rooms.push(mtg_ir::DungeonRoom {
            name: name.clone(),
            exits,
            effects,
        });
    }
    Ok(rooms)
}
