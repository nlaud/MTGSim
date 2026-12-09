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
use mtg_ir::trigger::Condition;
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
        ["up", "to", n, "{p}", "worth", "of", "modes"] => count(n)
            .and_then(|n| u32::try_from(n).ok())
            .map(ModeSelection::Pawprints),
        [n, "or", "more"] => count(n).map(ModeSelection::AtLeast),
        [n] => count(n).map(ModeSelection::Exact),
        _ => None,
    }
}

/// Reads a spell that reveals cards and splits them into two piles (rule 700.3): one player
/// separates and the other picks a pile for the hand while the other pile goes to the graveyard.
/// "Choose a card name from among A, B and C. Create a copy of the card you named.
/// You may cast the copy." (rule 707.13). The cost before a colon, when there is one, comes
/// back separately. The names become the modes of a choice of one.
fn parse_name_choice_line(line: &str) -> Option<(Option<String>, Effect)> {
    let lower = line.to_lowercase();
    let at = lower.find("choose a card name ")?;
    let (prefix, body) = line.split_at(at);
    let prefix = match prefix.trim() {
        "" => None,
        p => Some(p.strip_suffix(':')?.trim().to_string()),
    };
    let lower_body = body.to_lowercase();
    let from = lower_body.find(" from among ")?;
    // Only the plain choice: a name that "hasn't been chosen" needs memory of earlier choices.
    if from != "choose a card name".len() {
        return None;
    }
    let rest = &body[from + " from among ".len()..];
    let (names_text, tail) = rest.split_once(". ")?;
    let tail = tail.trim().trim_end_matches('.');
    let tail_lower = tail.to_lowercase();
    let (copy_sentence, cast_sentence) = tail_lower.split_once(". ")?;
    if !copy_sentence.starts_with("create a copy of the card") {
        return None;
    }
    let without_paying = match cast_sentence {
        "you may cast the copy" => false,
        "you may cast the copy without paying its mana cost" | "you may cast the copy for free" => {
            true
        }
        _ => return None,
    };
    let names: Vec<String> = names_text
        .replace(", and ", ", ")
        .replace(" and ", ", ")
        .split(", ")
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .collect();
    if names.len() < 2 {
        return None;
    }
    let modes = names
        .into_iter()
        .map(|name| mtg_ir::mode::Mode {
            description: name.clone(),
            effects: vec![Effect::CastCopyByName {
                name,
                without_paying,
            }],
            targets: Vec::new(),
            costs: Vec::new(),
            pawprints: 0,
        })
        .collect();
    Some((
        prefix,
        Effect::Modal(mtg_ir::mode::Modes {
            selection: mtg_ir::mode::ModeSelection::Exact(1),
            kicked_selection: None,
            allow_repeat: false,
            chooser: mtg_ir::mode::ModeChooser::Controller,
            modes,
        }),
    ))
}

fn parse_pile_line(line: &str) -> Option<Effect> {
    let lower = line.to_lowercase();
    let sentences: Vec<&str> = lower.trim_end_matches('.').split(". ").collect();
    let [first, second, third] = sentences.as_slice() else {
        return None;
    };
    let reveal = |s: &str, tail: &str| -> Option<u32> {
        let n = s
            .strip_prefix("reveal the top ")?
            .strip_suffix(tail)?
            .strip_suffix(" cards of your library")
            .or_else(|| {
                s.strip_prefix("reveal the top ")
                    .and_then(|r| r.strip_suffix(tail))
                    .and_then(|r| r.strip_suffix(" cards"))
            })?;
        tokenize::Token::Word(n.to_string())
            .as_amount()
            .and_then(|n| u32::try_from(n).ok())
    };
    let send = |s: &str| {
        s == "put one pile into your hand and the other into your graveyard"
            || s == "the picked pile goes to your hand and the rest go to your graveyard"
    };
    if let Some(count) = reveal(first, "")
        && (*second == "an opponent separates those cards into two piles"
            || *second == "an opponent splits them into two piles")
        && send(third)
    {
        return Some(Effect::SeparateIntoPiles {
            count,
            opponent_separates: true,
        });
    }
    if let Some(count) = reveal(first, " and separate them into two piles")
        && *second == "an opponent chooses one of those piles"
        && (*third == "put that pile into your hand and the other into your graveyard"
            || send(third))
    {
        return Some(Effect::SeparateIntoPiles {
            count,
            opponent_separates: false,
        });
    }
    None
}

/// A parsed modal header: how many modes, who chooses, and where the trigger text stops.
struct ModalHeader {
    selection: mtg_ir::mode::ModeSelection,
    kicked_selection: Option<mtg_ir::mode::ModeSelection>,
    /// Mode text written on the same line as the header.
    inline: String,
    allow_repeat: bool,
    chooser: mtg_ir::mode::ModeChooser,
    /// The trigger condition of a modal triggered ability ("When ~ enters"), without the comma.
    trigger_prefix: Option<String>,
}

