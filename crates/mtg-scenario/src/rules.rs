//! Rules test language v2 parser and runner.

use crate::parser::{
    CardDefLine, ScenarioBlock, ScenarioCmd, TargetArg, parse_activate_args, parse_cast_args,
    parse_color_pairs, parse_repeat_count, parse_scenario_line, parse_zone_items,
};
use crate::runner::{dump_board_state, execute_step, format_side_by_side, total_in_zone};
use anyhow::{Result, anyhow};
use mtg_core::{
    CardCatalog, CardDef, FormatConfig, FreeMulligan, Game, GameStage, Qty, SimpleCatalog,
};
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepKind {
    Given,
    When,
    Then,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulesStep {
    pub line_num: usize,
    pub raw_text: String,
    pub kind: StepKind,
    pub cmd: ScenarioCmd,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulesTest {
    pub name: String,
    pub line_num: usize,
    pub pending: Option<String>,
    pub steps: Vec<RulesStep>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulesFile {
    pub path: PathBuf,
    pub rules: Vec<String>,
    pub title: String,
    pub cards: Vec<CardDefLine>,
    pub multifaces: Vec<ScenarioCmd>,
    pub tests: Vec<RulesTest>,
}

#[derive(Clone, Debug)]
pub enum TestStatus {
    Passed,
    Pending(String),
    Failed {
        error: String,
        line_num: usize,
        step_text: String,
        side_by_side: String,
        board_state: String,
    },
    UnexpectedPass {
        pending_reason: String,
    },
}

#[derive(Clone, Debug)]
pub struct TestResult {
    pub name: String,
    pub status: TestStatus,
}

#[derive(Clone, Debug)]
pub struct RulesFileResult {
    pub path: PathBuf,
    pub rules: Vec<String>,
    pub title: String,
    pub test_results: Vec<TestResult>,
}

#[derive(Clone, Debug, Default)]
pub struct RulesSuiteResult {
    pub files_run: usize,
    pub passed: usize,
    pub pending: usize,
    pub failed: usize,
    pub failures: Vec<String>,
}

static RE_RULE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^rule\s+([0-9a-z_.]+)$"#).unwrap());
static RE_TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^title\s+(.+)$"#).unwrap());
static RE_TEST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^test\s+"(.+)"$"#).unwrap());
static RE_PENDING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^pending\s+"([^"]+)"$"#).unwrap());

// Step regexes
static RE_TURN_READABLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^turn\s+(\d+)\s+([^,]+?)(?:,\s*|\s+)seat\s+(\d+)$"#).unwrap());
static RE_LIFE_READABLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+life\s+is\s+(-?\d+)$"#).unwrap());
static RE_MANA_READABLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat\s+(\d+)\s+mana\s+([a-zA-Z]+)(?:\s+is|:)\s*(\d+)$"#).unwrap()
});
static RE_PILES_CARD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+piles\s+("([^"]+)"|.+?):\s*(\d+)$"#).unwrap());
static RE_SICK_CARD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^(?:seat\s+(\d+)\s+)?("([^"]+)"|.+?)\s+is\s+summoning\s+sick$"#).unwrap()
});
static RE_ZONE_HAS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat\s+(\d+)\s+(battlefield|hand|graveyard|library|exile|stack)\s+has\s+(.+)$"#)
        .unwrap()
});
static RE_ZONE_EMPTY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat\s+(\d+)\s+(battlefield|hand|graveyard|library|exile|stack)\s+is\s+empty$"#)
        .unwrap()
});
static RE_COMBAT_STATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^("[^"]+"|.+?)\s+is\s+(not\s+)?(attacking|blocking|blocked|unblocked)(?:\s+seat\s+(\d+))?$"#,
    )
    .unwrap()
});
static RE_TAPPED_CARD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^(?:seat\s+(\d+)\s+)?("([^"]+)"|.+?)\s+is\s+tapped$"#).unwrap());
static RE_UNTAPPED_CARD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^(?:seat\s+(\d+)\s+)?("([^"]+)"|.+?)\s+is\s+untapped$"#).unwrap()
});
static RE_COUNTERS_CARD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^(?:seat\s+(\d+)\s+)?("([^"]+)"|.+?)\s+has\s+(\d+)\s+([^\s]+)\s+counters$"#)
        .unwrap()
});
static RE_DAMAGE_CARD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^(?:seat\s+(\d+)\s+)?("([^"]+)"|.+?)\s+has\s+(\d+)\s+damage$"#).unwrap()
});
static RE_PT_CARD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^(?:seat\s+(\d+)\s+)?("([^"]+)"|.+?)\s+is\s+(-?\d+)/(-?\d+)$"#).unwrap()
});
static RE_CAN_CAST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+can\s+cast\s+("([^"]+)"|.+)$"#).unwrap());
static RE_CANNOT_CAST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+cannot\s+cast\s+("([^"]+)"|.+)$"#).unwrap());
static RE_CAN_ACTIVATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^seat\s+(\d+)\s+(can|cannot)\s+activate\s+("([^"]+)"|.+?)(?:\s+ability\s+(\d+))?$"#,
    )
    .unwrap()
});
static RE_CANNOT_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat\s+(\d+)\s+cannot\s+block\s+with\s+("([^"]+)"|.+)$"#).unwrap()
});
static RE_ASKED_TO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+is\s+asked\s+to\s+(.+)$"#).unwrap());
static RE_DUNGEON_IS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat\s+(\d+)\s+dungeon is\s+(.+?)\s+in room\s+(.+)$"#).unwrap()
});
static RE_NO_DUNGEON: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+has no dungeon$"#).unwrap());
static RE_COMPLETED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+has completed\s+(\d+)\s+dungeons?$"#).unwrap());
static RE_LOST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+has\s+lost$"#).unwrap());
static RE_SUBJECT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+(.+)$"#).unwrap());
static RE_CASTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^casts\s+(unpaid\s+)?("([^"]+)"|.+?)((?:\s+(?:without\s+paying|targeting\s|sacrificing\s|modes\s|x\s+\d).*)?)$"#)
        .unwrap()
});
static RE_CAST_TARGETS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"targeting\s+(.+?)(?:\s+(?:sacrificing|modes|without\s+paying|x\s+\d).*)?$"#)
        .unwrap()
});
static RE_CAST_SACRIFICE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"sacrificing\s+("[^"]+"|.+?)(?:\s+(?:targeting|modes|without\s+paying|x\s+\d).*)?$"#,
    )
    .unwrap()
});
static RE_CAST_MODES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"modes\s+(\d+(?:\s*,\s*\d+)*)"#).unwrap());
static RE_CAST_X: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"x\s+(\d+)"#).unwrap());
static RE_ATTACKS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^attacks\s+with\s+(.+)$"#).unwrap());
static RE_BLOCKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^blocks\s+(.+)$"#).unwrap());
static RE_BLOCK_PART: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^("[^"]+"|.+?)\s+with\s+("[^"]+"|.+?)(?:\s+x(\d+))?(?:\s+each\s+(\d+))?(?:\s+joining\s+block\s+(\d+))?$"#)
        .unwrap()
});
static RE_ACTIVATES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^activates\s+("([^"]+)"|.+?)((?:\s+(?:ability\s+\d+|loyalty\s+\S+|x\d+|targeting\s|sacrificing\s|choosing\s).*)?)$"#)
        .unwrap()
});
static RE_TARGET_ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"seat\s+(\d+)(?:\s+"([^"]+)")?"#).unwrap());
static RE_RECORDING_REPEATS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^the recording repeats\s+(.+?)(?:\s+times)?$"#).unwrap());
static RE_MANA_HAS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+has\s+(\d+)\s+([a-zA-Z]+)\s+mana$"#).unwrap());
static RE_PILES_HAS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat\s+(\d+)\s+has\s+(\d+)\s+piles?\s+of\s+("([^"]+)"|.+)$"#).unwrap()
});
static RE_LEGAL_TARGETS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^the legal targets for target\s+(\d+)\s+are\s+(.+)$"#).unwrap());
static RE_QUESTION_SAYS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^the question from\s+"([^"]+)"\s+says:\s*(.+)$"#).unwrap());
static RE_GAME_OVER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^the game is over(?:\s+and\s+seat\s+(\d+)\s+won)?$"#).unwrap());

