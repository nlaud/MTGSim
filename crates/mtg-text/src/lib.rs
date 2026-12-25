#![allow(clippy::collapsible_if, clippy::large_enum_variant)]

mod activated_keywords;
pub mod ast;
pub mod audit;
mod awaken;
mod backup;
mod cipher;
mod cleave;
pub mod error;
pub mod grammar;
pub mod lower;
pub mod mana;
pub mod normalize;
mod overload;
mod prize;
mod reconfigure;
pub mod registry;
pub mod tokenize;
pub mod type_line;

pub use error::ParseError;
pub use mana::parse_mana_cost;
pub use normalize::normalize_oracle_text;
pub use type_line::{ParsedTypeLine, parse_type_line};

pub use grammar::{parse_noun_phrase, parse_sentence};

use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::PlayerRef;
use mtg_ir::trigger::Condition;
use mtg_ir::{Ability, CardFace};

fn turns_face_up_for_x(oracle_text: &str) -> bool {
    oracle_text.lines().any(|line| {
        ["Morph {X}", "Megamorph {X}", "Disguise {X}"]
            .iter()
            .any(|start| line.starts_with(start))
    })
}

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

fn parse_name_choice_line(line: &str) -> Option<(Option<String>, Effect)> {
    let lower = line.to_lowercase();
    let at = lower.find("choose a card name ")?;
    let (prefix, body) = line.split_at(at);
    let prefix = match prefix.trim() {
        "" => None,
        p => Some(p.strip_suffix(':')?.trim().to_string()),
    };
    let rest = strip_prefix_ignore_case(body, "choose a card name from among ")?;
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
            costs: Vec::new(),
            pawprints: 0,
        })
        .collect();
    Some((
        prefix,
        Effect::Modal(mtg_ir::mode::Modes {
            selection: mtg_ir::mode::ModeSelection::Exact(1),
            instead: None,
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

struct ModalHeader {
    selection: mtg_ir::mode::ModeSelection,
    instead: Option<mtg_ir::mode::OtherSelection>,
    inline: String,
    allow_repeat: bool,
    chooser: mtg_ir::mode::ModeChooser,
    trigger_prefix: Option<String>,
    named_costs: bool,
}

fn parse_other_selection(
    text: &str,
    selection: mtg_ir::mode::ModeSelection,
    scope: lower::LowerScope,
    is_triggered: bool,
) -> Result<mtg_ir::mode::OtherSelection, ParseError> {
    use mtg_ir::mode::ModeSelection;
    let unparsed = || ParseError::Unparsed(text.to_string());
    let body = text
        .trim_end_matches('.')
        .strip_suffix(" instead")
        .unwrap_or(text);
    let (condition, choice, may) = match body.split_once(", you may choose ") {
        Some((condition, choice)) => (condition, choice, true),
        None => body
            .split_once(", choose ")
            .map(|(condition, choice)| (condition, choice, false))
            .ok_or_else(unparsed)?,
    };
    let words: Vec<&str> = choice.split_whitespace().collect();
    let chosen = match (words.as_slice(), may, selection) {
        (["both"] | ["two"], true, ModeSelection::Exact(1)) => ModeSelection::OneOrBoth,
        (["both"], false, _) => ModeSelection::Exact(2),
        (words, false, _) => parse_mode_selection(words).ok_or_else(unparsed)?,
        _ => return Err(unparsed()),
    };
    let condition = condition
        .strip_suffix(" as you cast ~")
        .unwrap_or(condition);
    let tokens = tokenize::tokenize(condition);
    let mut stream = grammar::TokenStream::new(&tokens, condition);
    let parsed = grammar::condition::parse_condition(&mut stream)?;
    ensure_line_consumed(&mut stream)?;
    let mut ctx = lower::LoweringContext::with_scope(scope);
    ctx.is_triggered = is_triggered;
    Ok(mtg_ir::mode::OtherSelection {
        condition: lower::lower_condition(&parsed, &mut ctx)?,
        selection: chosen,
    })
}

fn parse_modal_header(
    line: &str,
    scope: lower::LowerScope,
) -> Result<Option<ModalHeader>, ParseError> {
    use mtg_ir::mode::{ModeChooser, ModeSelection};
    let lower = line.to_lowercase();
    let keyword = lower.trim_end_matches(['.', ' ']);
    if matches!(keyword, "spree" | "tiered") {
        let tiered = keyword == "tiered";
        return Ok(Some(ModalHeader {
            named_costs: tiered,
            selection: if tiered {
                ModeSelection::Exact(1)
            } else {
                ModeSelection::OneOrMore
            },
            instead: None,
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
    let (main, other) = match head.split_once(". if ") {
        Some((main, other)) => (main, Some(other)),
        None => (head.trim_end_matches('.'), None),
    };
    let words: Vec<&str> = main.split_whitespace().collect();
    let Some(selection) = parse_mode_selection(&words) else {
        return Ok(None);
    };
    let instead = other
        .map(|other| parse_other_selection(other, selection, scope, trigger_prefix.is_some()))
        .transpose()?;
    Ok(Some(ModalHeader {
        selection,
        instead,
        inline,
        allow_repeat,
        chooser,
        trigger_prefix,
        named_costs: false,
    }))
}

fn parse_die_table_row(
    line: &str,
    scope: lower::LowerScope,
) -> Result<Option<mtg_ir::DieResultRow>, ParseError> {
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
        let mut ctx = lower::LoweringContext::with_scope(scope);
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

enum MeldPrefix {
    Cost(String),
    Trigger(String),
}

struct MeldLine {
    prefix: MeldPrefix,
    partner: String,
    into: String,
}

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
    let at = head_lower.find(CHECK)?;
    let named = after_self(at + CHECK.len())?.strip_suffix(", exile them")?;
    let (_, partner) = named.split_once(" named ")?;
    let prefix = head[..at].trim();
    if prefix.is_empty() {
        return None;
    }
    let prefix = if let Some(cost) = prefix.strip_suffix(':') {
        MeldPrefix::Cost(cost.trim().to_string())
    } else {
        MeldPrefix::Trigger(prefix.to_string())
    };
    Some(MeldLine {
        prefix,
        partner: partner.trim().to_string(),
        into: into.trim_end().trim_end_matches('.').trim().to_string(),
    })
}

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

fn strip_prefix_ignore_case<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    // `get` gives nothing when the offset falls inside a character.
    let (head, rest) = (line.get(..prefix.len())?, line.get(prefix.len()..)?);
    (!rest.is_empty() && head.eq_ignore_ascii_case(prefix)).then_some(rest)
}

fn parse_to_solve_line(line: &str) -> Option<&str> {
    let condition = strip_prefix_ignore_case(line, "to solve - ")?
        .trim()
        .trim_end_matches('.');
    (!condition.is_empty()).then_some(condition)
}

fn parse_cost_prefix(cost_text: &str, scope: lower::LowerScope) -> Result<Vec<Cost>, ParseError> {
    let tokens = tokenize::tokenize(cost_text);
    if tokens.is_empty() {
        return Err(ParseError::Unparsed(cost_text.to_string()));
    }
    let mut stream = grammar::TokenStream::new(&tokens, cost_text);
    let cost_asts = grammar::cost::parse_costs(&mut stream)?;
    ensure_line_consumed(&mut stream)?;
    if cost_asts.is_empty() {
        return Err(ParseError::Unparsed(cost_text.to_string()));
    }
    let mut ctx = lower::LoweringContext::with_scope(scope);
    cost_asts
        .iter()
        .map(|c| lower::lower_cost(c, &mut ctx))
        .collect()
}

fn parse_trigger_header(
    prefix: &str,
    scope: lower::LowerScope,
    effects: &[Effect],
) -> Result<
    (
        mtg_ir::trigger::Trigger,
        Option<Condition>,
        Option<mtg_ir::trigger::TriggerZones>,
    ),
    ParseError,
> {
    let tokens = tokenize::tokenize(prefix);
    let mut stream = grammar::TokenStream::new(&tokens, prefix);
    let Some((trigger_ast, intervening_ast)) =
        grammar::trigger::parse_trigger_head(&mut stream, false)?
    else {
        return Err(ParseError::Unparsed(prefix.to_string()));
    };
    ensure_line_consumed(&mut stream)?;
    let mut ctx = lower::LoweringContext::with_scope(scope);
    ctx.is_triggered = true;
    let trigger = lower::lower_trigger(&trigger_ast, &mut ctx)?;
    let intervening_if = intervening_ast
        .as_ref()
        .map(|c| lower::lower_condition(c, &mut ctx))
        .transpose()?;
    let functions_in = lower::infer_trigger_zones(&trigger, effects, intervening_if.as_ref());
    Ok((trigger, intervening_if, functions_in))
}

#[derive(Clone)]
enum LineGate {
    Solved,
    Charge(u32),
    Harnessed,
    MaxSpeed,
    AnchorWord(String),
}

const GATE_WORDS: [(&str, LineGate); 3] = [
    ("solved - ", LineGate::Solved),
    ("\u{221e} - ", LineGate::Harnessed),
    ("max speed - ", LineGate::MaxSpeed),
];

impl LineGate {
    fn condition(&self) -> mtg_ir::trigger::Condition {
        match self {
            Self::AnchorWord(word) => mtg_ir::trigger::Condition::ChoseWord(word.clone()),
            Self::Solved => mtg_ir::trigger::Condition::Solved,
            Self::Charge(min) => mtg_ir::trigger::Condition::CounterRange {
                counter: mtg_ir::obj_ref::CounterKind::Charge,
                min: *min,
                max: None,
            },
            Self::Harnessed => mtg_ir::trigger::Condition::YouControl(mtg_ir::Filter::And(vec![
                mtg_ir::Filter::SelfRef,
                mtg_ir::Filter::Harnessed,
            ])),
            Self::MaxSpeed => mtg_ir::trigger::Condition::max_speed(),
        }
    }

    fn restriction(&self) -> mtg_ir::ability::ActivationRestriction {
        match self {
            Self::Solved => mtg_ir::ability::ActivationRestriction::Solved,
            Self::Charge(min) => mtg_ir::ability::ActivationRestriction::ChargeAtLeast(*min),
            Self::Harnessed | Self::MaxSpeed | Self::AnchorWord(_) => {
                mtg_ir::ability::ActivationRestriction::OnlyIf(Box::new(self.condition()))
            }
        }
    }
}

fn anchor_words(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            line.trim()
                .strip_suffix('.')?
                .split_once(" enters, choose ")
        })
        .filter_map(|(_, words)| words.split_once(" or "))
        .flat_map(|(one, other)| [one.to_string(), other.to_string()])
        .collect()
}

fn anchored_line<'a>(line: &'a str, words: &[String]) -> Option<(&'a str, LineGate)> {
    let (word, rest) = line
        .trim_start_matches(['\u{2022}', ' '])
        .split_once(" - ")?;
    let anchor = words
        .iter()
        .find(|known| known.eq_ignore_ascii_case(word))?;
    Some((rest, LineGate::AnchorWord(anchor.clone())))
}

fn parse_station_line(line: &str) -> Option<(u32, &str)> {
    let (head, rest) = line.split_once('|')?;
    let min = head.trim().strip_suffix('+')?.trim().parse().ok()?;
    Some((min, rest.trim()))
}

fn gate_trigger(trigger: &mut mtg_ir::trigger::TriggeredAbility, gate: Condition) {
    let gate = Condition::AsItTriggers(Box::new(gate));
    trigger.intervening_if = Some(match trigger.intervening_if.take() {
        Some(printed) => Condition::All(vec![gate, printed]),
        None => gate,
    });
}

fn apply_line_gates(
    abilities: &mut [Ability],
    line_starts: &[(usize, String)],
    gated_lines: &[(usize, LineGate)],
) -> Result<(), ParseError> {
    for (i, line_gate) in gated_lines {
        let i = *i;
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
                Ability::Triggered(t) => gate_trigger(t, gate),
                Ability::Activated { restrictions, .. } => {
                    restrictions.push(line_gate.restriction());
                }
                _ => return Err(ParseError::Unparsed(line.clone())),
            }
        }
    }
    Ok(())
}

fn parse_class_bar(line: &str) -> Option<(&str, u32)> {
    let (cost, level) = line.trim_end_matches('.').rsplit_once(": Level ")?;
    let level: u32 = level.trim().parse().ok()?;
    (level >= 2 && cost.starts_with('{')).then_some((cost, level))
}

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
                Ability::Triggered(t) => gate_trigger(t, gate),
                Ability::Activated { restrictions, .. } => restrictions.push(
                    mtg_ir::ability::ActivationRestriction::ClassLevelAtLeast(level),
                ),
                _ => return Err(ParseError::Unparsed(line.clone())),
            }
        }
    }
    Ok(())
}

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