/// Reads a modal header line ("Choose one -", "Choose one. If ~ was kicked, choose any number
/// instead.", "When ~ enters, choose one -", "An opponent chooses one -", "Spree"). A line that
/// starts like a modal header but says more is an error.
fn parse_modal_header(line: &str) -> Result<Option<ModalHeader>, ParseError> {
    use mtg_ir::mode::{ModeChooser, ModeSelection};
    let lower = line.to_lowercase();
    if lower.trim_end_matches(['.', ' ']) == "spree" {
        return Ok(Some(ModalHeader {
            selection: ModeSelection::OneOrMore,
            kicked_selection: None,
            inline: String::new(),
            allow_repeat: false,
            chooser: ModeChooser::Controller,
            trigger_prefix: None,
        }));
    }
    let mut trigger_prefix = None;
    let mut chooser = ModeChooser::Controller;
    let start;
    if ["when ", "whenever ", "at "]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        let found = [", choose ", ", an opponent chooses "]
            .iter()
            .filter_map(|m| lower.find(m).map(|i| (i, *m)))
            .min();
        let Some((idx, marker)) = found else {
            return Ok(None);
        };
        trigger_prefix = Some(line[..idx].to_string());
        if marker.contains("opponent") {
            chooser = ModeChooser::Opponent;
        }
        start = idx + marker.len();
    } else if lower.starts_with("choose ") {
        start = "choose ".len();
    } else if lower.starts_with("an opponent chooses ") {
        chooser = ModeChooser::Opponent;
        start = "an opponent chooses ".len();
    } else {
        return Ok(None);
    }
    let rest = &lower[start..];
    let (head, inline) = match rest.split_once(" - ") {
        Some((h, i)) => (h.trim(), line[line.len() - i.len()..].trim().to_string()),
        None => (rest.trim_end_matches(['-', ' ']), String::new()),
    };
    let mut head = head.trim_end_matches('.');
    let mut allow_repeat = false;
    if let Some(h) = head.strip_suffix(". you may choose the same mode more than once") {
        head = h;
        allow_repeat = true;
    }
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
    Ok(Some(ModalHeader {
        selection,
        kicked_selection,
        inline,
        allow_repeat,
        chooser,
        trigger_prefix,
    }))
}

/// Parses a die-roll results table row: `"1-9 | You gain 2 life."`, `"20+ | Draw a card."`,
/// or `"6 | Draw a card. Roll again."` (rule 706.3a, 706.3c).
fn parse_die_table_row(line: &str) -> Result<Option<mtg_ir::DieResultRow>, ParseError> {
    let Some((range_part, body_part)) = line.split_once(" | ") else {
        return Ok(None);
    };
    let r = range_part.trim();
    let (min, max) = if let Some(prefix) = r.strip_suffix('+') {
        let Ok(min) = prefix.trim().parse::<u32>() else {
            return Ok(None);
        };
        (min, None)
    } else if let Some((a, b)) = r.split_once('-').or_else(|| r.split_once('\u{2013}')) {
        let (Ok(min), Ok(max)) = (a.trim().parse::<u32>(), b.trim().parse::<u32>()) else {
            return Ok(None);
        };
        (min, Some(max))
    } else {
        let Ok(exact) = r.parse::<u32>() else {
            return Ok(None);
        };
        (exact, Some(exact))
    };

    let mut body = body_part.trim().to_string();
    let mut roll_again = false;
    let lower = body.to_ascii_lowercase();
    if lower == "roll again." || lower == "roll again" {
        roll_again = true;
        body.clear();
    } else if let Some(idx) = lower.rfind("roll again") {
        let tail = lower[idx..].trim_end_matches('.');
        if tail == "roll again" {
            roll_again = true;
            body = body[..idx].trim().to_string();
        }
    }

    let mut effects = Vec::new();
    if !body.is_empty() {
        let tokens = tokenize::tokenize(&body);
        let mut stream = grammar::TokenStream::new(&tokens, &body);
        let sentences = grammar::effect::parse_sentences(&mut stream)?;
        ensure_line_consumed(&mut stream)?;
        let mut ctx = lower::LoweringContext::new();
        for s in &sentences {
            lower::lower_sentence(s, &mut ctx)?;
        }
        effects = ctx.steps;
    }

    Ok(Some(mtg_ir::DieResultRow {
        min,
        max,
        effects,
        roll_again,
    }))
}

/// A meld ability that is split into its parts (rules 701.42 and 713.1a).
struct MeldLine {
    /// The text before the effect. It is a cost when it ends in a colon, else a trigger.
    prefix: String,
    partner: String,
    into: String,
    /// The line asks "if you both own and control" the two cards.
    checks_partner: bool,
}