pub fn parse_rules(content: &str, path: PathBuf) -> Result<RulesFile> {
    let mut rules = Vec::new();
    let mut title = String::new();
    let mut cards = Vec::new();
    let mut multifaces = Vec::new();
    let mut tests = Vec::new();

    let mut current_test: Option<RulesTest> = None;
    let mut prev_kind: Option<StepKind> = None;

    for (line_idx, raw_line) in content.lines().enumerate() {
        let line_num = line_idx + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        // Header rule
        if let Some(caps) = RE_RULE.captures(trimmed) {
            rules.push(caps.get(1).unwrap().as_str().to_string());
            continue;
        }

        // Header title
        if let Some(caps) = RE_TITLE.captures(trimmed) {
            title = caps.get(1).unwrap().as_str().to_string();
            continue;
        }

        // Card definition
        if trimmed.starts_with("card ")
            && let Some(ScenarioCmd::Card(card)) = parse_scenario_line(trimmed)?
        {
            cards.push(card);
            continue;
        }

        // Multiface definition
        if trimmed.starts_with("multiface ")
            && let Some(cmd @ ScenarioCmd::MultiFace { .. }) = parse_scenario_line(trimmed)?
        {
            multifaces.push(cmd);
            continue;
        }

        // Test definition
        if let Some(caps) = RE_TEST.captures(trimmed) {
            if let Some(test) = current_test.take() {
                tests.push(test);
            }
            let name = caps.get(1).unwrap().as_str().to_string();
            current_test = Some(RulesTest {
                name,
                line_num,
                pending: None,
                steps: Vec::new(),
            });
            prev_kind = None;
            continue;
        }

        // Test contents
        if let Some(ref mut test) = current_test {
            if let Some(caps) = RE_PENDING.captures(trimmed) {
                test.pending = Some(caps.get(1).unwrap().as_str().to_string());
                continue;
            }

            let (kind, rest) = parse_step_kind_and_rest(trimmed, prev_kind, line_num)?;
            prev_kind = Some(kind);

            let cmd = parse_step_body(kind, rest, line_num)?;
            test.steps.push(RulesStep {
                line_num,
                raw_text: trimmed.to_string(),
                kind,
                cmd,
            });
            continue;
        }

        // Fallback for file-level command or unknown
        return Err(anyhow!(
            "Line {line_num}: Unexpected line outside test: '{trimmed}'"
        ));
    }

    if let Some(test) = current_test.take() {
        tests.push(test);
    }

    Ok(RulesFile {
        path,
        rules,
        title,
        cards,
        multifaces,
        tests,
    })
}

pub fn parse_rules_file(path: &Path) -> Result<RulesFile> {
    let content = fs::read_to_string(path)?;
    parse_rules(&content, path.to_path_buf())
}

/// The targets a sentence lists, such as `seat 2 "Test Bear" and seat 1`.
fn parse_target_list(text: &str) -> Result<Vec<TargetArg>> {
    let mut targets = Vec::new();
    for caps in RE_TARGET_ITEM.captures_iter(text) {
        let seat = caps[1].parse::<usize>()?;
        targets.push(match caps.get(2) {
            Some(name) => TargetArg::Object {
                seat,
                name: name.as_str().to_string(),
            },
            None => TargetArg::Player(seat),
        });
    }
    Ok(targets)
}

/// A card name written with or without quotes.
fn bare_name(text: &str) -> String {
    text.trim().trim_matches('"').to_string()
}

/// A step that names who acts: the decision must belong to that seat.
fn as_seat(seat: usize, cmd: ScenarioCmd) -> ScenarioCmd {
    ScenarioCmd::As {
        seat,
        cmd: Box::new(cmd),
    }
}

fn parse_attack_sentence(seat: usize, body: &str, refused: bool) -> Result<ScenarioCmd> {
    let default_def = if seat == 1 { 2 } else { 1 };
    let mut attacks = Vec::new();
    for part in body.trim().split(" and ") {
        let mut p = part.trim();
        let mut defender = default_def;
        let mut defender_object = None;
        if let Some((left, def_str)) = p
            .rsplit_once(" against seat ")
            .or_else(|| p.rsplit_once(" defender seat "))
            .or_else(|| p.rsplit_once(" defender "))
        {
            p = left.trim();
            // `against seat 2 "Test Walker"` attacks a planeswalker or battle of that seat.
            let def_str = def_str.trim();
            let (seat_text, object) = match def_str.split_once(' ') {
                Some((seat_text, object)) => (seat_text, Some(bare_name(object.trim()))),
                None => (def_str, None),
            };
            defender = seat_text.parse::<usize>()?;
            defender_object = object;
        }
        let (name_part, qty) = if let Some((left, qty_str)) = p.rsplit_once(" x") {
            (left.trim(), qty_str.trim().parse::<i64>()?)
        } else {
            (p, 1i64)
        };
        attacks.push((bare_name(name_part), qty, defender, defender_object));
    }
    Ok(as_seat(seat, ScenarioCmd::Attack { attacks, refused }))
}

fn parse_block_sentence(seat: usize, body: &str, refused: bool) -> Result<ScenarioCmd> {
    let mut blocks = Vec::new();
    for part in body.trim().split(" and ") {
        let caps = RE_BLOCK_PART
            .captures(part.trim())
            .ok_or_else(|| anyhow!("Bad block '{part}'"))?;
        let number = |i: usize| caps.get(i).map(|m| m.as_str().parse::<i64>()).transpose();
        blocks.push(ScenarioBlock {
            attacker: bare_name(&caps[1]),
            blocker: bare_name(&caps[2]),
            qty: number(3)?.unwrap_or(1),
            each: number(4)?,
            with: number(5)?
                .map(|w| usize::try_from(w - 1))
                .transpose()
                .map_err(|_| anyhow!("Blocks count from 1"))?,
        });
    }
    Ok(as_seat(seat, ScenarioCmd::Block { blocks, refused }))
}

fn parse_cast_sentence(seat: usize, verb: &str) -> Result<Option<ScenarioCmd>> {
    let Some(caps) = RE_CASTS.captures(verb) else {
        return Ok(None);
    };
    let rest = &caps[4];
    let auto_pay = caps.get(1).is_none() && !rest.contains("without paying");
    let name = bare_name(&caps[2]);
    let targets = match RE_CAST_TARGETS.captures(rest) {
        Some(t) => parse_target_list(&t[1])?,
        None => Vec::new(),
    };
    let sacrifice = RE_CAST_SACRIFICE.captures(rest).map(|m| bare_name(&m[1]));
    let mut modes = Vec::new();
    if let Some(m) = RE_CAST_MODES.captures(rest) {
        for part in m[1].split(',') {
            modes.push(part.trim().parse::<usize>()?);
        }
    }
    let x = RE_CAST_X
        .captures(rest)
        .map(|m| m[1].parse::<i64>())
        .transpose()?;
    Ok(Some(as_seat(
        seat,
        ScenarioCmd::Cast {
            name,
            targets,
            sacrifice,
            auto_pay,
            modes,
            x,
        },
    )))
}