fn parse_plain_pt(line: &str) -> Option<(i32, i32)> {
    let (p, t) = line.trim().split_once('/')?;
    Some((p.trim().parse().ok()?, t.trim().parse().ok()?))
}

fn is_mode_line(trimmed: &str) -> bool {
    trimmed.starts_with('•')
        || trimmed.starts_with('*')
        || (trimmed.starts_with('-') && !trimmed.starts_with("--"))
        || trimmed.starts_with("{P}")
        || trimmed.starts_with("+ {")
}

fn parse_mode(full_text: &str, scope: lower::LowerScope) -> Result<mtg_ir::mode::Mode, ParseError> {
    let mut text = full_text.trim();
    let mut pawprints = 0u32;
    let mut costs = Vec::new();
    while let Some(rest) = text.strip_prefix("{P}") {
        pawprints += 1;
        text = rest;
    }
    if pawprints > 0 {
        text = text.trim_start_matches([' ', '-']).trim();
    } else if let Some(rest) = text.strip_prefix("+ ")
        && let Some((cost_text, effect_text)) = rest.split_once(" - ")
    {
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
    for a in ast.flatten() {
        let mut dummy_costs = Vec::new();
        match lower::lower_ability(&a, scope, &mut dummy_costs)? {
            Ability::Spell(effs) => effects.extend(effs),
            _ => return Err(ParseError::Unparsed(text.to_string())),
        }
    }
    if effects.is_empty() {
        return Err(ParseError::Unparsed(text.to_string()));
    }
    Ok(mtg_ir::mode::Mode {
        description: text.to_string(),
        effects,
        costs,
        pawprints,
    })
}

fn parse_named_mode(
    text: &str,
    scope: lower::LowerScope,
) -> Result<mtg_ir::mode::Mode, ParseError> {
    let unparsed = || ParseError::Unparsed(text.to_string());
    let (name, rest) = text.split_once(" - ").ok_or_else(unparsed)?;
    let mode = parse_mode(&format!("+ {rest}"), scope)?;
    if mode.costs.is_empty() {
        return Err(unparsed());
    }
    Ok(mtg_ir::mode::Mode {
        description: format!("{name} - {}", mode.description),
        ..mode
    })
}

fn ensure_line_consumed(stream: &mut grammar::TokenStream) -> Result<(), ParseError> {
    while stream.peek_token() == Some(&tokenize::Token::Period) {
        stream.next();
    }
    if stream.has_more() {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    Ok(())
}

pub fn text_as_cast_for(keyword: KeywordId, text: &str) -> Option<String> {
    match keyword {
        KeywordId::Cleave => Some(cleave::cleaved_text(text)),
        KeywordId::Overload => Some(overload::overloaded_text(text)),
        _ => None,
    }
}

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

enum PartnerLine {
    Plain(KeywordId),
    With(String),
}

fn partner_line(line: &str) -> Option<PartnerLine> {
    let line = line.trim().trim_end_matches('.');
    if let Some(name) = strip_prefix_ignore_case(line, "partner with ") {
        return Some(PartnerLine::With(name.to_string()));
    }
    let keyword = match line.to_ascii_lowercase().as_str() {
        "choose a background" => KeywordId::ChooseABackground,
        "doctor's companion" => KeywordId::DoctorsCompanion,
        "partner" => KeywordId::Partner,
        other if other.starts_with("partner -") => KeywordId::Partner,
        _ => return None,
    };
    Some(PartnerLine::Plain(keyword))
}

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

fn keyword_line_modifications(
    stream: &mut grammar::TokenStream,
    scope: lower::LowerScope,
) -> Result<Option<Vec<mtg_ir::ContinuousModification>>, ParseError> {
    let Some((keywords, abilities)) = grammar::try_parse_keyword_line_full(stream) else {
        return Ok(None);
    };
    let mut granted: Vec<_> = keywords
        .into_iter()
        .map(mtg_ir::ContinuousModification::AddKeyword)
        .collect();
    for ability in abilities {
        let mut ctx = lower::LoweringContext::with_scope(scope);
        granted.push(mtg_ir::ContinuousModification::AddAbility(Box::new(
            Ability::KeywordWith(lower::lower_keyword_ability(&ability, &mut ctx)?),
        )));
    }
    Ok(Some(granted))
}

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
    if let Some(text) = oracle_text.filter(|text| cleave::has_bracketed_text(text)) {
        let parse = |text: &str| {
            parse_single_face(
                name,
                mana_cost,
                type_line,
                Some(text),
                power,
                toughness,
                loyalty,
                defense,
            )
        };
        let mut face = parse(&cleave::printed_text(text))?;
        let cleaved = parse(&cleave::cleaved_text(text))?;
        if !cleave::join_cleaved(&mut face, cleaved.abilities, text) {
            return Err(ParseError::Unparsed("Cleave".to_string()));
        }
        return Ok(face);
    }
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

    let prize = oracle_text.and_then(prize::split_off_the_prize);
    let oracle_text = prize.as_ref().map(|p| p.rest.as_str()).or(oracle_text);

    let mut keywords: Vec<KeywordId> = Vec::new();
    let mut abilities: Vec<Ability> = Vec::new();
    let mut line_starts: Vec<(usize, String)> = Vec::new();
    let mut gated_lines: Vec<(usize, LineGate)> = Vec::new();
    let mut station_min: Option<u32> = None;
    let mut station_striations: Vec<u32> = Vec::new();
    let mut additional_costs: Vec<Cost> = Vec::new();
    let mut enchant_filter = None;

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
                    keyword: None,
                });
            }
        }
    }

    let is_permanent = !parsed_types
        .card_types
        .iter()
        .any(|ct| matches!(ct, CardType::Instant | CardType::Sorcery));
    let scope = lower::LowerScope::for_card_kind(
        parsed_cost.as_ref().is_some_and(|c| c.x > 0)
            || oracle_text.is_some_and(turns_face_up_for_x),
        is_permanent,
    );

    if let Some(text) = oracle_text {
        let normalized = normalize_oracle_text(text, name);

        let anchors = anchor_words(&normalized);
        let mut lines = normalized.lines().peekable();
        while let Some(raw_line) = lines.next() {
            let mut line = raw_line.trim();
            let mut word_gate = None;
            if let Some((rest, gate)) = anchored_line(line, &anchors) {
                line = rest.trim();
                word_gate = Some(gate);
            }
            if let Some((rest, gate)) = GATE_WORDS
                .into_iter()
                .find_map(|(words, gate)| Some((strip_prefix_ignore_case(line, words)?, gate)))
            {
                line = rest.trim();
                word_gate = Some(gate);
            }
            if let Some((min, rest)) = parse_station_line(line) {
                station_min = Some(min);
                station_striations.push(min);
                line = rest;
            }
            match partner_line(line) {
                Some(PartnerLine::Plain(keyword)) if !keywords.contains(&keyword) => {
                    keywords.push(keyword);
                }
                Some(PartnerLine::With(name)) => {
                    line_starts.push((abilities.len(), line.to_string()));
                    abilities.push(Ability::KeywordWith(mtg_ir::KeywordAbility::with_quality(
                        KeywordId::Partner,
                        mtg_ir::KeywordQuality::Filter(mtg_ir::Filter::Named(name)),
                    )));
                }
                _ => {}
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
            if let Some(gate) = word_gate {
                gated_lines.push((line_starts.len() - 1, gate));
            }

            if let Some(counts) = backup::parse_backup_line(line) {
                abilities.extend(counts.into_iter().map(backup::backup_ability));
                continue;
            }
            if line.trim_end_matches('.').eq_ignore_ascii_case("station") {
                station_min = None;
                abilities.push(Ability::Activated {
                    costs: vec![mtg_ir::cost::Cost::Station],
                    effects: vec![Effect::StationCounters],
                    is_mana_ability: false,
                    restrictions: vec![mtg_ir::ability::ActivationRestriction::SorcerySpeed],
                    keyword: Some(mtg_ir::KeywordId::Station),
                });
                continue;
            }
            if let Some(min) = station_min {
                let tokens = tokenize::tokenize(line);
                let mut stream = grammar::TokenStream::new(&tokens, line);
                if let Some(granted) = keyword_line_modifications(&mut stream, scope)? {
                    for modification in granted {
                        abilities.push(Ability::Static(mtg_ir::ability::StaticAbility {
                            filter: mtg_ir::Filter::SelfRef,
                            modifications: vec![modification],
                            condition: Some(LineGate::Charge(min).condition()),
                            replacement: None,
                        }));
                    }
                    continue;
                }
                gated_lines.push((line_starts.len() - 1, LineGate::Charge(min)));
            }

            if let Some(condition) = parse_to_solve_line(line) {
                let tokens = tokenize::tokenize(condition);
                let mut stream = grammar::TokenStream::new(&tokens, condition);
                let cond_ast = grammar::condition::parse_condition(&mut stream)?;
                ensure_line_consumed(&mut stream)?;
                let mut ctx = lower::LoweringContext::with_scope(scope);
                ctx.is_triggered = true;
                let cond = lower::lower_condition(&cond_ast, &mut ctx)?;
                let not_solved = Condition::Not(Box::new(Condition::Solved));
                let trigger = mtg_ir::trigger::Trigger::Phase {
                    step: mtg_ir::trigger::StepPattern::BeginningOfEndStep,
                    whose: mtg_ir::trigger::PlayerFilter::You,
                };
                let effects = vec![Effect::BecomeSolved];
                let intervening_if = Condition::All(vec![cond, not_solved]);
                let functions_in =
                    lower::infer_trigger_zones(&trigger, &effects, Some(&intervening_if));
                abilities.push(Ability::Triggered(mtg_ir::trigger::TriggeredAbility {
                    trigger,
                    effects,
                    optional: false,
                    intervening_if: Some(intervening_if),
                    limit: None,
                    functions_in,
                }));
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
                        abilities.push(Ability::Activated {
                            costs: parse_cost_prefix(&cost, scope)?,
                            effects: vec![modal],
                            is_mana_ability: false,
                            restrictions: Vec::new(),
                            keyword: None,
                        });
                    }
                }
                continue;
            }
            if let Some(line_parts) = parse_meld_line(line) {
                let effects = vec![Effect::Meld {
                    partner: line_parts.partner.clone(),
                    into: line_parts.into,
                }];
                let ability = match &line_parts.prefix {
                    MeldPrefix::Cost(cost) => Ability::Activated {
                        costs: parse_cost_prefix(cost, scope)?,
                        effects,
                        is_mana_ability: false,
                        restrictions: Vec::new(),
                        keyword: None,
                    },
                    MeldPrefix::Trigger(prefix) => {
                        let (trigger, _, functions_in) =
                            parse_trigger_header(prefix, scope, &effects)?;
                        let intervening_if = Some(Condition::CanMeldWith {
                            partner: line_parts.partner,
                        });
                        Ability::Triggered(mtg_ir::trigger::TriggeredAbility {
                            trigger,
                            effects,
                            optional: false,
                            intervening_if,
                            limit: None,
                            functions_in,
                        })
                    }
                };
                abilities.push(ability);
                continue;
            }
            if let Some(eff) = parse_pile_line(line) {
                abilities.push(Ability::Spell(vec![eff]));
                continue;
            }

            if let Some(header) = parse_modal_header(line, scope)? {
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
                if header.chooser == mtg_ir::mode::ModeChooser::Opponent
                    && mode_texts
                        .iter()
                        .any(|text| text.to_ascii_lowercase().contains("that player"))
                {
                    return Err(ParseError::Unparsed(line.to_string()));
                }
                let mut modes = Vec::new();
                for m_text in mode_texts {
                    modes.push(if header.named_costs {
                        parse_named_mode(&m_text, scope)?
                    } else {
                        parse_mode(&m_text, scope)?
                    });
                }
                let modal = Effect::Modal(mtg_ir::mode::Modes {
                    selection: header.selection,
                    instead: header.instead,
                    allow_repeat: header.allow_repeat,
                    chooser: header.chooser,
                    modes,
                });
                match header.trigger_prefix {
                    None => abilities.push(Ability::Spell(vec![modal])),
                    Some(prefix) => {
                        let effects = vec![modal];
                        let (trigger, intervening_if, functions_in) =
                            parse_trigger_header(&prefix, scope, &effects)?;
                        abilities.push(Ability::Triggered(mtg_ir::trigger::TriggeredAbility {
                            trigger,
                            effects,
                            optional: false,
                            intervening_if,
                            limit: None,
                            functions_in,
                        }));
                    }
                }
                continue;
            }

            if let Some((lit, body)) = parse_visit_line(line) {
                let numbers = if lit.is_empty() {
                    mtg_ir::trigger::VisitNumbers::CardLights
                } else {
                    mtg_ir::trigger::VisitNumbers::Explicit(lit)
                };
                let tokens = tokenize::tokenize(body);
                let mut stream = grammar::TokenStream::new(&tokens, body);
                let ast = grammar::trigger::parse_triggered_body(
                    &mut stream,
                    ast::TriggerAst::Whenever {
                        pattern: ast::EventPatternAst::RollsToVisit {
                            player: mtg_ir::trigger::PlayerFilter::You,
                            numbers,
                        },
                        one_or_more: false,
                    },
                    None,
                )?;
                ensure_line_consumed(&mut stream)?;
                abilities.push(lower::lower_ability(&ast, scope, &mut additional_costs)?);
                continue;
            }

            if let Some((cost, level)) = parse_class_bar(line) {
                abilities.push(Ability::Activated {
                    costs: parse_cost_prefix(cost, scope)?,
                    effects: vec![Effect::SetClassLevel { level }],
                    is_mana_ability: false,
                    restrictions: vec![
                        mtg_ir::ability::ActivationRestriction::SorcerySpeed,
                        mtg_ir::ability::ActivationRestriction::ClassLevelIs(level - 1),
                    ],
                    keyword: None,
                });
                continue;
            }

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
                    let Some(granted) = keyword_line_modifications(&mut stream, scope)? else {
                        return Err(ParseError::Unparsed(next.to_string()));
                    };
                    modifications.extend(granted);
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
            let tokens = tokenize::tokenize(line);
            if tokens.is_empty() {
                continue;
            }

            let mut stream = grammar::TokenStream::new(&tokens, line);

            if let Some((kws, extra)) = grammar::try_parse_keyword_line_full(&mut stream) {
                for kw in kws {
                    if !keywords.contains(&kw) {
                        keywords.push(kw);
                    }
                    abilities.push(Ability::Keyword(kw));
                }
                for ability in extra {
                    let mut ctx = lower::LoweringContext::with_scope(scope);
                    abilities.push(Ability::KeywordWith(lower::lower_keyword_ability(
                        &ability, &mut ctx,
                    )?));
                }
                continue;
            }

            let mut line_additional = Vec::new();
            let parsed_ab = grammar::parse_line(&mut stream, &mut line_additional)?;
            ensure_line_consumed(&mut stream)?;
            for c in line_additional {
                let mut cost_ctx = lower::LoweringContext::with_scope(scope);
                additional_costs.push(lower::lower_cost(&c, &mut cost_ctx)?);
            }

            if let Some(ast) = parsed_ab {
                for a in ast.flatten() {
                    if let ast::AbilityAst::Enchant(np) = a {
                        let filter = lower::lower_filter(&np)?;
                        enchant_filter = Some(match enchant_filter.take() {
                            Some(first) => mtg_ir::Filter::And(vec![first, filter]),
                            None => filter,
                        });
                    } else {
                        let ab = lower::lower_ability(&a, scope, &mut additional_costs)?;
                        if let Ability::Keyword(kw) = ab
                            && !keywords.contains(&kw)
                        {
                            keywords.push(kw);
                        }
                        let unattach = reconfigure::unattach_ability(&ab);
                        abilities.push(ab);
                        if let Some(unattach) = unattach {
                            let [attach_words, unattach_words] = reconfigure::words(line);
                            line_starts.pop();
                            line_starts.push((abilities.len() - 1, attach_words));
                            line_starts.push((abilities.len(), unattach_words));
                            abilities.push(unattach);
                        }
                    }
                }
            }

            let rolls_a_die = abilities.last().is_some_and(|ab| {
                ab.effects()
                    .last()
                    .is_some_and(|e| matches!(e, Effect::RollDie { .. }))
            });
            if rolls_a_die && let Some(last_ab) = abilities.last_mut() {
                let mut rows = Vec::new();
                while let Some(&next_line) = lines.peek() {
                    if let Some(row) = parse_die_table_row(next_line.trim(), scope)? {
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

    let mut parsed_power = parsed_power;
    let mut parsed_toughness = parsed_toughness;
    if let Some(ability) = station_creature_ability(
        &station_striations,
        &mut parsed_power,
        &mut parsed_toughness,
    ) {
        abilities.push(ability);
    }

    let mut real_additional = Vec::new();
    let mut alternative_costs = Vec::new();
    for c in additional_costs {
        match c {
            Cost::Morph(mc) => alternative_costs.push(Cost::Morph(mc)),
            Cost::Megamorph(mc) => alternative_costs.push(Cost::Megamorph(mc)),
            Cost::Disguise(mc) => alternative_costs.push(Cost::Disguise(mc)),
            Cost::Mutate(mc) => alternative_costs.push(Cost::Mutate(mc)),
            Cost::Mana(mc) => alternative_costs.push(Cost::Mana(mc)),
            other => real_additional.push(other),
        }
    }

    lower::name_that_player(&mut abilities)?;

    awaken::add_awaken_effect(&mut abilities);
    backup::give_the_abilities_below(&mut abilities);
    if let Some(prize) = &prize {
        prize::put_the_prize_in_place(&mut abilities, &parse_room_effects(&prize.prize)?);
    }
    cipher::add_encoding(&mut abilities);

    if overload::has_overload(&abilities)
        && let Some(text) = oracle_text
    {
        let overloaded = parse_single_face(
            name,
            mana_cost,
            type_line,
            Some(&overload::overloaded_text(text)),
            power,
            toughness,
            loyalty,
            defense,
        )?;
        if !overload::join_for_cast(&mut abilities, overloaded.abilities, KeywordId::Overload) {
            return Err(ParseError::Unparsed("Overload".to_string()));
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

fn station_creature_ability(
    station_striations: &[u32],
    parsed_power: &mut Option<i32>,
    parsed_toughness: &mut Option<i32>,
) -> Option<Ability> {
    let (Some(min), Some(power), Some(toughness)) = (
        station_striations.iter().copied().max(),
        *parsed_power,
        *parsed_toughness,
    ) else {
        return None;
    };
    *parsed_power = None;
    *parsed_toughness = None;
    Some(Ability::Static(mtg_ir::ability::StaticAbility {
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
    }))
}

fn parse_room_effects(room_text: &str) -> Result<Vec<Effect>, ParseError> {
    let face = parse_single_face(
        "Room",
        None,
        "Instant",
        Some(room_text),
        None,
        None,
        None,
        None,
    )?;
    let mut effects = Vec::new();
    for ability in face.abilities {
        let Ability::Spell(spell) = ability else {
            return Err(ParseError::Unparsed(room_text.to_string()));
        };
        effects.extend(spell);
    }
    if effects.is_empty() {
        return Err(ParseError::Unparsed(room_text.to_string()));
    }
    Ok(effects)
}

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
        let effects = parse_room_effects(effect).ok();
        rooms.push(mtg_ir::DungeonRoom {
            name: name.clone(),
            exits,
            effects,
            text: effect.clone(),
        });
    }
    Ok(rooms)
}