/// "[cost: | trigger, ]exile ~ and A, then meld them into B." or the same with "if you both own
/// and control ~ and a creature named A, exile them, then meld them into B."
fn parse_meld_line(line: &str) -> Option<MeldLine> {
    const SELF_WORDS: [&str; 4] = [
        "~ and ",
        "this permanent and ",
        "this creature and ",
        "this land and ",
    ];
    const CHECK: &str = "if you both own and control ";
    let (head, into) = line.split_once(", then meld them into ")?;
    let head_lower = head.to_ascii_lowercase();
    let after_self = |at: usize| {
        SELF_WORDS
            .iter()
            .find(|w| head_lower[at..].starts_with(**w))
            .map(|w| &head[at + w.len()..])
    };
    let (at, partner, checks_partner) = if let Some(at) = head_lower.find(CHECK) {
        let named = after_self(at + CHECK.len())?.strip_suffix(", exile them")?;
        let (_, partner) = named.split_once(" named ")?;
        (at, partner, true)
    } else {
        let at = head_lower.find("exile ")?;
        (at, after_self(at + "exile ".len())?, false)
    };
    let prefix = head[..at].trim();
    if prefix.is_empty() {
        return None;
    }
    Some(MeldLine {
        prefix: prefix.to_string(),
        partner: partner.trim().to_string(),
        into: into.trim_end().trim_end_matches('.').trim().to_string(),
        checks_partner,
    })
}

/// A visit ability line: its lit-up numbers, when it has any, and its effect (rule 718.5).
fn parse_visit_line(line: &str) -> Option<(Vec<u32>, &str)> {
    let rest = line.strip_prefix("Visit ")?;
    let (head, body) = rest.split_once(" - ").or_else(|| rest.split_once("- "))?;
    let lit: Option<Vec<u32>> = head
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| n.parse().ok())
        .collect();
    Some((lit?, body.trim()))
}

/// What follows `prefix` when the line starts with it in any letter case and goes on.
fn strip_prefix_ignore_case<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    // `get` gives nothing when the offset falls inside a character.
    let (head, rest) = (line.get(..prefix.len())?, line.get(prefix.len()..)?);
    (!rest.is_empty() && head.eq_ignore_ascii_case(prefix)).then_some(rest)
}

/// "To solve - [condition]" of a Case: the condition, as it reads after "if" (rule 720.3a).
fn parse_to_solve_line(line: &str) -> Option<String> {
    let condition = strip_prefix_ignore_case(line, "to solve - ")?
        .trim()
        .trim_end_matches('.');
    let mut chars = condition.chars();
    let first = chars.next()?;
    Some(format!("{}{}", first.to_lowercase(), chars.as_str()))
}

/// What lets the abilities of a line work.
#[derive(Clone, Copy)]
enum LineGate {
    /// A "Solved - " line: only while the Case is solved (rule 702.169).
    Solved,
    /// A station striation: only with this many charge counters (rule 722.2a).
    Charge(u32),
}

impl LineGate {
    fn condition(self) -> mtg_ir::trigger::Condition {
        match self {
            Self::Solved => mtg_ir::trigger::Condition::Solved,
            Self::Charge(min) => mtg_ir::trigger::Condition::CounterRange {
                counter: mtg_ir::obj_ref::CounterKind::Charge,
                min,
                max: None,
            },
        }
    }
}

/// "N+ | text" of a station card: the charge counters it takes and the text after the bar
/// (rule 722.2).
fn parse_station_line(line: &str) -> Option<(u32, &str)> {
    let (head, rest) = line.split_once('|')?;
    let min = head.trim().strip_suffix('+')?.trim().parse().ok()?;
    Some((min, rest.trim()))
}

/// The abilities of a gated line work only while its gate holds.
fn apply_line_gates(
    abilities: &mut [Ability],
    line_starts: &[(usize, String)],
    gated_lines: &[(usize, LineGate)],
) -> Result<(), ParseError> {
    for &(i, line_gate) in gated_lines {
        let (start, line) = &line_starts[i];
        let end = line_starts
            .get(i + 1)
            .map_or(abilities.len(), |(next, _)| *next);
        for ability in &mut abilities[*start..end] {
            let gate = line_gate.condition();
            match ability {
                Ability::Static(sa) => {
                    sa.condition = Some(match sa.condition.take() {
                        Some(cond) => mtg_ir::trigger::Condition::All(vec![gate, cond]),
                        None => gate,
                    });
                }
                Ability::Triggered(t) => {
                    t.intervening_if = Some(match t.intervening_if.take() {
                        Some(cond) => mtg_ir::trigger::Condition::All(vec![gate, cond]),
                        None => gate,
                    });
                }
                Ability::Activated { restrictions, .. } => {
                    restrictions.push(match line_gate {
                        LineGate::Solved => mtg_ir::ability::ActivationRestriction::Solved,
                        LineGate::Charge(min) => {
                            mtg_ir::ability::ActivationRestriction::ChargeAtLeast(min)
                        }
                    });
                }
                _ => return Err(ParseError::Unparsed(line.clone())),
            }
        }
    }
    Ok(())
}