fn parse_activate_sentence(seat: usize, verb: &str) -> Result<Option<ScenarioCmd>> {
    let Some(caps) = RE_ACTIVATES.captures(verb) else {
        return Ok(None);
    };
    let name = caps
        .get(2)
        .map_or_else(|| caps[1].trim().to_string(), |m| m.as_str().to_string());
    let legacy = caps[3]
        .replace(" targeting ", " target ")
        .replace(" and seat ", " target seat ")
        .replace(" sacrificing ", " sacrifice ")
        .replace(" choosing ", " ");
    let args = parse_activate_args(&legacy)?;
    Ok(Some(ScenarioCmd::Activate {
        seat,
        name,
        qty: args.qty,
        ability_index: args.ability_index,
        loyalty: args.loyalty,
        targets: args.targets,
        color: args.color,
        colors: args.colors,
        sacrifice: args.sacrifice,
    }))
}

/// A `when` step in its readable form, such as `seat 1 casts Test Bolt targeting seat 2`.
fn parse_when_sentence(rest: &str) -> Result<Option<ScenarioCmd>> {
    if rest == "all pass" || rest == "pass all" {
        return Ok(Some(ScenarioCmd::PassAll));
    }
    if rest == "the recording starts" || rest == "the recording stops" {
        return Ok(Some(ScenarioCmd::Record {
            start: rest.ends_with("starts"),
        }));
    }
    if let Some(caps) = RE_RECORDING_REPEATS.captures(rest) {
        return Ok(Some(ScenarioCmd::Repeat(parse_repeat_count(&caps[1])?)));
    }
    let Some(caps) = RE_SUBJECT.captures(rest) else {
        return Ok(None);
    };
    let seat = caps[1].parse::<usize>()?;
    let verb = caps[2].trim();
    if let Some(cmd) = parse_cast_sentence(seat, verb)? {
        return Ok(Some(cmd));
    }
    if verb == "declares no attackers" {
        return Ok(Some(as_seat(
            seat,
            ScenarioCmd::Attack {
                attacks: Vec::new(),
                refused: false,
            },
        )));
    }
    if let Some(caps) = RE_ATTACKS.captures(verb) {
        return Ok(Some(parse_attack_sentence(seat, &caps[1], false)?));
    }
    if let Some(caps) = RE_BLOCKS.captures(verb) {
        return Ok(Some(parse_block_sentence(seat, &caps[1], false)?));
    }
    if let Some(cmd) = parse_activate_sentence(seat, verb)? {
        return Ok(Some(cmd));
    }
    let simple = match verb {
        "concedes" => return Ok(Some(ScenarioCmd::Concede { seat })),
        "passes" | "passes priority" => Some(ScenarioCmd::Pass),
        "pays automatically" => Some(ScenarioCmd::AutoPay),
        "cancels the cast" => Some(ScenarioCmd::CancelCast),
        "accepts the optional effect" => Some(ScenarioCmd::ChooseOptional(true)),
        "declines the optional effect" => Some(ScenarioCmd::ChooseOptional(false)),
        "pays the cost" => Some(ScenarioCmd::ChoosePay(true)),
        "declines to pay the cost" => Some(ScenarioCmd::ChoosePay(false)),
        "declines to copy" => Some(ScenarioCmd::ChooseCopy(None)),
        _ => None,
    };
    if let Some(cmd) = simple {
        return Ok(Some(as_seat(seat, cmd)));
    }
    let with_text = |prefix: &str| verb.strip_prefix(prefix).map(str::trim);
    let cmd = if let Some(name) = with_text("plays the land ").or_else(|| with_text("plays land "))
    {
        ScenarioCmd::PlayLand {
            name: bare_name(name),
        }
    } else if let Some(list) = with_text("targets ") {
        ScenarioCmd::ChooseTargets(parse_target_list(list)?)
    } else if let Some(list) = with_text("divides the amount ") {
        ScenarioCmd::DivideAmount(
            list.split(',')
                .map(|part| part.trim().parse::<u32>())
                .collect::<std::result::Result<Vec<_>, _>>()?,
        )
    } else if let Some(text) = with_text("divides damage ") {
        parse_scenario_line(&format!("damage {text}"))?
            .ok_or_else(|| anyhow!("Bad damage division"))?
    } else if let Some(text) = with_text("orders triggers ") {
        parse_scenario_line(&format!("order triggers {text}"))?
            .ok_or_else(|| anyhow!("Bad trigger order"))?
    } else if verb.trim() == "chooses no cards" {
        ScenarioCmd::ChooseGraveyardCards(Vec::new())
    } else if let Some(names) = with_text("chooses the cards ") {
        ScenarioCmd::ChooseGraveyardCards(
            names
                .split(',')
                .map(|name| bare_name(name.trim()))
                .collect(),
        )
    } else if let Some(option) = with_text("chooses the option ") {
        ScenarioCmd::ChooseNamed(option.to_lowercase())
    } else if let Some(name) = with_text("applies first the effect of ") {
        ScenarioCmd::ChooseReplacement(bare_name(name))
    } else if let Some(text) = with_text("chooses the source ") {
        let (targets, _) = parse_cast_args(&format!("target {text}"))?;
        match targets.into_iter().next() {
            Some(TargetArg::Object { seat, name }) => ScenarioCmd::ChooseDamageSource(seat, name),
            _ => return Err(anyhow!("Expected `chooses the source seat N \"Name\"`")),
        }
    } else if let Some(color) = with_text("chooses the color ") {
        ScenarioCmd::ChooseColor(bare_name(color))
    } else if let Some(text) = with_text("chooses the colors ") {
        ScenarioCmd::ChooseColors(parse_color_pairs(text)?)
    } else if let Some(text) = with_text("copies ") {
        let (targets, _) = parse_cast_args(&format!("target {text}"))?;
        match targets.into_iter().next() {
            Some(TargetArg::Object { seat, name }) => ScenarioCmd::ChooseCopy(Some((seat, name))),
            _ => return Err(anyhow!("Expected `copies seat N \"Name\"`")),
        }
    } else if let Some(text) = with_text("enchants ") {
        let (targets, _) = parse_cast_args(&format!("target {text}"))?;
        match targets.into_iter().next() {
            Some(TargetArg::Object { seat, name }) => ScenarioCmd::ChooseAttachment(seat, name),
            _ => return Err(anyhow!("Expected `enchants seat N \"Name\"`")),
        }
    } else if let Some(text) = with_text("chooses to attack ") {
        let (targets, _) = parse_cast_args(&format!("target {text}"))?;
        match targets.into_iter().next() {
            Some(TargetArg::Object { seat, name }) => {
                ScenarioCmd::ChooseAttackTarget(seat, Some(name))
            }
            Some(TargetArg::Player(seat)) => ScenarioCmd::ChooseAttackTarget(seat, None),
            None => return Err(anyhow!("Expected `chooses to attack seat N [\"Name\"]`")),
        }
    } else if with_text("remembers the library top").is_some() {
        ScenarioCmd::RememberLibraryTop(seat)
    } else if let Some(text) = with_text("arranges the library as ") {
        ScenarioCmd::OrderLibrary(text.split(',').map(bare_name).collect())
    } else if let Some(name) = with_text("chooses the dungeon ") {
        ScenarioCmd::ChooseDungeon(bare_name(name))
    } else if let Some(name) = with_text("chooses the room ") {
        ScenarioCmd::ChooseRoom(bare_name(name))
    } else if let Some(n) = with_text("keeps legend ") {
        ScenarioCmd::KeepLegend(n.parse::<usize>()?)
    } else if let Some(names) = with_text("discards ") {
        ScenarioCmd::Discard(
            names
                .split(',')
                .map(bare_name)
                .filter(|n| !n.is_empty())
                .collect(),
        )
    } else {
        return Ok(None);
    };
    Ok(Some(as_seat(seat, cmd)))
}

