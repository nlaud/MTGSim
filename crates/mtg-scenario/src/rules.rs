//! Rules test language v2 parser and runner.

use crate::parser::{
    CardDefLine, ScenarioBlock, ScenarioCmd, parse_cast_args, parse_scenario_line, parse_zone_items,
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
static RE_CANNOT_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat\s+(\d+)\s+cannot\s+block\s+with\s+("([^"]+)"|.+)$"#).unwrap()
});
static RE_ASKED_TO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+is\s+asked\s+to\s+(.+)$"#).unwrap());
static RE_LOST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+has\s+lost$"#).unwrap());
static RE_CASTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^(?:seat\s+(\d+)\s+)?casts\s+(unpaid\s+)?("([^"]+)"|.+?)(?:\s+targeting\s+(.+?))?(?:\s+sacrificing\s+(.+?))?(?:\s+modes\s+(.+?))?(?:\s+x\s+(\d+))?$"#)
        .unwrap()
});
static RE_ATTACKS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^(?:seat\s+(\d+)\s+)?attacks\s+with\s+(.+)$"#).unwrap());
static RE_BLOCKS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^(?:seat\s+(\d+)\s+)?blocks\s+("([^"]+)"|.+?)\s+with\s+(.+)$"#).unwrap()
});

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
            if rest == "all pass" || rest == "pass all" {
                return Ok(ScenarioCmd::PassAll);
            }
            if rest == "pass" {
                return Ok(ScenarioCmd::Pass);
            }
            if let Some(caps) = RE_CASTS.captures(rest) {
                let auto_pay = caps.get(2).is_none();
                let raw_name = caps.get(3).unwrap().as_str().trim();
                let name = raw_name.trim_matches('"').to_string();

                let targets_str = caps.get(5).map(|m| m.as_str()).unwrap_or("");
                let sacrifice = caps
                    .get(6)
                    .map(|m| m.as_str().trim_matches('"').to_string());
                let modes_str = caps.get(7).map(|m| m.as_str()).unwrap_or("");
                let x = caps.get(8).map(|m| m.as_str().parse::<i64>()).transpose()?;

                let mut targets = Vec::new();
                if !targets_str.is_empty() {
                    let (t, _) = parse_cast_args(&format!("target {targets_str}"))?;
                    targets = t;
                }
                let mut modes = Vec::new();
                if !modes_str.is_empty() {
                    for part in modes_str.split(',') {
                        modes.push(part.trim().parse::<usize>()?);
                    }
                }
                return Ok(ScenarioCmd::Cast {
                    name,
                    targets,
                    sacrifice,
                    auto_pay,
                    modes,
                    x,
                });
            }
            if let Some(caps) = RE_ATTACKS.captures(rest) {
                let attacker_seat = caps
                    .get(1)
                    .map(|m| m.as_str().parse::<usize>())
                    .transpose()?
                    .unwrap_or(1);
                let default_def = if attacker_seat == 1 { 2 } else { 1 };
                let attack_body = caps.get(2).unwrap().as_str().trim();

                let mut attacks = Vec::new();
                for part in attack_body.split(" and ") {
                    let mut p = part.trim();
                    let mut defender = default_def;
                    if let Some((left, def_str)) = p
                        .rsplit_once(" against seat ")
                        .or_else(|| p.rsplit_once(" defender seat "))
                        .or_else(|| p.rsplit_once(" defender "))
                    {
                        p = left.trim();
                        defender = def_str.trim().parse::<usize>()?;
                    }
                    let (name_part, qty) = if let Some((left, qty_str)) = p.rsplit_once(" x") {
                        (left.trim(), qty_str.trim().parse::<i64>()?)
                    } else {
                        (p, 1i64)
                    };
                    let name = name_part.trim_matches('"').to_string();
                    attacks.push((name, qty, defender));
                }
                return Ok(ScenarioCmd::Attack {
                    attacks,
                    refused: false,
                });
            }
            if let Some(caps) = RE_BLOCKS.captures(rest) {
                let attacker = caps.get(2).unwrap().as_str().trim_matches('"').to_string();
                let blocker_body = caps.get(4).unwrap().as_str().trim();
                let (blocker_name, qty) = if let Some((left, q)) = blocker_body.rsplit_once(" x") {
                    (
                        left.trim().trim_matches('"').to_string(),
                        q.trim().parse::<i64>()?,
                    )
                } else {
                    (blocker_body.trim_matches('"').to_string(), 1i64)
                };
                return Ok(ScenarioCmd::Block {
                    blocks: vec![ScenarioBlock {
                        blocker: blocker_name,
                        attacker,
                        qty,
                        each: None,
                        with: None,
                    }],
                    refused: false,
                });
            }
        }
        StepKind::Then => {
            if rest == "the game is a draw" {
                return Ok(ScenarioCmd::ExpectDraw);
            }
            if rest == "the stack is empty" {
                return Ok(ScenarioCmd::ExpectZoneEmpty {
                    seat: 1,
                    zone: "stack".to_string(),
                });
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
            | ScenarioCmd::ExpectCanCast { seat, .. }
            | ScenarioCmd::ExpectCannotBlock { seat, .. }
            | ScenarioCmd::ExpectDecisionKind { seat, .. } => {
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
}