/// A class level bar, "{cost}: Level N" with N of 2 or more (rule 717.2).
fn parse_class_bar(line: &str) -> Option<(&str, u32)> {
    let (cost, level) = line.trim_end_matches('.').rsplit_once(": Level ")?;
    let level: u32 = level.trim().parse().ok()?;
    (level >= 2 && cost.starts_with('{')).then_some((cost, level))
}

/// The abilities under a class level bar work only while the Class is at least that level
/// (rule 717.2a).
fn apply_class_levels(
    abilities: &mut [Ability],
    line_starts: &[(usize, String)],
) -> Result<(), ParseError> {
    let mut level = 1;
    for (i, (start, line)) in line_starts.iter().enumerate() {
        if let Some((_, n)) = parse_class_bar(line) {
            level = n;
            continue;
        }
        if level < 2 {
            continue;
        }
        let end = line_starts
            .get(i + 1)
            .map_or(abilities.len(), |(next, _)| *next);
        for ability in &mut abilities[*start..end] {
            let gate = mtg_ir::trigger::Condition::ClassLevel { min: level };
            match ability {
                Ability::Static(sa) if sa.condition.is_none() => sa.condition = Some(gate),
                Ability::Triggered(t) if t.intervening_if.is_none() => {
                    t.intervening_if = Some(gate);
                }
                Ability::Activated { restrictions, .. } => restrictions.push(
                    mtg_ir::ability::ActivationRestriction::ClassLevelAtLeast(level),
                ),
                _ => return Err(ParseError::Unparsed(line.clone())),
            }
        }
    }
    Ok(())
}

/// "LEVEL 2-4" or "LEVEL 5+": the range of level counters a leveler's striation covers
/// (rule 711.2).
fn parse_level_header(line: &str) -> Option<(u32, Option<u32>)> {
    let rest = line
        .trim()
        .get(..6)
        .filter(|p| p.eq_ignore_ascii_case("level "))?;
    let _ = rest;
    let body = line.trim()[6..].trim();
    if let Some(min) = body.strip_suffix('+') {
        return Some((min.trim().parse().ok()?, None));
    }
    let (min, max) = body.split_once('-')?;
    Some((min.trim().parse().ok()?, Some(max.trim().parse().ok()?)))
}

/// A plain power and toughness line such as "4/4".
fn parse_plain_pt(line: &str) -> Option<(i32, i32)> {
    let (p, t) = line.trim().split_once('/')?;
    Some((p.trim().parse().ok()?, t.trim().parse().ok()?))
}

/// Whether a line is a bullet, a pawprint line or a Spree cost line of a modal ability.
fn is_mode_line(trimmed: &str) -> bool {
    trimmed.starts_with('•')
        || trimmed.starts_with('*')
        || (trimmed.starts_with('-') && !trimmed.starts_with("--"))
        || trimmed.starts_with("{P}")
        || trimmed.starts_with("+ {")
}