/// A `then` step in the readable forms that do not fit a single pattern.
fn parse_then_sentence(rest: &str) -> Result<Option<ScenarioCmd>> {
    if let Some(caps) = RE_MANA_HAS.captures(rest) {
        return Ok(Some(ScenarioCmd::ExpectMana {
            seat: caps[1].parse()?,
            color: caps[3].to_lowercase(),
            amount: caps[2].parse()?,
        }));
    }
    if let Some(caps) = RE_PILES_HAS.captures(rest) {
        return Ok(Some(ScenarioCmd::ExpectPiles {
            seat: caps[1].parse()?,
            name: bare_name(&caps[3]),
            piles: caps[2].parse()?,
        }));
    }
    if let Some(caps) = RE_LEGAL_TARGETS.captures(rest) {
        return Ok(Some(ScenarioCmd::ExpectLegalTargets {
            slot: caps[1].parse()?,
            targets: parse_target_list(&caps[2])?,
        }));
    }
    if let Some(caps) = RE_QUESTION_SAYS.captures(rest) {
        return Ok(Some(ScenarioCmd::ExpectQuestionText {
            source: caps[1].to_string(),
            text: caps[2].trim().to_string(),
        }));
    }
    match rest {
        "the question cannot be cancelled" => return Ok(Some(ScenarioCmd::ExpectCancelRefused)),
        "every effect did what its text says" => {
            return Ok(Some(ScenarioCmd::ExpectNoEffectMismatch));
        }
        _ => {}
    }
    if let Some(caps) = RE_GAME_OVER.captures(rest) {
        return Ok(Some(ScenarioCmd::ExpectGameOver {
            winner: caps.get(1).map(|m| m.as_str().parse()).transpose()?,
        }));
    }
    let Some(caps) = RE_SUBJECT.captures(rest) else {
        return Ok(None);
    };
    let seat = caps[1].parse::<usize>()?;
    // `seat 1 sees seat 2 hand as 3 hidden cards`, `... as Test Bear, Test Wall` and
    // `seat 1 sees seat 2 library as 5 hidden cards` (rules 400.2, 401.3 and 402.3).
    if let Some(what) = caps[2].trim().strip_prefix("library top is ") {
        return Ok(Some(ScenarioCmd::ExpectLibraryTopObject {
            seat,
            same: what.trim() == "the same object",
        }));
    }
    if let Some(seen) = caps[2].trim().strip_prefix("sees seat ")
        && let Some((owner_text, what)) = seen.split_once(" library top as ")
    {
        let what = what.trim();
        return Ok(Some(ScenarioCmd::ExpectSeenLibraryTop {
            viewer: seat,
            owner: owner_text.trim().parse::<usize>()?,
            name: if what == "hidden" {
                None
            } else {
                Some(bare_name(what))
            },
        }));
    }
    if let Some(what) = caps[2].trim().strip_prefix("library starts with ") {
        return Ok(Some(ScenarioCmd::ExpectLibraryTop {
            seat,
            names: what.split(',').map(bare_name).collect(),
        }));
    }
    if let Some(what) = caps[2].trim().strip_prefix("sees exile as ") {
        return Ok(Some(ScenarioCmd::ExpectSeenExile {
            viewer: seat,
            names: what.split(',').map(bare_name).collect(),
        }));
    }
    if let Some(seen) = caps[2].trim().strip_prefix("sees seat ") {
        let (owner_text, rest_text) = seen
            .split_once(' ')
            .ok_or_else(|| anyhow!("Bad `sees` step"))?;
        let owner = owner_text.parse::<usize>()?;
        let (zone, what) = rest_text
            .split_once(" as ")
            .ok_or_else(|| anyhow!("Bad `sees` step"))?;
        let hidden = what
            .trim()
            .strip_suffix(" hidden cards")
            .or_else(|| what.trim().strip_suffix(" hidden card"))
            .map(|n| n.trim().parse::<i64>())
            .transpose()?;
        return Ok(Some(match (zone.trim(), hidden) {
            ("library", Some(count)) => ScenarioCmd::ExpectSeenLibrary {
                viewer: seat,
                owner,
                count,
            },
            ("hand", hidden) => ScenarioCmd::ExpectSeenHand {
                viewer: seat,
                owner,
                hidden,
                names: what.split(',').map(bare_name).collect(),
            },
            _ => return Err(anyhow!("Bad `sees` step")),
        }));
    }
    let Some(verb) = caps[2].trim().strip_prefix("is refused ") else {
        return Ok(None);
    };
    if let Some(body) = verb.strip_prefix("attacking with ") {
        return Ok(Some(parse_attack_sentence(seat, body, true)?));
    }
    if let Some(body) = verb.strip_prefix("blocking ") {
        return Ok(Some(parse_block_sentence(seat, body, true)?));
    }
    if let Some(body) = verb.strip_prefix("dividing damage ") {
        return Ok(
            parse_scenario_line(&format!("expect refused damage {body}"))?
                .map(|c| as_seat(seat, c)),
        );
    }
    // A cast, an activation or a land play that the engine refuses.
    let refused_inner = if let Some(text) = verb.strip_prefix("casting ") {
        parse_cast_sentence(seat, &format!("casts {text}"))?
    } else if let Some(text) = verb.strip_prefix("activating ") {
        parse_activate_sentence(seat, &format!("activates {text}"))?
    } else {
        verb.strip_prefix("playing the land ").map(|name| {
            as_seat(
                seat,
                ScenarioCmd::PlayLand {
                    name: bare_name(name),
                },
            )
        })
    };
    if let Some(inner) = refused_inner {
        return Ok(Some(ScenarioCmd::ExpectRefused(Box::new(inner))));
    }
    if let Some(list) = verb.strip_prefix("targeting ") {
        return Ok(Some(as_seat(
            seat,
            ScenarioCmd::ExpectRefusedTargets(parse_target_list(list)?),
        )));
    }
    if let Some(text) = verb.strip_prefix("choosing to attack ") {
        let (targets, _) = parse_cast_args(&format!("target {text}"))?;
        let inner = match targets.into_iter().next() {
            Some(TargetArg::Object { seat, name }) => {
                ScenarioCmd::ChooseAttackTarget(seat, Some(name))
            }
            Some(TargetArg::Player(seat)) => ScenarioCmd::ChooseAttackTarget(seat, None),
            None => return Err(anyhow!("Expected `choosing to attack seat N`")),
        };
        return Ok(Some(ScenarioCmd::ExpectRefused(Box::new(as_seat(
            seat, inner,
        )))));
    }
    Ok(None)
}

fn parse_step_kind_and_rest(
    line: &str,
    prev_kind: Option<StepKind>,
    line_num: usize,
) -> Result<(StepKind, &str)> {
    if let Some(rest) = line.strip_prefix("given ") {
        Ok((StepKind::Given, rest.trim()))
    } else if let Some(rest) = line.strip_prefix("when ") {
        Ok((StepKind::When, rest.trim()))
    } else if let Some(rest) = line.strip_prefix("then ") {
        Ok((StepKind::Then, rest.trim()))
    } else if let Some(rest) = line.strip_prefix("and ") {
        let kind = prev_kind.ok_or_else(|| {
            anyhow!("Line {line_num}: 'and' step without previous given/when/then")
        })?;
        Ok((kind, rest.trim()))
    } else {
        // Direct legacy command inside test without given/when/then
        let kind = if line.starts_with("expect ") || line == "pass all" || line == "pass" {
            StepKind::Then
        } else if line.starts_with("turn ") || line.starts_with("seat ") && line.contains(':') {
            StepKind::Given
        } else {
            StepKind::When
        };
        Ok((kind, line))
    }
}

fn parse_step_body(kind: StepKind, rest: &str, line_num: usize) -> Result<ScenarioCmd> {
    // 1. Check specialized readable forms based on kind
    match kind {
        StepKind::Given => {
            if let Some(caps) = RE_TURN_READABLE.captures(rest) {
                let turn = caps.get(1).unwrap().as_str().parse::<u64>()?;
                let raw_step = caps
                    .get(2)
                    .unwrap()
                    .as_str()
                    .replace(' ', "")
                    .to_lowercase();
                let seat = caps.get(3).unwrap().as_str().parse::<usize>()?;
                return Ok(ScenarioCmd::TurnSetup {
                    turn,
                    step: raw_step,
                    seat,
                });
            }
        }
        StepKind::When => {
            if let Some(cmd) = parse_when_sentence(rest)? {
                return Ok(cmd);
            }
        }
        StepKind::Then => {
            if let Some(cmd) = parse_then_sentence(rest)? {
                return Ok(cmd);
            }
            if rest == "the game is a draw" {
                return Ok(ScenarioCmd::ExpectDraw);
            }
            if rest == "the stack is empty" {
                return Ok(ScenarioCmd::ExpectZoneEmpty {
                    seat: 1,
                    zone: "stack".to_string(),
                });
            }
            if let Some(step) = rest.strip_prefix("the step is ") {
                return Ok(ScenarioCmd::ExpectStep(step.trim().to_string()));
            }
            if let Some(rest_card) = rest.strip_prefix("the stack has ") {
                return Ok(ScenarioCmd::ExpectStackHas {
                    name: rest_card.trim().trim_matches('"').to_string(),
                });
            }
            if let Some(caps) = RE_LIFE_READABLE.captures(rest) {
                let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
                let life = caps.get(2).unwrap().as_str().parse::<i64>()?;
                return Ok(ScenarioCmd::ExpectLife { seat, life });
            }
            if let Some(caps) = RE_MANA_READABLE.captures(rest) {
                let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
                let color = caps.get(2).unwrap().as_str().to_lowercase();
                let amount = caps.get(3).unwrap().as_str().parse::<i64>()?;
                return Ok(ScenarioCmd::ExpectMana {
                    seat,
                    color,
                    amount,
                });
            }
            if let Some(caps) = RE_PILES_CARD.captures(rest) {
                let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
                let name = caps.get(2).unwrap().as_str().trim_matches('"').to_string();
                let piles = caps.get(4).unwrap().as_str().parse::<usize>()?;
                return Ok(ScenarioCmd::ExpectPiles { seat, name, piles });
            }
            if let Some(caps) = RE_SICK_CARD.captures(rest) {
                let seat = caps
                    .get(1)
                    .map(|m| m.as_str().parse::<usize>())
                    .transpose()?
                    .unwrap_or(1);
                let name = caps.get(2).unwrap().as_str().trim_matches('"').to_string();
                return Ok(ScenarioCmd::ExpectSummoningSick { seat, name });
            }
            if let Some(caps) = RE_ZONE_HAS.captures(rest) {
                let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
                let zone = caps.get(2).unwrap().as_str().to_lowercase();
                let items_str = caps.get(3).unwrap().as_str().trim();
                let items = parse_zone_items(items_str)?;
                return Ok(ScenarioCmd::ExpectZone { seat, zone, items });
            }
            if let Some(caps) = RE_ZONE_EMPTY.captures(rest) {
                let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
                let zone = caps.get(2).unwrap().as_str().to_lowercase();
                return Ok(ScenarioCmd::ExpectZoneEmpty { seat, zone });
            }
            if let Some(caps) = RE_DUNGEON_IS.captures(rest) {
                return Ok(ScenarioCmd::ExpectDungeon {
                    seat: caps[1].parse::<usize>()?,
                    dungeon: Some((bare_name(&caps[2]), bare_name(&caps[3]))),
                });
            }
            if let Some(caps) = RE_NO_DUNGEON.captures(rest) {
                return Ok(ScenarioCmd::ExpectDungeon {
                    seat: caps[1].parse::<usize>()?,
                    dungeon: None,
                });
            }
            if let Some(caps) = RE_COMPLETED.captures(rest) {
                return Ok(ScenarioCmd::ExpectDungeonsCompleted {
                    seat: caps[1].parse::<usize>()?,
                    count: caps[2].parse::<u32>()?,
                });
            }
            if let Some(caps) = RE_LOST.captures(rest) {
                let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
                return Ok(ScenarioCmd::ExpectPlayerLost { seat });
            }
            if let Some(caps) = RE_CAN_CAST.captures(rest) {
                let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
                let name = caps.get(2).unwrap().as_str().trim_matches('"').to_string();
                return Ok(ScenarioCmd::ExpectCanCast { seat, name });
            }
            if let Some(caps) = RE_CANNOT_CAST.captures(rest) {
                let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
                let name = caps.get(2).unwrap().as_str().trim_matches('"').to_string();
                return Ok(ScenarioCmd::ExpectCannotCast { seat, name });
            }
            if let Some(caps) = RE_CAN_ACTIVATE.captures(rest) {
                let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
                let can = caps.get(2).unwrap().as_str() == "can";
                let name = caps.get(3).unwrap().as_str().trim_matches('"').to_string();
                let ability_index = match caps.get(5) {
                    Some(n) => Some(n.as_str().parse::<usize>()?),
                    None => None,
                };
                return Ok(ScenarioCmd::ExpectActivation {
                    seat,
                    name,
                    ability_index,
                    can,
                });
            }
            if let Some(caps) = RE_CANNOT_BLOCK.captures(rest) {
                let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
                let name = caps.get(2).unwrap().as_str().trim_matches('"').to_string();
                return Ok(ScenarioCmd::ExpectCannotBlock { seat, name });
            }
            if let Some(caps) = RE_ASKED_TO.captures(rest) {
                let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
                let kind = caps.get(2).unwrap().as_str().trim().to_string();
                return Ok(ScenarioCmd::ExpectDecisionKind { seat, kind });
            }
            if let Some(caps) = RE_COMBAT_STATE.captures(rest) {
                let name = caps.get(1).unwrap().as_str().trim_matches('"').to_string();
                let negated = caps.get(2).is_some();
                let word = caps.get(3).unwrap().as_str();
                let defender = caps
                    .get(4)
                    .map(|m| m.as_str().parse::<usize>())
                    .transpose()?;
                let state = if negated {
                    format!("not {word}")
                } else {
                    word.to_string()
                };
                return Ok(ScenarioCmd::ExpectCombatState {
                    name,
                    state,
                    defender,
                });
            }
            if let Some(caps) = RE_TAPPED_CARD.captures(rest) {
                let seat = caps
                    .get(1)
                    .map(|m| m.as_str().parse::<usize>())
                    .transpose()?;
                let name = caps.get(2).unwrap().as_str().trim_matches('"').to_string();
                return Ok(ScenarioCmd::ExpectCardTapped {
                    seat,
                    name,
                    tapped: true,
                });
            }
            if let Some(caps) = RE_UNTAPPED_CARD.captures(rest) {
                let seat = caps
                    .get(1)
                    .map(|m| m.as_str().parse::<usize>())
                    .transpose()?;
                let name = caps.get(2).unwrap().as_str().trim_matches('"').to_string();
                return Ok(ScenarioCmd::ExpectCardTapped {
                    seat,
                    name,
                    tapped: false,
                });
            }
            if let Some(caps) = RE_COUNTERS_CARD.captures(rest) {
                let seat = caps
                    .get(1)
                    .map(|m| m.as_str().parse::<usize>())
                    .transpose()?;
                let name = caps.get(2).unwrap().as_str().trim_matches('"').to_string();
                let count = caps.get(4).unwrap().as_str().parse::<i64>()?;
                let counter_kind = caps.get(5).unwrap().as_str().to_string();
                return Ok(ScenarioCmd::ExpectCounters {
                    seat,
                    name,
                    counter_kind,
                    count,
                });
            }
            if let Some(caps) = RE_DAMAGE_CARD.captures(rest) {
                let seat = caps
                    .get(1)
                    .map(|m| m.as_str().parse::<usize>())
                    .transpose()?;
                let name = caps.get(2).unwrap().as_str().trim_matches('"').to_string();
                let damage = caps.get(4).unwrap().as_str().parse::<i64>()?;
                return Ok(ScenarioCmd::ExpectDamage { seat, name, damage });
            }
            if let Some(caps) = RE_PT_CARD.captures(rest) {
                let seat = caps
                    .get(1)
                    .map(|m| m.as_str().parse::<usize>())
                    .transpose()?;
                let name = caps.get(2).unwrap().as_str().trim_matches('"').to_string();
                let power = caps.get(4).unwrap().as_str().parse::<i32>()?;
                let toughness = caps.get(5).unwrap().as_str().parse::<i32>()?;
                if let Some(s) = seat {
                    return Ok(ScenarioCmd::ExpectPowerToughness {
                        seat: s,
                        name,
                        power,
                        toughness,
                    });
                } else {
                    return Ok(ScenarioCmd::ExpectPowerToughnessAnySeat {
                        name,
                        power,
                        toughness,
                    });
                }
            }
        }
    }

    // 2. Fall back to raw scenario command parsing
    if let Some(cmd) = parse_scenario_line(rest)? {
        return Ok(cmd);
    }

    // Also check if prefixing "expect " parses (e.g. for then steps)
    if kind == StepKind::Then
        && let Some(cmd) = parse_scenario_line(&format!("expect {rest}"))?
    {
        return Ok(cmd);
    }

    Err(anyhow!("Line {line_num}: Unrecognized step: '{rest}'"))
}