/// Parses one bullet of a modal spell. The whole bullet must become effects.
fn parse_mode(full_text: &str) -> Result<mtg_ir::mode::Mode, ParseError> {
    let mut text = full_text.trim();
    let mut pawprints = 0u32;
    let mut costs = Vec::new();
    // Pawprint modes start with one {P} for each pawprint (rule 700.2i).
    while let Some(rest) = text.strip_prefix("{P}") {
        pawprints += 1;
        text = rest;
    }
    if pawprints > 0 {
        text = text.trim_start_matches([' ', '-']).trim();
    } else if let Some(rest) = text.strip_prefix("+ ")
        && let Some((cost_text, effect_text)) = rest.split_once(" - ")
    {
        // A mode with a cost written before its effect (rule 700.2h).
        let cost = mana::parse_mana_cost(cost_text)?
            .ok_or_else(|| ParseError::Unparsed(full_text.to_string()))?;
        costs.push(Cost::Mana(cost));
        text = effect_text.trim();
    }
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
        costs,
        pawprints,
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
    if cleaned.starts_with("as you create your deck, circle ") {
        return true;
    }
    if cleaned.starts_with("a deck can have any number of cards named ") {
        return true;
    }
    if (cleaned.contains("is your commander") || cleaned.contains("with this commander"))
        && (cleaned.contains("cards of any color identity")
            || cleaned.contains("any basic land cards"))
    {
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
    let mut gated_lines: Vec<(usize, LineGate)> = Vec::new();
    // The charge counters the station striation being read needs (rule 722.2).
    let mut station_min: Option<u32> = None;
    let mut station_striations: Vec<u32> = Vec::new();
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
        // A static ability that a player may pay to ignore is one ability (rule 116.2d); its
        // two sentences become two lines here, and the second one refers to the first.
        let normalized = normalize_oracle_text(text, name).replace(
            ". Any player may pay",
            ".
Any player may pay",
        );

        let mut lines = normalized.lines().peekable();
        while let Some(raw_line) = lines.next() {
            let mut line = raw_line.trim();
            // "Solved - [ability]": the ability works only while the Case is solved
            // (rule 702.169).
            let mut solved_line = false;
            if let Some(rest) = strip_prefix_ignore_case(line, "solved - ") {
                line = rest.trim();
                solved_line = true;
            }
            // "N+ | [abilities]": a station striation (rule 722.2). The lines under it belong to
            // it until the next one.
            if let Some((min, rest)) = parse_station_line(line) {
                station_min = Some(min);
                station_striations.push(min);
                line = rest;
            }
            if line.is_empty()
                || parse_prototype_line(line).is_some()
                || is_deckbuilding_ability_line(line)
            {
                continue;
            }
            if let Some(kw) = [
                ("start your engines", KeywordId::StartYourEngines),
                ("space sculptor", KeywordId::SpaceSculptor),
                ("read ahead", KeywordId::ReadAhead),
                ("~ enters prepared", KeywordId::EntersPrepared),
                ("this creature enters prepared", KeywordId::EntersPrepared),
            ]
            .into_iter()
            .find(|(text, _)| line.trim_end_matches(['!', '.']).eq_ignore_ascii_case(text))
            .map(|(_, kw)| kw)
            {
                if !keywords.contains(&kw) {
                    keywords.push(kw);
                }
                continue;
            }
            line_starts.push((abilities.len(), line.to_string()));
            if solved_line {
                gated_lines.push((line_starts.len() - 1, LineGate::Solved));
            }

            // "Station": tap another creature you control to put charge counters on this
            // permanent equal to its power, only as a sorcery (rule 702.184a).
            if line.trim_end_matches('.').eq_ignore_ascii_case("station") {
                station_min = None;
                abilities.push(Ability::Activated {
                    costs: vec![mtg_ir::cost::Cost::Station],
                    effects: vec![Effect::StationCounters],
                    is_mana_ability: false,
                    restrictions: vec![mtg_ir::ability::ActivationRestriction::SorcerySpeed],
                });
                continue;
            }
            // Keywords of a striation work only with its charge counters (rule 722.2a).
            if let Some(min) = station_min {
                let tokens = tokenize::tokenize(line);
                let mut stream = grammar::TokenStream::new(&tokens, line);
                if let Some(kws) = grammar::try_parse_keyword_line(&mut stream) {
                    for kw in kws {
                        abilities.push(Ability::Static(mtg_ir::ability::StaticAbility {
                            filter: mtg_ir::Filter::SelfRef,
                            modifications: vec![mtg_ir::ContinuousModification::AddKeyword(kw)],
                            condition: Some(LineGate::Charge(min).condition()),
                            replacement: None,
                        }));
                    }
                    continue;
                }
                gated_lines.push((line_starts.len() - 1, LineGate::Charge(min)));
            }

            // "To solve - [condition]" means "At the beginning of your end step, if [condition]
            // and this Case is not solved, this Case becomes solved" (rule 720.3a).
            if let Some(condition) = parse_to_solve_line(line) {
                let shell =
                    format!("At the beginning of your end step, if {condition}, you gain 1 life.");
                let tokens = tokenize::tokenize(&shell);
                let mut stream = grammar::TokenStream::new(&tokens, &shell);
                let mut extra = Vec::new();
                let parsed = grammar::parse_line(&mut stream, &mut extra)?;
                let Some(ast) = parsed else {
                    return Err(ParseError::Unparsed(line.to_string()));
                };
                for a in ast.flatten() {
                    match lower::lower_ability(&a, &mut additional_costs)? {
                        Ability::Triggered(mut t) => {
                            let not_solved = mtg_ir::trigger::Condition::Not(Box::new(
                                mtg_ir::trigger::Condition::Solved,
                            ));
                            t.intervening_if = Some(match t.intervening_if.take() {
                                Some(cond) => {
                                    mtg_ir::trigger::Condition::All(vec![cond, not_solved])
                                }
                                None => not_solved,
                            });
                            t.effects = vec![Effect::BecomeSolved];
                            abilities.push(Ability::Triggered(t));
                        }
                        _ => return Err(ParseError::Unparsed(line.to_string())),
                    }
                }
                continue;
            }

            let trimmed = line.trim_end_matches('.');
            if trimmed.eq_ignore_ascii_case(
                "each player chooses a party from among creatures they control, then sacrifices the rest",
            ) || trimmed.eq_ignore_ascii_case(
                "each player keeps a party of creatures they control and sacrifices the others",
            ) {
                abilities.push(Ability::Spell(vec![Effect::EachPlayerChoosesParty]));
                continue;
            }
            if let Some((prefix, modal)) = parse_name_choice_line(line) {
                match prefix {
                    None => abilities.push(Ability::Spell(vec![modal])),
                    Some(cost) => {
                        let shell = format!("{cost}: you gain 1 life.");
                        let tokens = tokenize::tokenize(&shell);
                        let mut stream = grammar::TokenStream::new(&tokens, &shell);
                        let mut extra = Vec::new();
                        let parsed = grammar::parse_line(&mut stream, &mut extra)?;
                        let Some(ast) = parsed else {
                            return Err(ParseError::Unparsed(line.to_string()));
                        };
                        let mut done = false;
                        for a in ast.flatten() {
                            match lower::lower_ability(&a, &mut additional_costs)? {
                                Ability::Activated {
                                    costs,
                                    is_mana_ability,
                                    restrictions,
                                    ..
                                } if !done => {
                                    abilities.push(Ability::Activated {
                                        costs,
                                        effects: vec![modal.clone()],
                                        is_mana_ability,
                                        restrictions,
                                    });
                                    done = true;
                                }
                                _ => return Err(ParseError::Unparsed(line.to_string())),
                            }
                        }
                        if !done {
                            return Err(ParseError::Unparsed(line.to_string()));
                        }
                    }
                }
                continue;
            }
            if let Some(line_parts) = parse_meld_line(line) {
                let meld = Effect::Meld {
                    partner: line_parts.partner.clone(),
                    into: line_parts.into,
                };
                let shell = format!("{} you gain 1 life.", line_parts.prefix);
                let tokens = tokenize::tokenize(&shell);
                let mut stream = grammar::TokenStream::new(&tokens, &shell);
                let mut extra = Vec::new();
                let parsed = grammar::parse_line(&mut stream, &mut extra)?;
                let Some(ast) = parsed else {
                    return Err(ParseError::Unparsed(line.to_string()));
                };
                let mut done = false;
                for a in ast.flatten() {
                    match lower::lower_ability(&a, &mut additional_costs)? {
                        Ability::Activated {
                            costs,
                            is_mana_ability,
                            restrictions,
                            ..
                        } if !done => {
                            abilities.push(Ability::Activated {
                                costs,
                                effects: vec![meld.clone()],
                                is_mana_ability,
                                restrictions,
                            });
                            done = true;
                        }
                        Ability::Triggered(mut t) if !done => {
                            t.effects = vec![meld.clone()];
                            if line_parts.checks_partner {
                                t.intervening_if = Some(Condition::CanMeldWith {
                                    partner: line_parts.partner.clone(),
                                });
                            }
                            abilities.push(Ability::Triggered(t));
                            done = true;
                        }
                        _ => return Err(ParseError::Unparsed(line.to_string())),
                    }
                }
                if !done {
                    return Err(ParseError::Unparsed(line.to_string()));
                }
                continue;
            }
            if let Some(eff) = parse_pile_line(line) {
                abilities.push(Ability::Spell(vec![eff]));
                continue;
            }

            if let Some(header) = parse_modal_header(line)? {
                let mut mode_texts: Vec<String> = Vec::new();
                for part in header.inline.split("; or ") {
                    let p = part.trim().trim_start_matches(['•', '*', '-', ' ']);
                    if !p.is_empty() {
                        mode_texts.push(p.to_string());
                    }
                }
                while let Some(&next_line) = lines.peek() {
                    let trimmed = next_line.trim();
                    if is_mode_line(trimmed) {
                        let mode_text = if trimmed.starts_with("{P}") || trimmed.starts_with('+') {
                            trimmed
                        } else {
                            trimmed.trim_start_matches(['•', '*', '-', ' ']).trim()
                        };
                        mode_texts.push(mode_text.to_string());
                        lines.next();
                    } else {
                        break;
                    }
                }
                if mode_texts.len() < 2 {
                    return Err(ParseError::Unparsed(line.to_string()));
                }
                // "That player" is the opponent who chose, whom no effect can name yet.
                if header.chooser == mtg_ir::mode::ModeChooser::Opponent
                    && mode_texts
                        .iter()
                        .any(|text| text.to_ascii_lowercase().contains("that player"))
                {
                    return Err(ParseError::Unparsed(line.to_string()));
                }
                let mut modes = Vec::new();
                for m_text in mode_texts {
                    modes.push(parse_mode(&m_text)?);
                }
                let modal = Effect::Modal(mtg_ir::mode::Modes {
                    selection: header.selection,
                    kicked_selection: header.kicked_selection,
                    allow_repeat: header.allow_repeat,
                    chooser: header.chooser,
                    modes,
                });
                match header.trigger_prefix {
                    None => abilities.push(Ability::Spell(vec![modal])),
                    Some(prefix) => {
                        // Parse the trigger condition with a stand-in effect, then swap in the modes.
                        let shell = format!("{prefix}, you gain 1 life.");
                        let tokens = tokenize::tokenize(&shell);
                        let mut stream = grammar::TokenStream::new(&tokens, &shell);
                        let mut extra = Vec::new();
                        let parsed = grammar::parse_line(&mut stream, &mut extra)?;
                        let Some(ast) = parsed else {
                            return Err(ParseError::Unparsed(line.to_string()));
                        };
                        let mut done = false;
                        for a in ast.flatten() {
                            match lower::lower_ability(&a, &mut additional_costs)? {
                                Ability::Triggered(mut t) if !done => {
                                    t.effects = vec![modal.clone()];
                                    abilities.push(Ability::Triggered(t));
                                    done = true;
                                }
                                _ => return Err(ParseError::Unparsed(line.to_string())),
                            }
                        }
                        if !done {
                            return Err(ParseError::Unparsed(line.to_string()));
                        }
                    }
                }
                continue;
            }

            // A visit ability, "Visit - effect" or "Visit 2, 4 - effect" with its lit-up numbers
            // (rule 718.5).
            if let Some((lit, body)) = parse_visit_line(line) {
                let shell = format!("Whenever you roll to visit your Attractions, {body}");
                let tokens = tokenize::tokenize(&shell);
                let mut stream = grammar::TokenStream::new(&tokens, &shell);
                let mut extra = Vec::new();
                let parsed = grammar::parse_line(&mut stream, &mut extra)?;
                let Some(ast) = parsed else {
                    return Err(ParseError::Unparsed(line.to_string()));
                };
                for a in ast.flatten() {
                    let mut ability = lower::lower_ability(&a, &mut additional_costs)?;
                    if let Ability::Triggered(t) = &mut ability
                        && let mtg_ir::trigger::Trigger::Event {
                            event: mtg_ir::trigger::EventPattern::RollsToVisit { lit: l, .. },
                            ..
                        } = &mut t.trigger
                    {
                        l.clone_from(&lit);
                    }
                    abilities.push(ability);
                }
                continue;
            }

            // A class level bar: "{cost}: Level N" (rule 717.2).
            if let Some((cost, level)) = parse_class_bar(line) {
                let shell = format!("{cost}: you gain 1 life.");
                let tokens = tokenize::tokenize(&shell);
                let mut stream = grammar::TokenStream::new(&tokens, &shell);
                let mut extra = Vec::new();
                let parsed = grammar::parse_line(&mut stream, &mut extra)?;
                let Some(ast) = parsed else {
                    return Err(ParseError::Unparsed(line.to_string()));
                };
                for a in ast.flatten() {
                    let Ability::Activated { costs, .. } =
                        lower::lower_ability(&a, &mut additional_costs)?
                    else {
                        return Err(ParseError::Unparsed(line.to_string()));
                    };
                    abilities.push(Ability::Activated {
                        costs,
                        effects: vec![Effect::SetClassLevel { level }],
                        is_mana_ability: false,
                        restrictions: vec![
                            mtg_ir::ability::ActivationRestriction::SorcerySpeed,
                            mtg_ir::ability::ActivationRestriction::ClassLevelIs(level - 1),
                        ],
                    });
                }
                continue;
            }

            // A level symbol and the lines under it (rule 711.2): "LEVEL 2-4" or "LEVEL 5+",
            // then a power and toughness, then abilities.
            if let Some((min, max)) = parse_level_header(line) {
                let mut modifications = Vec::new();
                while let Some(&next_line) = lines.peek() {
                    let next = next_line.trim();
                    if parse_level_header(next).is_some() {
                        break;
                    }
                    lines.next();
                    if let Some((power, toughness)) = parse_plain_pt(next) {
                        modifications.push(mtg_ir::ContinuousModification::SetPt {
                            power: mtg_ir::Value::Fixed(power.into()),
                            toughness: mtg_ir::Value::Fixed(toughness.into()),
                        });
                        continue;
                    }
                    let tokens = tokenize::tokenize(next);
                    let mut stream = grammar::TokenStream::new(&tokens, next);
                    let Some(kws) = grammar::try_parse_keyword_line(&mut stream) else {
                        return Err(ParseError::Unparsed(next.to_string()));
                    };
                    for kw in kws {
                        modifications.push(mtg_ir::ContinuousModification::AddKeyword(kw));
                    }
                }
                abilities.push(Ability::Static(mtg_ir::ability::StaticAbility {
                    filter: mtg_ir::Filter::SelfRef,
                    modifications,
                    condition: Some(mtg_ir::trigger::Condition::CounterRange {
                        counter: mtg_ir::obj_ref::CounterKind::Level,
                        min,
                        max,
                    }),
                    replacement: None,
                }));
                continue;
            }
            // "Level up {cost}": put a level counter on this, only as a sorcery (rule 702.87).
            if let Some(cost) = line
                .get(..9)
                .filter(|p| p.eq_ignore_ascii_case("level up "))
                .map(|_| line[9..].trim())
            {
                let shell =
                    format!("{cost}: put a level counter on ~. Activate only as a sorcery.");
                let tokens = tokenize::tokenize(&shell);
                let mut stream = grammar::TokenStream::new(&tokens, &shell);
                let mut extra = Vec::new();
                let parsed = grammar::parse_line(&mut stream, &mut extra)?;
                let Some(ast) = parsed else {
                    return Err(ParseError::Unparsed(line.to_string()));
                };
                for a in ast.flatten() {
                    abilities.push(lower::lower_ability(&a, &mut additional_costs)?);
                }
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

            // Attach following die-roll results table rows ("1-9 | ...", "20+ | ...") to a
            // trailing `Effect::RollDie` on the ability just parsed (rule 706.3).
            // A line that is not a die roll ability leaves "N+ | ..." to the station striations.
            let rolls_a_die = abilities.last().is_some_and(|ab| {
                ab.effects()
                    .last()
                    .is_some_and(|e| matches!(e, Effect::RollDie { .. }))
            });
            if rolls_a_die && let Some(last_ab) = abilities.last_mut() {
                let mut rows = Vec::new();
                while let Some(&next_line) = lines.peek() {
                    if let Some(row) = parse_die_table_row(next_line.trim())? {
                        rows.push(row);
                        lines.next();
                    } else {
                        break;
                    }
                }
                if !rows.is_empty() {
                    let effs = match last_ab {
                        Ability::Spell(effs) | Ability::Activated { effects: effs, .. } => {
                            Some(effs)
                        }
                        Ability::Triggered(ta) => Some(&mut ta.effects),
                        _ => None,
                    };
                    if let Some(effs) = effs
                        && let Some(Effect::RollDie { results_table, .. }) = effs.last_mut()
                    {
                        *results_table = rows;
                    } else {
                        return Err(ParseError::Unparsed(line.to_string()));
                    }
                }
            }
        }
    }

    apply_class_levels(&mut abilities, &line_starts)?;
    apply_line_gates(&mut abilities, &line_starts, &gated_lines)?;

    // A station card with power and toughness is a creature with them once it has the charge
    // counters of its highest striation, and has no power or toughness otherwise (rules 722.2b
    // and 722.2c).
    let mut parsed_power = parsed_power;
    let mut parsed_toughness = parsed_toughness;
    if let (Some(min), Some(power), Some(toughness)) = (
        station_striations.iter().copied().max(),
        parsed_power,
        parsed_toughness,
    ) {
        abilities.push(Ability::Static(mtg_ir::ability::StaticAbility {
            filter: mtg_ir::Filter::SelfRef,
            modifications: vec![
                mtg_ir::ContinuousModification::AddType(CardType::Creature),
                mtg_ir::ContinuousModification::SetPt {
                    power: mtg_ir::Value::Fixed(power.into()),
                    toughness: mtg_ir::Value::Fixed(toughness.into()),
                },
            ],
            condition: Some(LineGate::Charge(min).condition()),
            replacement: None,
        }));
        parsed_power = None;
        parsed_toughness = None;
    }

    let mut real_additional = Vec::new();
    let mut alternative_costs = Vec::new();
    for c in additional_costs {
        match c {
            Cost::Flashback(mc) => alternative_costs.push(Cost::Flashback(mc)),
            Cost::Morph(mc) => alternative_costs.push(Cost::Morph(mc)),
            Cost::Megamorph(mc) => alternative_costs.push(Cost::Megamorph(mc)),
            Cost::Disguise(mc) => alternative_costs.push(Cost::Disguise(mc)),
            Cost::Mutate(mc) => alternative_costs.push(Cost::Mutate(mc)),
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
/// nowhere. A dash instead of the colon is accepted as well. The arrows can also be written
/// after the effect, in brackets that start with "Leads to:", and a line about who may enter the
/// dungeon is not a room: the engine reads that from the dungeon type (rule 205.3p).
fn parse_dungeon_rooms(text: &str) -> Result<Vec<mtg_ir::DungeonRoom>, ParseError> {
    let mut heads: Vec<(String, Option<Vec<String>>, String)> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('(') || line.starts_with("You can't enter ") {
            continue;
        }
        let (line, leads_to) = match line.rsplit_once("(Leads to:") {
            Some((before, list)) => (before.trim_end(), Some(list.trim().trim_end_matches(')'))),
            None => (line, None),
        };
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
        let (name, arrows) = match head.split_once("->") {
            Some((name, list)) => (name.trim().to_string(), Some(list)),
            None => (head.to_string(), leads_to),
        };
        let exits = arrows.map(|list| list.split(',').map(|e| e.trim().to_string()).collect());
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
        // A room whose text the grammar cannot read yet keeps its place and its arrows with no
        // effect, so the venture marker can still move through the dungeon. The table marks it.
        let effects = parse_single_face(
            "Room",
            None,
            "Instant",
            Some(effect),
            None,
            None,
            None,
            None,
        )
        .map(|face| {
            face.abilities
                .iter()
                .flat_map(|a| match a {
                    Ability::Spell(effects) => effects.clone(),
                    _ => Vec::new(),
                })
                .collect()
        })
        .unwrap_or_default();
        rooms.push(mtg_ir::DungeonRoom {
            name: name.clone(),
            exits,
            effects,
            text: effect.clone(),
        });
    }
    Ok(rooms)
}