pub fn run_rules_file(path: &Path) -> Result<RulesFileResult> {
    let rules_file = parse_rules_file(path)?;
    let mut test_results = Vec::new();

    for test in &rules_file.tests {
        let status = execute_test(&rules_file, test)?;
        test_results.push(TestResult {
            name: test.name.clone(),
            status,
        });
    }

    Ok(RulesFileResult {
        path: path.to_path_buf(),
        rules: rules_file.rules,
        title: rules_file.title,
        test_results,
    })
}

fn execute_test(rules_file: &RulesFile, test: &RulesTest) -> Result<TestStatus> {
    let mut catalog = SimpleCatalog::new();
    let mut max_seat = 2usize;

    for c in &rules_file.cards {
        let card_id = c.name.to_lowercase().replace(' ', "-");
        let oracle = c.oracle_text.as_deref().map(|t| t.replace("\\n", "\n"));
        let face = mtg_text::parse_card(
            &c.name,
            c.mana_cost.as_deref(),
            &c.type_line,
            oracle.as_deref(),
            c.power.as_deref(),
            c.toughness.as_deref(),
            c.loyalty.as_deref(),
            c.defense.as_deref(),
        )
        .map_err(|e| anyhow!("Failed to parse card '{}': {e}", c.name))?;
        catalog.add(CardDef::from_face(card_id, face));
    }

    for mf in &rules_file.multifaces {
        if let ScenarioCmd::MultiFace {
            layout,
            name,
            faces,
        } = mf
        {
            let card_id = name.to_lowercase().replace(' ', "-");
            let layout = mtg_ir::CardLayout::from_scryfall_layout(layout);
            let parts = faces
                .iter()
                .map(|f| {
                    let f_id = f.to_lowercase().replace(' ', "-");
                    catalog
                        .get(&f_id)
                        .map(|d| d.face.clone())
                        .ok_or_else(|| anyhow!("Face '{f}' of '{name}' is not defined"))
                })
                .collect::<Result<Vec<_>>>()?;
            let mut def = CardDef::with_faces(card_id, layout, parts);
            def.name = name.clone();
            catalog.add(def);
        }
    }

    let mut attack_multiple_players = true;
    let mut free_mulligan = FreeMulligan::Multiplayer;

    for step in &test.steps {
        match &step.cmd {
            ScenarioCmd::SetLife { seat, .. }
            | ScenarioCmd::SetMana { seat, .. }
            | ScenarioCmd::ZoneSetup { seat, .. }
            | ScenarioCmd::TurnSetup { seat, .. }
            | ScenarioCmd::Activate { seat, .. }
            | ScenarioCmd::ExpectLife { seat, .. }
            | ScenarioCmd::ExpectCannotCast { seat, .. }
            | ScenarioCmd::ExpectPiles { seat, .. }
            | ScenarioCmd::ExpectPowerToughness { seat, .. }
            | ScenarioCmd::ExpectSummoningSick { seat, .. }
            | ScenarioCmd::StartOfTurn { seat }
            | ScenarioCmd::ExpectMana { seat, .. }
            | ScenarioCmd::ExpectZone { seat, .. }
            | ScenarioCmd::ExpectZoneEmpty { seat, .. }
            | ScenarioCmd::Concede { seat }
            | ScenarioCmd::ExpectPlayerLost { seat }
            | ScenarioCmd::ExpectDungeon { seat, .. }
            | ScenarioCmd::ExpectDungeonsCompleted { seat, .. }
            | ScenarioCmd::ExpectCanCast { seat, .. }
            | ScenarioCmd::ExpectCannotBlock { seat, .. }
            | ScenarioCmd::ExpectActivation { seat, .. }
            | ScenarioCmd::ExpectDecisionKind { seat, .. }
            | ScenarioCmd::As { seat, .. } => {
                if *seat > max_seat {
                    max_seat = *seat;
                }
            }
            ScenarioCmd::ExpectCardTapped {
                seat: Some(seat), ..
            }
            | ScenarioCmd::ExpectCounters {
                seat: Some(seat), ..
            }
            | ScenarioCmd::ExpectDamage {
                seat: Some(seat), ..
            } => {
                if *seat > max_seat {
                    max_seat = *seat;
                }
            }
            ScenarioCmd::Option { name, value } => {
                if name == "attack_multiple_players" {
                    attack_multiple_players = value.parse::<bool>()?;
                } else if name == "free_mulligan" {
                    free_mulligan = match value.to_lowercase().as_str() {
                        "never" => FreeMulligan::Never,
                        "multiplayer" => FreeMulligan::Multiplayer,
                        "always" => FreeMulligan::Always,
                        _ => return Err(anyhow!("Unknown free_mulligan option: {value}")),
                    };
                }
            }
            _ => {}
        }
    }

    let config = FormatConfig {
        player_count: max_seat,
        starting_life: Qty::from(20),
        starting_hand_size: 0,
        attack_multiple_players,
        free_mulligan,
        ..FormatConfig::default()
    };

    let empty_decks = vec![Vec::new(); max_seat];
    let mut game = Game::new(
        config,
        mtg_core::SeatDeck::from_mains(empty_decks),
        42,
        Arc::new(catalog),
    )
    .map_err(|e| anyhow!("Failed to create game: {e}"))?;

    for p in &mut game.players {
        p.library.runs.clear();
        p.hand.groups.clear();
    }
    game.stage = GameStage::Play;

    for step in &test.steps {
        if let Some(mismatch) = game.effect_mismatches.first() {
            let err = anyhow!("Effect mismatch: {mismatch}");
            return handle_step_error(&game, test, step, &err);
        }
        if let Err(err) = execute_step(&mut game, &step.cmd) {
            return handle_step_error(&game, test, step, &err);
        }
    }

    if let Some(mismatch) = game.effect_mismatches.first() {
        let err = anyhow!("Effect mismatch: {mismatch}");
        let dummy_step = RulesStep {
            line_num: test.line_num,
            raw_text: "effect mismatch verification".to_string(),
            kind: StepKind::Then,
            cmd: ScenarioCmd::ExpectNoEffectMismatch,
        };
        return handle_step_error(&game, test, &dummy_step, &err);
    }

    // All steps passed!
    if let Some(ref reason) = test.pending {
        Ok(TestStatus::UnexpectedPass {
            pending_reason: reason.clone(),
        })
    } else {
        Ok(TestStatus::Passed)
    }
}

fn handle_step_error(
    game: &Game,
    test: &RulesTest,
    step: &RulesStep,
    err: &anyhow::Error,
) -> Result<TestStatus> {
    if let Some(ref reason) = test.pending {
        return Ok(TestStatus::Pending(reason.clone()));
    }

    let (expected, actual) = compute_expected_actual(game, &step.cmd, err);
    let side_by_side = format_side_by_side(&expected, &actual);
    let board_state = dump_board_state(game);

    Ok(TestStatus::Failed {
        error: err.to_string(),
        line_num: step.line_num,
        step_text: step.raw_text.clone(),
        side_by_side,
        board_state,
    })
}

fn compute_expected_actual(
    game: &Game,
    cmd: &ScenarioCmd,
    err: &anyhow::Error,
) -> (String, String) {
    match cmd {
        ScenarioCmd::ExpectLife { seat, life } => {
            let actual = game
                .players
                .get(seat - 1)
                .map(|p| p.life.to_string())
                .unwrap_or_else(|| "unknown".to_string());
            (
                format!("Seat {seat} life: {life}"),
                format!("Seat {seat} life: {actual}"),
            )
        }
        ScenarioCmd::ExpectZone { seat, zone, items } => {
            let exp_items = items
                .iter()
                .map(|i| {
                    let mut s = format!("{} x{}", i.name, i.qty);
                    if i.tapped {
                        s.push_str(" (tapped)");
                    }
                    if i.untapped {
                        s.push_str(" (untapped)");
                    }
                    s
                })
                .collect::<Vec<_>>()
                .join(", ");
            let total = total_in_zone(game, seat - 1, zone);
            (
                format!("Seat {seat} {zone}: {exp_items}"),
                format!("Seat {seat} {zone} total: {total} ({err})"),
            )
        }
        ScenarioCmd::ExpectZoneEmpty { seat, zone } => {
            let total = total_in_zone(game, seat - 1, zone);
            (
                format!("Seat {seat} {zone}: (empty)"),
                format!("Seat {seat} {zone}: {total} objects"),
            )
        }
        ScenarioCmd::ExpectCardTapped { seat, name, tapped } => {
            let seat_str = seat.map(|s| format!("Seat {s} ")).unwrap_or_default();
            let exp = if *tapped { "tapped" } else { "untapped" };
            let act = if *tapped { "untapped" } else { "tapped" };
            (
                format!("{seat_str}'{name}' is {exp}"),
                format!("{seat_str}'{name}' is {act}"),
            )
        }
        _ => (format!("{cmd:?}"), err.to_string()),
    }
}

pub fn run_rules_suite(rules_dir: &Path, prefix_filter: Option<&str>) -> Result<RulesSuiteResult> {
    let mut files = Vec::new();
    collect_rules_files(rules_dir, &mut files)?;
    files.sort();

    let mut result = RulesSuiteResult::default();

    for file_path in files {
        let file_name = file_path.file_name().unwrap().to_string_lossy().to_string();

        let file_res = match run_rules_file(&file_path) {
            Ok(res) => res,
            Err(e) => {
                result.failed += 1;
                result.failures.push(format!(
                    "File {}: Failed to parse or load: {e}",
                    file_path.display()
                ));
                continue;
            }
        };

        if let Some(prefix) = prefix_filter {
            let matches_prefix = file_res.rules.iter().any(|r| r.starts_with(prefix))
                || file_name.starts_with(prefix);
            if !matches_prefix {
                continue;
            }
        }

        result.files_run += 1;

        for tr in file_res.test_results {
            match tr.status {
                TestStatus::Passed => {
                    result.passed += 1;
                }
                TestStatus::Pending(_) => {
                    result.pending += 1;
                }
                TestStatus::UnexpectedPass { pending_reason } => {
                    result.failed += 1;
                    result.failures.push(format!(
                        "------------------------------------------------------------------------\n\
                         Unexpected Pass:\n  File: {}\n  Test: \"{}\"\n  Pending reason: \"{}\"\n  \
                         Error: Test was marked pending but passed. Remove pending marker.\n\
                         ------------------------------------------------------------------------",
                        file_path.display(),
                        tr.name,
                        pending_reason
                    ));
                }
                TestStatus::Failed {
                    error,
                    line_num,
                    step_text,
                    side_by_side,
                    board_state,
                } => {
                    result.failed += 1;
                    result.failures.push(format!(
                        "------------------------------------------------------------------------\n\
                         Test Failure:\n  File: {}\n  Test: \"{}\"\n  Line {line_num}: {step_text}\n  \
                         Error: {error}\n\nSide-by-side Zone Comparison:\n{side_by_side}\n\
                         Current Board State:\n{board_state}\
                         ------------------------------------------------------------------------",
                        file_path.display(),
                        tr.name
                    ));
                }
            }
        }
    }

    Ok(result)
}

fn collect_rules_files(dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_rules_files(&path, files)?;
        } else if path.extension().is_some_and(|ext| ext == "rules") {
            files.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_run_rules_test() {
        let script = r#"
rule 702.19
title Trample over a blocking pile

card "Test Rhino" {3}{G} Creature - Rhino 4/4: Trample.
card "Test Sapling" {G} Creature - Plant 0/1

test "trample over a blocking pile"
    given seat 1 battlefield: Test Rhino x1
    given seat 2 battlefield: Test Sapling x3
    given seat 2 life: 20
    given turn 1 declare attackers, seat 1
    when seat 1 attacks with Test Rhino
    given turn 1 declare blockers, seat 2
    when seat 2 blocks Test Rhino with Test Sapling x3
    when all pass
    then seat 2 life is 19
    and seat 2 graveyard has Test Sapling x3
"#;
        let rules_file = parse_rules(script, PathBuf::from("dummy.rules")).unwrap();
        assert_eq!(rules_file.rules, vec!["702.19"]);
        assert_eq!(rules_file.title, "Trample over a blocking pile");
        assert_eq!(rules_file.cards.len(), 2);
        assert_eq!(rules_file.tests.len(), 1);

        let test = &rules_file.tests[0];
        let status = execute_test(&rules_file, test).unwrap();
        assert!(matches!(status, TestStatus::Passed));
    }

    #[test]
    fn pending_test_expected_failure() {
        let script = r#"
rule 999.1
title Future mechanic test

card "Test Bear" {1}{G} Creature - Bear 2/2

test "pending failure test"
    pending "engine does not support this yet"
    given seat 1 battlefield: Test Bear x1
    then seat 1 life is 999
"#;
        let rules_file = parse_rules(script, PathBuf::from("dummy.rules")).unwrap();
        let test = &rules_file.tests[0];
        let status = execute_test(&rules_file, test).unwrap();
        assert!(matches!(status, TestStatus::Pending(_)));
    }

    #[test]
    fn pending_test_unexpected_pass() {
        let script = r#"
rule 999.2
title Future mechanic test passing

card "Test Bear" {1}{G} Creature - Bear 2/2

test "pending pass test"
    pending "fixed recently"
    given seat 1 life: 20
    then seat 1 life is 20
"#;
        let rules_file = parse_rules(script, PathBuf::from("dummy.rules")).unwrap();
        let test = &rules_file.tests[0];
        let status = execute_test(&rules_file, test).unwrap();
        assert!(matches!(status, TestStatus::UnexpectedPass { .. }));
    }

    fn first_failure(script: &str) -> Option<String> {
        let rules_file = parse_rules(script, PathBuf::from("dummy.rules")).unwrap();
        match execute_test(&rules_file, &rules_file.tests[0]).unwrap() {
            TestStatus::Failed { error, .. } => Some(error),
            _ => None,
        }
    }

    #[test]
    fn readable_steps_name_their_subject() {
        let script = r#"
rule 601.2
title Casting in words

card "Test Swamp" Land - Swamp
card "Test Marsh" Land - Swamp
card "Test Drain" {B}{B} Instant: You gain 1 life.

test "a cast stops and mana stays"
    given seat 1 battlefield: Test Swamp x1, Test Marsh x1
    and seat 1 hand: Test Drain x1
    given turn 1 main1, seat 1
    when seat 1 casts Test Drain without paying
    and seat 1 activates Test Swamp
    and seat 1 cancels the cast
    then seat 1 has 0 black mana
    and seat 1 has 1 pile of Test Swamp
    and seat 1 hand has Test Drain x1
"#;
        assert_eq!(first_failure(script), None);
    }

    #[test]
    fn a_step_for_the_wrong_seat_fails() {
        let script = r#"
rule 601.2
title Casting for the wrong seat

card "Test Drain" {B}{B} Instant: You gain 1 life.

test "seat 2 cannot cancel for seat 1"
    given seat 1 hand: Test Drain x1
    and seat 2 life: 20
    given turn 1 main1, seat 1
    when seat 2 passes priority
"#;
        let error = first_failure(script).expect("the step should fail");
        assert!(error.contains("seat 1 decides now"), "{error}");
    }

    #[test]
    fn old_terse_steps_still_parse() {
        let script = r#"
rule 104.3a
title Old forms

test "old forms"
    given seat 1 life: 20
    then expect seat 1 mana black: 0
    and expect seat 1 piles "Test Swamp": 0
    and expect no effect mismatch
"#;
        assert_eq!(first_failure(script), None);
    }

    #[test]
    fn every_documented_step_parses() {
        let script = r#"
rule 100.1
title Documented steps

test "documented steps"
    when seat 1 casts Test Bolt targeting seat 2
    when seat 1 casts Test Bear without paying
    when seat 1 casts Test Rite targeting seat 2 "Test Bear" and seat 1 "Test Cub"
    when seat 1 casts Test Weak Drain sacrificing "Test Thrull"
    when seat 1 casts Test Recall modes 0,1 targeting seat 1 "Test Bear"
    when seat 1 casts Test Fireball x 3
    when seat 1 pays automatically
    when seat 1 cancels the cast
    when seat 1 plays the land Test Forest
    when seat 1 activates Test Rod
    when seat 1 activates Test Sage loyalty -2 targeting seat 2
    when seat 1 activates Test Rig ability 1
    when seat 1 activates Test Mine x2 choosing colors black:1 green:1
    when seat 1 passes priority
    when all pass
    when seat 1 attacks with Test Bear against seat 2
    when seat 1 attacks with Test Bear x2 against seat 2 and Test Ogre against seat 3
    when seat 2 blocks Test Bear with Test Wall
    when seat 2 blocks Test Ogre with Test Squire x4 each 2 and Test Brute with Test Knight joining block 1
    when seat 1 divides damage "Test Ogre": "Test Wall" 1*3 1*0
    when seat 1 targets seat 2 "Test Bear" and seat 1
    when seat 1 orders triggers 0, 1
    when seat 1 accepts the optional effect
    when seat 1 declines the optional effect
    when seat 1 pays the cost
    when seat 1 declines to pay the cost
    when seat 1 chooses the color black
    when seat 1 chooses the colors red:1 green:1
    when seat 1 copies seat 1 "Test Bear"
    when seat 1 declines to copy
    when seat 1 keeps legend 2
    when seat 1 enchants seat 1 "Test Bear"
    when seat 1 discards Test Card, Test Zap
    when seat 3 concedes
    when the recording starts
    when the recording stops
    when the recording repeats 1000000 times
    then seat 2 life is 17
    then seat 1 has 3 black mana
    then seat 1 has 1 pile of Test Swamp
    then seat 1 has 2 piles of Test Restorer
    then seat 2 graveyard has Test Wall
    then seat 1 battlefield is empty
    then Test Bear is tapped
    then Test Bear is untapped
    then Test Bear is 5/5
    then seat 1 Test Bear is summoning sick
    then Test Bear has 1 +1/+1 counters
    then Test Wall has 3 damage
    then the stack has Test Bolt
    then the stack is empty
    then seat 1 can cast Test Growth
    then seat 1 cannot cast Test Bolt
    then seat 2 cannot block with Test Wall
    then seat 2 has lost
    then the game is a draw
    then the game is over and seat 2 won
    then every effect did what its text says
    then the legal targets for target 1 are seat 1, seat 2 "Test Bear"
    then the question cannot be cancelled
    then seat 1 is refused attacking with Test Rig against seat 2
    then seat 2 is refused blocking Test Bear with Test Wall
    then seat 1 is refused dividing damage "Test Ogre": "Test Wall" 1*3
    then seat 1 is refused targeting seat 2 "Test Bear"
"#;
        for line in script.lines().filter(|l| l.starts_with("    ")) {
            let one = format!("rule 100.1\ntitle One\n\ntest \"one\"\n{line}\n");
            if let Err(e) = parse_rules(&one, PathBuf::from("dummy.rules")) {
                panic!("{}: {e}", line.trim());
            }
        }
    }
}
