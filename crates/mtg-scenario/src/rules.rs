use crate::parser::{
    CardDefLine, CastMode, ScenarioBlock, ScenarioCmd, TargetArg, parse_activate_args,
    parse_cast_args, parse_color_pairs, parse_repeat_count, parse_scenario_line, parse_zone_items,
};
use crate::runner::{dump_board_state, format_side_by_side, total_in_zone};
use crate::setup::{Script, check_effects};
use anyhow::{Result, anyhow};
use mtg_core::{CardDef, Game};
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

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
    pub interchangeable: Vec<(String, String)>,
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
    Regex::new(
        r#"^seat\s+(\d+)\s+(battlefield|hand|graveyard|library|exile|stack|command|attractions|phased-out|suspended)\s+has\s+(.+)$"#,
    )
    .unwrap()
});
static RE_ATTRACTION_DECK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat\s+(\d+)\s+attraction\s+deck\s+is\s+(not\s+)?legal\s+in\s+(constructed|limited)\s+play$"#)
        .unwrap()
});
static RE_FORMAT_DECK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat\s+(\d+)\s+(commander|brawl|standard|pioneer|modern|legacy|vintage|pauper)\s+deck\s+is\s+(not\s+)?legal$"#)
        .unwrap()
});
static RE_ZONE_EMPTY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^seat\s+(\d+)\s+(battlefield|hand|graveyard|library|exile|stack|command|attractions|phased-out|suspended)\s+is\s+empty$"#,
    )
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
static RE_ATTACHED_TO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^("([^"]+)"|.+?)\s+is\s+attached\s+to\s+("([^"]+)"|.+)$"#).unwrap()
});
static RE_CARD_COLOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^(?:seat\s+(\d+)\s+)?("([^"]+)"|.+?)\s+is\s+(white|blue|black|red|green|colorless)$"#,
    )
    .unwrap()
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
static RE_MOST_X: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^the\s+most\s+X\s+seat\s+(\d+)\s+can\s+pay\s+is\s+(\d+)$").unwrap()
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
static RE_SHORTCUT_ANSWER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat\s+(\d+)\s+(?:accepts the shortcut|shortens the shortcut to\s+(.+?)(?:\s+times)?)$"#)
        .unwrap()
});
static RE_RECORDING_REPEATS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^the recording repeats\s+(.+?)(?:\s+times)?$"#).unwrap());
static RE_MANA_HAS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+has\s+(\d+)\s+([a-zA-Z]+)\s+mana$"#).unwrap());
static RE_PILES_HAS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat\s+(\d+)\s+has\s+(\d+)\s+piles?\s+of\s+("([^"]+)"|.+)$"#).unwrap()
});
static RE_SEES_CARD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat\s+(\d+)\s+(can|cannot)\s+see\s+the\s+card\s+of\s+(.+)$"#).unwrap()
});
static RE_SEES_FLIPPED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+sees\s+(flipped|unflipped)\s+(.+)$"#).unwrap());
static RE_LOG_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+log\s+(never\s+says|says):\s*(.+)$"#).unwrap());
static RE_FACE_DOWN_COUNT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat\s+(\d+)\s+controls\s+(\d+)\s+face-down\s+permanents?$"#).unwrap()
});
static RE_FACE_STATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^(.+?)\s+is\s+face\s+(up|down)$"#).unwrap());
static RE_DOOR_STATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^(.+?)\s+has\s+its\s+(left|right)\s+door\s+(locked|unlocked)$"#).unwrap()
});
static RE_LEGAL_TARGETS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^the legal targets for target\s+(\d+)\s+are\s+(.+)$"#).unwrap());
static RE_QUESTION_SAYS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^the question from\s+"([^"]+)"\s+says:\s*(.+)$"#).unwrap());
static RE_STACK_SAYS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^the stack entry from\s+"([^"]+)"\s+says:\s*(.+)$"#).unwrap());
static RE_ABILITY_SAYS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^an ability of\s+"([^"]+)"\s+says:\s*(.+)$"#).unwrap());
static RE_COLORS_SHOWN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^the table shows\s+"([^"]+)"\s+with the colors(?:\s+([a-z]+))?$"#).unwrap()
});
static RE_GAME_OVER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^the game is over(?:\s+and\s+seat\s+(\d+)\s+won)?$"#).unwrap());

pub fn parse_rules(content: &str, path: PathBuf) -> Result<RulesFile> {
    let mut rules = Vec::new();
    let mut title = String::new();
    let mut cards = Vec::new();
    let mut interchangeable = Vec::new();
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

        if let Some(caps) = RE_RULE.captures(trimmed) {
            rules.push(caps.get(1).unwrap().as_str().to_string());
            continue;
        }

        if let Some(caps) = RE_TITLE.captures(trimmed) {
            title = caps.get(1).unwrap().as_str().to_string();
            continue;
        }

        if trimmed.starts_with("card ")
            && let Some(ScenarioCmd::Card(card)) = parse_scenario_line(trimmed)?
        {
            cards.push(card);
            continue;
        }

        if trimmed.starts_with("interchangeable ")
            && let Some(ScenarioCmd::Interchangeable { a, b }) = parse_scenario_line(trimmed)?
        {
            interchangeable.push((a, b));
            continue;
        }

        if trimmed.starts_with("multiface ")
            && let Some(cmd @ ScenarioCmd::MultiFace { .. }) = parse_scenario_line(trimmed)?
        {
            multifaces.push(cmd);
            continue;
        }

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
        interchangeable,
        multifaces,
        tests,
    })
}

pub fn parse_rules_file(path: &Path) -> Result<RulesFile> {
    let content = fs::read_to_string(path)?;
    parse_rules(&content, path.to_path_buf())
}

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

static RE_COPIES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.+?) x(\d+)$").unwrap());

fn named_copies(text: &str) -> Result<Vec<String>> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("nothing") {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for item in text.split(',').map(str::trim) {
        let (name, copies) = match RE_COPIES.captures(item) {
            Some(caps) => (bare_name(&caps[1]), caps[2].parse::<usize>()?),
            None => (bare_name(item), 1),
        };
        names.extend(std::iter::repeat_n(name, copies));
    }
    Ok(names)
}

fn bare_name(text: &str) -> String {
    text.trim().trim_matches('"').to_string()
}

fn as_seat(seat: usize, cmd: ScenarioCmd) -> ScenarioCmd {
    ScenarioCmd::As {
        seat,
        cmd: Box::new(cmd),
    }
}

fn split_bands(body: &str) -> Result<(&str, Vec<Vec<usize>>)> {
    let Some((attacks, bands)) = body.rsplit_once(" banding ") else {
        return Ok((body, Vec::new()));
    };
    let bands = bands
        .split(',')
        .map(|band| {
            band.split('+')
                .map(crate::parser::parse_one_based)
                .collect()
        })
        .collect::<Result<_>>()?;
    Ok((attacks, bands))
}

fn parse_attack_sentence(seat: usize, body: &str, refused: bool) -> Result<ScenarioCmd> {
    let default_def = if seat == 1 { 2 } else { 1 };
    let (body, bands) = split_bands(body)?;
    if !body.contains(" and ")
        && let Some((attacker, battle)) = body.trim().split_once(" against battle ")
    {
        return Ok(as_seat(
            seat,
            ScenarioCmd::AttackBattle {
                attacker: bare_name(attacker),
                battle: bare_name(battle),
                refused,
            },
        ));
    }
    let has_permanent_target =
        body.contains(" against planeswalker ") || body.contains(" against battle ");
    if has_permanent_target {
        let mut attacks = Vec::new();
        for part in body.trim().split(" and ") {
            let p = part.trim();
            let (left, target) = if let Some((l, name)) = p.rsplit_once(" against planeswalker ") {
                (
                    l.trim(),
                    crate::parser::ScenarioAttackTarget::Planeswalker(bare_name(name)),
                )
            } else if let Some((l, name)) = p.rsplit_once(" against battle ") {
                (
                    l.trim(),
                    crate::parser::ScenarioAttackTarget::Battle(bare_name(name)),
                )
            } else if let Some((l, def_str)) = p
                .rsplit_once(" against seat ")
                .or_else(|| p.rsplit_once(" defender seat "))
                .or_else(|| p.rsplit_once(" defender "))
            {
                (
                    l.trim(),
                    crate::parser::ScenarioAttackTarget::Seat(def_str.trim().parse::<usize>()?),
                )
            } else {
                (p, crate::parser::ScenarioAttackTarget::Seat(default_def))
            };
            let (name_part, qty) = if let Some((l, qty_str)) = left.rsplit_once(" x") {
                (l.trim(), qty_str.trim().parse::<i64>()?)
            } else {
                (left, 1i64)
            };
            attacks.push((bare_name(name_part), qty, target));
        }
        return Ok(as_seat(
            seat,
            ScenarioCmd::AttackTargets {
                attacks,
                bands,
                refused,
            },
        ));
    }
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
        attacks.push(crate::parser::ScenarioAttack {
            attacker: bare_name(name_part),
            qty,
            defender_seat: defender,
            attacked_permanent: defender_object,
        });
    }
    Ok(as_seat(
        seat,
        ScenarioCmd::Attack {
            attacks,
            bands,
            refused,
        },
    ))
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
    let (name, mode) = CastMode::split_from(&bare_name(&caps[2]));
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
            mode,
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

fn parse_when_sentence(rest: &str) -> Result<Option<ScenarioCmd>> {
    if rest == "a bot answers" {
        return Ok(Some(ScenarioCmd::BotAnswers));
    }
    if rest == "all pass" || rest == "pass all" {
        return Ok(Some(ScenarioCmd::PassAll));
    }
    if let Some((turn, step)) = rest
        .strip_prefix("the game reaches turn ")
        .and_then(|place| place.split_once(' '))
    {
        return Ok(Some(ScenarioCmd::AdvanceTo {
            turn: turn.parse()?,
            step: step.trim().to_string(),
        }));
    }
    if rest == "all players keep their hands" {
        return Ok(Some(ScenarioCmd::KeepHands));
    }
    if rest == "the recording starts" || rest == "the recording stops" {
        return Ok(Some(ScenarioCmd::Record {
            start: rest.ends_with("starts"),
        }));
    }
    if let Some(inner) = rest.strip_prefix("the engine refuses that ") {
        return match parse_when_sentence(inner.trim())? {
            Some(cmd) => Ok(Some(ScenarioCmd::ExpectRefused(Box::new(cmd)))),
            None => Ok(None),
        };
    }
    if let Some(caps) = RE_SHORTCUT_ANSWER.captures(rest) {
        let shorten = caps
            .get(2)
            .map(|m| parse_repeat_count(m.as_str().trim()))
            .transpose()?;
        return Ok(Some(as_seat(
            caps[1].parse()?,
            ScenarioCmd::AnswerShortcut { shorten },
        )));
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
                bands: Vec::new(),
                refused: false,
            },
        )));
    }
    if verb == "declares no blockers" {
        return Ok(Some(as_seat(
            seat,
            ScenarioCmd::Block {
                blocks: Vec::new(),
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
    if let Some(name) = verb.strip_prefix("uses the special action of ") {
        return Ok(Some(ScenarioCmd::SpecialAction {
            seat,
            name: name.trim().trim_matches('"').to_string(),
        }));
    }
    if let Some(cmd) = parse_activate_sentence(seat, verb)? {
        return Ok(Some(cmd));
    }
    let simple = match verb {
        "concedes" => return Ok(Some(ScenarioCmd::Concede { seat })),
        "passes" | "passes priority" => Some(ScenarioCmd::Pass),
        "pays automatically" => Some(ScenarioCmd::AutoPay),
        "pays by hand" => Some(ScenarioCmd::PayByHand),
        "cancels the cast" => Some(ScenarioCmd::CancelCast),
        "accepts the optional effect" => Some(ScenarioCmd::ChooseOptional(true)),
        "declines the optional effect" => Some(ScenarioCmd::ChooseOptional(false)),
        "reveals the drawn card" => Some(ScenarioCmd::RevealDrawn(true)),
        "keeps the drawn card hidden" => Some(ScenarioCmd::RevealDrawn(false)),
        "pays the cost" => Some(ScenarioCmd::ChoosePay(true)),
        "declines to pay the cost" => Some(ScenarioCmd::ChoosePay(false)),
        "declines to copy" => Some(ScenarioCmd::ChooseCopy(None)),
        "declines to behold" => Some(ScenarioCmd::ChooseBehold(None)),
        "declines to enchant" => Some(ScenarioCmd::ChooseAttachment(None)),
        "puts the commander into the command zone" => Some(ScenarioCmd::ChooseCommandZone(true)),
        "leaves the commander where it is" => Some(ScenarioCmd::ChooseCommandZone(false)),
        "takes the companion" => Some(ScenarioCmd::TakeCompanion),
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
    } else if let Some(list) = with_text("separates into first pile ") {
        let mut first = Vec::new();
        for part in list.split(',') {
            let part = part.trim();
            if !part.is_empty() && part != "nothing" {
                first.push(part.parse::<usize>()?);
            }
        }
        ScenarioCmd::SeparatePilesStep(first)
    } else if let Some(list) = with_text("chooses sectors ") {
        ScenarioCmd::ChooseSectorStep(
            list.split(',')
                .map(crate::parser::parse_sector)
                .collect::<Result<_>>()?,
        )
    } else if let Some(list) = with_text("chooses party ") {
        ScenarioCmd::ChoosePartyStep(
            list.split(',')
                .map(|n| bare_name(n.trim()))
                .filter(|n| n != "nothing")
                .collect(),
        )
    } else if let Some(side) = with_text("chooses the door ") {
        ScenarioCmd::ChooseDoorStep(crate::parser::parse_door(side)?)
    } else if let Some(body) = with_text("turns ").filter(|b| b.contains(" face up")) {
        let (name, cost) = body.split_once(" face up").unwrap_or((body, ""));
        ScenarioCmd::SpecialStep {
            name: bare_name(name),
            door: None,
            cost: cost
                .strip_prefix(" for ")
                .map(|cost| cost.trim().to_string()),
        }
    } else if let Some(name) = with_text("suspends ") {
        ScenarioCmd::SuspendStep(bare_name(name))
    } else if let Some(name) = with_text("plots ") {
        ScenarioCmd::PlotStep(bare_name(name))
    } else if let Some(name) = with_text("foretells ") {
        ScenarioCmd::ForetellStep(bare_name(name))
    } else if let Some(body) = with_text("unlocks the ") {
        let (side, name) = body
            .split_once(" door of ")
            .ok_or_else(|| anyhow::anyhow!("Expected 'unlocks the left door of NAME'"))?;
        ScenarioCmd::SpecialStep {
            name: bare_name(name),
            door: Some(crate::parser::parse_door(side)?),
            cost: None,
        }
    } else if let Some(name) = with_text("chooses the face ") {
        ScenarioCmd::ChooseFaceStep(bare_name(name))
    } else if let Some(n) = with_text("chooses pile ") {
        ScenarioCmd::ChoosePileStep(n.parse::<usize>()?)
    } else if with_text("puts all on top").is_some() {
        ScenarioCmd::ArrangeLibraryStep {
            top: vec!["__ALL__".to_string()],
            other: Vec::new(),
        }
    } else if with_text("puts all on bottom").is_some()
        || with_text("puts all in graveyard").is_some()
    {
        ScenarioCmd::ArrangeLibraryStep {
            top: Vec::new(),
            other: vec!["__ALL__".to_string()],
        }
    } else if let Some(rest) = with_text("arranges top ") {
        let (top_str, other_str) = match rest.split_once(" and other ") {
            Some((t, o)) => (t.trim(), o.trim()),
            None => (rest.trim(), ""),
        };
        let split_names = |s: &str| -> Vec<String> {
            if s.is_empty() || s.eq_ignore_ascii_case("none") {
                return Vec::new();
            }
            s.split(',').map(|p| bare_name(p.trim())).collect()
        };
        ScenarioCmd::ArrangeLibraryStep {
            top: split_names(top_str),
            other: split_names(other_str),
        }
    } else if with_text("fails to find").is_some() {
        ScenarioCmd::ChooseLibraryCardsStep(Vec::new())
    } else if let Some(list) = with_text("chooses library cards ") {
        let names = if list.trim().is_empty() || list.trim().eq_ignore_ascii_case("none") {
            Vec::new()
        } else {
            list.split(',').map(|p| bare_name(p.trim())).collect()
        };
        ScenarioCmd::ChooseLibraryCardsStep(names)
    } else if let Some(list) = with_text("chooses modes ") {
        let mut modes = Vec::new();
        for part in list.split(',') {
            modes.push(part.trim().parse::<usize>()?);
        }
        ScenarioCmd::ChooseModesStep(modes)
    } else if let Some(side) = with_text("calls ") {
        ScenarioCmd::CallCoinFlipStep(side.to_string())
    } else if with_text("skips die modifiers").is_some() || with_text("keeps die roll").is_some() {
        ScenarioCmd::ModifyDieRollStep {
            option: None,
            die_index: 0,
        }
    } else if let Some(rest_mod) = with_text("applies die modifier ") {
        let (opt_str, die_index) = if let Some((l, r)) = rest_mod.split_once(" to die ") {
            (l.trim(), r.trim().parse::<usize>()?.saturating_sub(1))
        } else {
            (rest_mod.trim(), 0)
        };
        let opt = opt_str.parse::<usize>()?.saturating_sub(1);
        ScenarioCmd::ModifyDieRollStep {
            option: Some(opt),
            die_index,
        }
    } else if let Some(d_str) = with_text("ignores die ") {
        ScenarioCmd::IgnoreDieRollStep(d_str.trim().parse::<usize>()?.saturating_sub(1))
    } else if with_text("rerolls no stored dice").is_some() {
        ScenarioCmd::ChooseStoredDieRollsStep(Vec::new())
    } else if let Some(list) = with_text("rerolls stored dice ") {
        let mut indices = Vec::new();
        for item in list.split(',') {
            indices.push(item.trim().parse::<usize>()?.saturating_sub(1));
        }
        ScenarioCmd::ChooseStoredDieRollsStep(indices)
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
    } else if let Some(name) = with_text("chooses the card name ") {
        ScenarioCmd::ChooseNamedText(bare_name(name))
    } else if let Some(ct) = with_text("chooses the creature type ") {
        ScenarioCmd::ChooseNamedText(bare_name(ct))
    } else if let Some(name) = with_text("applies first the effect of ") {
        ScenarioCmd::ChooseReplacement(bare_name(name))
    } else if let Some(text) = with_text("chooses the source ") {
        let (targets, _) = parse_cast_args(&format!("target {text}"))?;
        match targets.into_iter().next() {
            Some(TargetArg::Object { seat, name }) => ScenarioCmd::ChooseDamageSource(seat, name),
            _ => return Err(anyhow!("Expected `chooses the source seat N \"Name\"`")),
        }
    } else if let Some(n) = with_text("chooses X ") {
        ScenarioCmd::ChooseXValue(n.trim().parse::<i64>()?)
    } else if let Some(name) = with_text("chooses the outside card ") {
        ScenarioCmd::ChooseOutsideCard {
            name: bare_name(name),
        }
    } else if let Some(color) = with_text("chooses the color ") {
        ScenarioCmd::ChooseColor(bare_name(color))
    } else if let Some(text) = with_text("chooses the colors ") {
        ScenarioCmd::ChooseColors(parse_color_pairs(text)?)
    } else if let Some(name) = with_text("beholds ") {
        ScenarioCmd::ChooseBehold(Some(bare_name(name)))
    } else if let Some(text) = with_text("proliferates ") {
        let trimmed = text.trim();
        if trimmed.eq_ignore_ascii_case("nothing") {
            ScenarioCmd::ChooseProliferate(Vec::new())
        } else {
            let mut targets = Vec::new();
            for part in trimmed.split(" and ") {
                let (named, copies) = match part.trim().rsplit_once(" x") {
                    Some((named, copies)) if copies.parse::<u32>().is_ok() => {
                        (named, copies.parse::<u32>().ok().map(mtg_core::Qty::from))
                    }
                    _ => (part.trim(), None),
                };
                let (found, _) = parse_cast_args(&format!("target {named}"))?;
                targets.extend(found.into_iter().map(|target| (target, copies.clone())));
            }
            ScenarioCmd::ChooseProliferate(targets)
        }
    } else if let Some(text) = with_text("chooses permanent ") {
        let (targets, _) = parse_cast_args(&format!("target {text}"))?;
        match targets.into_iter().next() {
            Some(TargetArg::Object { seat, name }) => ScenarioCmd::ChoosePermanent(seat, name),
            _ => return Err(anyhow!("Expected `chooses permanent seat N \"Name\"`")),
        }
    } else if let Some(text) = with_text("chooses option ") {
        ScenarioCmd::ChooseEffectOption(
            text.trim()
                .parse::<usize>()
                .map_err(|_| anyhow!("Expected `chooses option N`"))?,
        )
    } else if let Some(text) = with_text("time travels ") {
        parse_time_travel(text)
    } else if let Some(text) = with_text("pays optional costs ") {
        let times = text
            .split(',')
            .map(|times| times.trim().parse::<u32>())
            .collect::<Result<Vec<_>, _>>()?;
        ScenarioCmd::ChooseOptionalCosts(times)
    } else if let Some(text) = with_text("waterbends with ") {
        let names = named_copies(text)?;
        ScenarioCmd::ChooseWaterbend(names)
    } else if let Some(text) = with_text("teams up with ") {
        ScenarioCmd::TeamUpWith(named_copies(text)?)
    } else if let Some(text) = with_text("convokes with ") {
        ScenarioCmd::ConvokeWith(named_copies(text)?)
    } else if let Some(text) = with_text("pays life for a symbol of ") {
        ScenarioCmd::PaySymbolWithLife(crate::runner::parse_mana_color(text.trim())?)
    } else if verb.trim() == "chooses no hand cards" {
        ScenarioCmd::ChooseHandCards(Vec::new())
    } else if let Some(text) = with_text("chooses hand cards ") {
        ScenarioCmd::ChooseHandCards(named_copies(text)?)
    } else if let Some(text) = with_text("exiles graveyard ") {
        let names = named_copies(text)?;
        ScenarioCmd::ChooseGraveyardCards(names)
    } else if let Some(text) = with_text("votes ") {
        let choice = match text.trim() {
            "no more" => None,
            index => Some(
                index
                    .parse::<usize>()
                    .map_err(|_| anyhow!("Expected `votes N` or `votes no more`"))?,
            ),
        };
        ScenarioCmd::ChooseVote(choice)
    } else if let Some(text) = with_text("exerts ") {
        let names = match text.trim() {
            "nothing" => Vec::new(),
            list => list
                .split(" and ")
                .map(|part| match part.rsplit_once(" x") {
                    Some((name, count)) => count
                        .parse()
                        .map_or_else(|_| (bare_name(part), 1), |count| (bare_name(name), count)),
                    None => (bare_name(part), 1),
                })
                .collect(),
        };
        ScenarioCmd::ChooseExert(names)
    } else if let Some(text) = with_text("chooses the player seat ") {
        ScenarioCmd::ChoosePlayer(text.trim().parse::<usize>()?)
    } else if let Some(text) = with_text("copies ") {
        let (targets, _) = parse_cast_args(&format!("target {text}"))?;
        match targets.into_iter().next() {
            Some(TargetArg::Object { seat, name }) => ScenarioCmd::ChooseCopy(Some((seat, name))),
            _ => return Err(anyhow!("Expected `copies seat N \"Name\"`")),
        }
    } else if let Some(text) = with_text("enchants ") {
        let (targets, _) = parse_cast_args(&format!("target {text}"))?;
        match targets.into_iter().next() {
            Some(TargetArg::Object { seat, name }) => {
                ScenarioCmd::ChooseAttachment(Some((seat, name)))
            }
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
        ScenarioCmd::KeepLegend {
            option: crate::parser::parse_one_based(n)?,
        }
    } else if let Some(names) = with_text("sacrifices ") {
        ScenarioCmd::SacrificeChoice(
            names
                .split(',')
                .map(bare_name)
                .filter(|n| !n.is_empty() && n != "nothing")
                .collect(),
        )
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

fn parse_then_sentence(rest: &str) -> Result<Option<ScenarioCmd>> {
    if let Some(seat) = rest
        .strip_prefix("seat ")
        .and_then(|r| r.strip_suffix(" is the active player"))
    {
        return Ok(Some(ScenarioCmd::ExpectActiveSeat(seat.trim().parse()?)));
    }
    if let Some(inner) = rest.strip_prefix("the engine refuses that ") {
        return parse_when_sentence(inner.trim())
            .map(|c| c.map(|c| ScenarioCmd::ExpectRefused(Box::new(c))));
    }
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
    if let Some(caps) = RE_ABILITY_SAYS.captures(rest) {
        return Ok(Some(ScenarioCmd::ExpectAbilityText {
            name: caps[1].to_string(),
            text: caps[2].trim().to_string(),
        }));
    }
    if let Some(caps) = RE_COLORS_SHOWN.captures(rest) {
        return Ok(Some(ScenarioCmd::ExpectColorsShown {
            name: caps[1].to_string(),
            colors: mtg_core::circled::parse_circled(caps.get(2).map_or("", |m| m.as_str())),
        }));
    }
    if let Some(caps) = RE_STACK_SAYS.captures(rest) {
        return Ok(Some(ScenarioCmd::ExpectStackText {
            source: caps[1].to_string(),
            text: caps[2].trim().to_string(),
        }));
    }
    if let Some(caps) = RE_QUESTION_SAYS.captures(rest) {
        return Ok(Some(ScenarioCmd::ExpectQuestionText {
            source: caps[1].to_string(),
            text: caps[2].trim().to_string(),
        }));
    }
    if let Some(r) = rest.strip_prefix("seat ")
        && let Some((seat, tail)) = r.split_once(' ')
        && let Ok(seat) = seat.parse::<usize>()
        && let Some(of) = tail
            .strip_prefix("sees the hand of seat ")
            .map(|o| (o, true))
            .or_else(|| {
                tail.strip_prefix("does not see the hand of seat ")
                    .map(|o| (o, false))
            })
        && let Ok(of_seat) = of.0.trim().parse::<usize>()
    {
        return Ok(Some(ScenarioCmd::ExpectSeesHand {
            seat,
            of_seat,
            sees: of.1,
        }));
    }
    if let Some(caps) = RE_SEES_CARD.captures(rest) {
        return Ok(Some(ScenarioCmd::ExpectSees {
            seat: caps[1].parse()?,
            name: bare_name(&caps[3]),
            sees: &caps[2] == "can",
        }));
    }
    if let Some(caps) = RE_SEES_FLIPPED.captures(rest) {
        return Ok(Some(ScenarioCmd::ExpectSeesFlipped {
            seat: caps[1].parse()?,
            name: bare_name(&caps[3]),
            flipped: &caps[2] == "flipped",
        }));
    }
    if let Some(caps) = RE_LOG_LINE.captures(rest) {
        return Ok(Some(ScenarioCmd::ExpectLogLine {
            seat: caps[1].parse()?,
            text: caps[3].trim().to_string(),
            present: &caps[2] == "says",
        }));
    }
    if let Some(caps) = RE_FACE_DOWN_COUNT.captures(rest) {
        return Ok(Some(ScenarioCmd::ExpectFaceDownCount {
            seat: caps[1].parse()?,
            count: caps[2].parse()?,
        }));
    }
    if let Some(caps) = RE_FACE_STATE.captures(rest) {
        return Ok(Some(ScenarioCmd::ExpectFaceDown {
            name: bare_name(&caps[1]),
            face_down: &caps[2] == "down",
        }));
    }
    if let Some(caps) = RE_DOOR_STATE.captures(rest) {
        return Ok(Some(ScenarioCmd::ExpectDoor {
            name: bare_name(&caps[1]),
            door: crate::parser::parse_door(&caps[2])?,
            unlocked: &caps[3] == "unlocked",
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
    if let Some(name) = caps[2]
        .trim()
        .strip_prefix("cannot turn ")
        .and_then(|rest| rest.strip_suffix(" face up"))
    {
        return Ok(Some(ScenarioCmd::ExpectCannotTurnUp {
            seat,
            name: bare_name(name),
        }));
    }
    if let Some(name) = caps[2].trim().strip_prefix("cannot suspend ") {
        return Ok(Some(ScenarioCmd::ExpectCannotSuspend {
            seat,
            name: bare_name(name),
        }));
    }
    if let Some(name) = caps[2].trim().strip_prefix("cannot plot ") {
        return Ok(Some(ScenarioCmd::ExpectCannotPlot {
            seat,
            name: bare_name(name),
        }));
    }
    if let Some(name) = caps[2].trim().strip_prefix("cannot foretell ") {
        return Ok(Some(ScenarioCmd::ExpectCannotForetell {
            seat,
            name: bare_name(name),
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
    if verb == "declaring no attackers" {
        return Ok(Some(as_seat(
            seat,
            ScenarioCmd::Attack {
                attacks: Vec::new(),
                bands: Vec::new(),
                refused: true,
            },
        )));
    }
    if verb == "declaring no blockers" {
        return Ok(Some(as_seat(
            seat,
            ScenarioCmd::Block {
                blocks: Vec::new(),
                refused: true,
            },
        )));
    }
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
    let refused_inner = if let Some(text) = verb.strip_prefix("casting ") {
        parse_cast_sentence(seat, &format!("casts {text}"))?
    } else if let Some(text) = verb.strip_prefix("activating ") {
        parse_activate_sentence(seat, &format!("activates {text}"))?
    } else if let Some(list) = verb.strip_prefix("choosing library cards ") {
        Some(as_seat(
            seat,
            ScenarioCmd::ChooseLibraryCardsStep(
                list.split(',').map(|p| bare_name(p.trim())).collect(),
            ),
        ))
    } else if let Some(cards) = verb.strip_prefix("choosing hand cards ") {
        Some(as_seat(
            seat,
            ScenarioCmd::ChooseHandCards(named_copies(cards)?),
        ))
    } else if let Some(cards) = verb.strip_prefix("exiling graveyard ") {
        Some(as_seat(
            seat,
            ScenarioCmd::ChooseGraveyardCards(named_copies(cards)?),
        ))
    } else if let Some(names) = verb.strip_prefix("teaming up with ") {
        Some(as_seat(seat, ScenarioCmd::TeamUpWith(named_copies(names)?)))
    } else if let Some(text) = verb.strip_prefix("time traveling ") {
        Some(as_seat(seat, parse_time_travel(text)))
    } else if let Some(name) = verb.strip_prefix("beholding ") {
        Some(as_seat(
            seat,
            ScenarioCmd::ChooseBehold(Some(bare_name(name))),
        ))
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
    if let Some(name) = verb.strip_prefix("choosing the card name ") {
        return Ok(Some(ScenarioCmd::ExpectRefused(Box::new(as_seat(
            seat,
            ScenarioCmd::ChooseNamedText(bare_name(name)),
        )))));
    }
    if let Some(ct) = verb.strip_prefix("choosing the creature type ") {
        return Ok(Some(ScenarioCmd::ExpectRefused(Box::new(as_seat(
            seat,
            ScenarioCmd::ChooseNamedText(bare_name(ct)),
        )))));
    }
    if let Some(permanent) = verb.strip_prefix("choosing permanent ") {
        let inner = parse_when_sentence(&format!("seat {seat} chooses permanent {permanent}"))?;
        return Ok(inner.map(|inner| ScenarioCmd::ExpectRefused(Box::new(inner))));
    }
    if let Some(color) = verb.strip_prefix("choosing the color ") {
        return Ok(Some(as_seat(
            seat,
            ScenarioCmd::ExpectRefusedColor(bare_name(color)),
        )));
    }
    if let Some(n) = verb.strip_prefix("choosing X ") {
        return Ok(Some(as_seat(
            seat,
            ScenarioCmd::ExpectRefusedX(n.trim().parse::<i64>()?),
        )));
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

fn parse_time_travel(text: &str) -> ScenarioCmd {
    let choices = text
        .split(',')
        .filter_map(|part| {
            let part = part.trim();
            part.strip_prefix('+')
                .map(|name| (bare_name(name), true))
                .or_else(|| part.strip_prefix('-').map(|name| (bare_name(name), false)))
        })
        .collect();
    ScenarioCmd::ChooseTimeTravel(choices)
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
    if let Some(step) = crate::game_steps::parse_game_step(kind, rest)? {
        return Ok(ScenarioCmd::Game(step));
    }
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
            if let Some(list) = rest.strip_prefix("next random results:") {
                return Ok(ScenarioCmd::Option {
                    name: "scripted_results".to_string(),
                    value: list.trim().to_string(),
                });
            }
            if let Some(size) = rest.strip_prefix("starting hand size:") {
                return Ok(ScenarioCmd::Option {
                    name: "starting_hand_size".to_string(),
                    value: size.trim().to_string(),
                });
            }
            if let Some(seed_str) = rest.strip_prefix("seed:") {
                return Ok(ScenarioCmd::Option {
                    name: "seed".to_string(),
                    value: seed_str.trim().to_string(),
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
            if let Some(r) = rest.strip_prefix("seat ")
                && let Some((n, tail)) = r.split_once(' ')
                && let Ok(seat) = n.parse::<usize>()
                && let Some(v) = tail.strip_prefix("speed is ")
            {
                return Ok(ScenarioCmd::ExpectStat {
                    seat,
                    stat: "speed".to_string(),
                    value: v.trim().to_string(),
                });
            }
            if let Some(r) = rest.strip_prefix("seat ")
                && let Some((n, v)) = r.split_once(" rad counters is ")
                && let Ok(seat) = n.parse::<usize>()
            {
                return Ok(ScenarioCmd::ExpectStat {
                    seat,
                    stat: "rad counters".to_string(),
                    value: v.trim().to_string(),
                });
            }
            if let Some(v) = rest.strip_prefix("the starting player is seat ") {
                return Ok(ScenarioCmd::ExpectStat {
                    seat: 0,
                    stat: "starting player".to_string(),
                    value: v.trim().to_string(),
                });
            }
            if let Some(v) = rest.strip_prefix("the game is in the ")
                && let Some(stage) = v.strip_suffix(" stage")
            {
                return Ok(ScenarioCmd::ExpectStat {
                    seat: 0,
                    stat: "stage".to_string(),
                    value: stage.trim().to_string(),
                });
            }
            if rest == "there is no monarch" {
                return Ok(ScenarioCmd::ExpectStat {
                    seat: 0,
                    stat: "monarch".to_string(),
                    value: "none".to_string(),
                });
            }
            if let Some(v) = rest.strip_prefix("the monarch is seat ") {
                return Ok(ScenarioCmd::ExpectStat {
                    seat: 0,
                    stat: "monarch".to_string(),
                    value: v.trim().to_string(),
                });
            }
            if rest == "nobody has the initiative" {
                return Ok(ScenarioCmd::ExpectStat {
                    seat: 0,
                    stat: "initiative".to_string(),
                    value: "none".to_string(),
                });
            }
            if let Some(v) = rest.strip_prefix("the initiative is seat ") {
                return Ok(ScenarioCmd::ExpectStat {
                    seat: 0,
                    stat: "initiative".to_string(),
                    value: v.trim().to_string(),
                });
            }
            if let Some(v) = rest.strip_prefix("the designation is ") {
                return Ok(ScenarioCmd::ExpectStat {
                    seat: 0,
                    stat: "designation".to_string(),
                    value: v.trim().to_string(),
                });
            }
            if let Some(r) = rest.strip_suffix(" sector")
                && let Some((name, sector)) = r.rsplit_once(" is in the ")
            {
                return Ok(ScenarioCmd::ExpectSector {
                    name: bare_name(name.trim()),
                    sector: crate::parser::parse_sector(sector)?,
                });
            }
            if let Some(r) = rest.strip_suffix(" stored die rolls")
                && let Some((name, n_str)) = r.rsplit_once(" has ")
            {
                return Ok(ScenarioCmd::ExpectStoredDieRolls {
                    name: bare_name(name.trim()),
                    count: n_str.trim().parse::<usize>()?,
                });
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
            if let Some(r) = rest.strip_prefix("the top card of seat ")
                && let Some((seat, r)) = r.split_once(' ')
                && let Some((zone, name)) = r.split_once(" is ")
                && matches!(zone, "graveyard" | "library")
            {
                return Ok(ScenarioCmd::ExpectTopCard {
                    seat: seat.parse::<usize>()?,
                    zone: zone.to_string(),
                    name: bare_name(name.trim()),
                });
            }
            if let Some(r) = rest.strip_prefix("the bottom card of seat ")
                && let Some((seat, name)) = r.split_once(" library is ")
            {
                return Ok(ScenarioCmd::ExpectBottomLibrary {
                    seat: seat.parse::<usize>()?,
                    card_name: bare_name(name.trim()),
                });
            }
            if let Some(r) = rest.strip_prefix("seat ")
                && let Some((_, tail)) = r.split_once(' ')
                && let Some(list) = tail.trim().strip_prefix("is shown library cards ")
            {
                return Ok(ScenarioCmd::ExpectShownLibraryCards(
                    list.split(',').map(|p| bare_name(p.trim())).collect(),
                ));
            }
            if let Some(r) = rest.strip_prefix("seat ")
                && let Some((seat, tail)) = r.split_once(' ')
            {
                match tail.trim() {
                    "shuffled" | "library was shuffled" => {
                        return Ok(ScenarioCmd::ExpectLibraryShuffled(seat.parse::<usize>()?));
                    }
                    "scried" => {
                        return Ok(ScenarioCmd::ExpectScryEvent(seat.parse::<usize>()?));
                    }
                    "surveiled" => {
                        return Ok(ScenarioCmd::ExpectSurveilEvent(seat.parse::<usize>()?));
                    }
                    "searched" | "searched a library" => {
                        return Ok(ScenarioCmd::ExpectSearchEvent(seat.parse::<usize>()?));
                    }
                    _ => {}
                }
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
            if let Some(caps) = RE_ATTRACTION_DECK.captures(rest) {
                return Ok(ScenarioCmd::ExpectAttractionDeck {
                    seat: caps.get(1).unwrap().as_str().parse::<usize>()?,
                    limited: caps.get(3).unwrap().as_str() == "limited",
                    legal: caps.get(2).is_none(),
                });
            }
            if let Some(caps) = RE_FORMAT_DECK.captures(rest) {
                return Ok(ScenarioCmd::ExpectFormatDeck {
                    seat: caps.get(1).unwrap().as_str().parse::<usize>()?,
                    format: caps.get(2).unwrap().as_str().to_lowercase(),
                    legal: caps.get(3).is_none(),
                });
            }
            if let Some(caps) = RE_ZONE_EMPTY.captures(rest) {
                let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
                let zone = caps.get(2).unwrap().as_str().to_lowercase();
                return Ok(ScenarioCmd::ExpectZoneEmpty { seat, zone });
            }
            if let Some(caps) = RE_DUNGEON_IS.captures(rest) {
                return Ok(ScenarioCmd::ExpectDungeon {
                    seat: caps[1].parse::<usize>()?,
                    dungeon: Some(crate::parser::DungeonRoom {
                        dungeon: bare_name(&caps[2]),
                        room: bare_name(&caps[3]),
                    }),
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
            if let Some(caps) = RE_MOST_X.captures(rest) {
                return Ok(ScenarioCmd::ExpectMostX {
                    seat: caps[1].parse()?,
                    x: caps[2].parse()?,
                });
            }
            if let Some(caps) = RE_CAN_CAST.captures(rest) {
                let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
                let name = caps.get(2).unwrap().as_str().trim_matches('"').to_string();
                return Ok(ScenarioCmd::ExpectCanCast { seat, name });
            }
            if let Some((_, color)) = rest.split_once(" cannot pay life for a symbol of ") {
                let color = crate::runner::parse_mana_color(color.trim())?;
                return Ok(ScenarioCmd::ExpectSymbolNeedsMana(color));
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
            if let Some((seat, other)) = rest
                .strip_prefix("seat ")
                .and_then(|r| r.split_once(" decides for seat "))
                && let (Ok(seat), Ok(for_seat)) =
                    (seat.trim().parse::<usize>(), other.trim().parse::<usize>())
            {
                return Ok(ScenarioCmd::ExpectDecider { seat, for_seat });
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
            if let Some(item) = rest.strip_suffix(" is not attached") {
                return Ok(ScenarioCmd::ExpectNotAttached(
                    item.trim_matches('"').to_string(),
                ));
            }
            if let Some((item, seat)) = rest.split_once(" is attached to seat ")
                && let Ok(seat) = seat.trim().parse::<usize>()
            {
                return Ok(ScenarioCmd::ExpectAttachedToPlayer {
                    item: item.trim_matches('"').to_string(),
                    seat,
                });
            }
            if let Some(caps) = RE_ATTACHED_TO.captures(rest) {
                return Ok(ScenarioCmd::ExpectAttachedTo {
                    item: caps[1].trim_matches('"').to_string(),
                    host: caps[3].trim_matches('"').to_string(),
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
            if let Some(caps) = RE_CARD_COLOR.captures(rest) {
                let seat = caps
                    .get(1)
                    .map(|m| m.as_str().parse::<usize>())
                    .transpose()?;
                let name = caps.get(2).unwrap().as_str().trim_matches('"').to_string();
                let color = caps.get(4).unwrap().as_str().to_lowercase();
                return Ok(ScenarioCmd::ExpectCardColor { seat, name, color });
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

    if let Some(cmd) = parse_scenario_line(rest)? {
        return Ok(cmd);
    }

    if kind == StepKind::Then
        && let Some(cmd) = parse_scenario_line(&format!("expect {rest}"))?
    {
        return Ok(cmd);
    }

    Err(anyhow!("Line {line_num}: Unrecognized step: '{rest}'"))
}

pub fn run_rules_file(path: &Path) -> Result<RulesFileResult> {
    let rules_file = parse_rules_file(path)?;
    let test_results = run_rules_with_cards(&rules_file, &[])?;
    Ok(RulesFileResult {
        path: path.to_path_buf(),
        rules: rules_file.rules,
        title: rules_file.title,
        test_results,
    })
}

pub fn run_rules_with_cards(
    rules_file: &RulesFile,
    extra_cards: &[(String, CardDef)],
) -> Result<Vec<TestResult>> {
    rules_file
        .tests
        .iter()
        .map(|test| {
            Ok(TestResult {
                name: test.name.clone(),
                status: execute_test(rules_file, test, extra_cards)?,
            })
        })
        .collect()
}

fn execute_test(
    rules_file: &RulesFile,
    test: &RulesTest,
    extra_cards: &[(String, CardDef)],
) -> Result<TestStatus> {
    let script = Script {
        cards: rules_file.cards.iter().collect(),
        multifaces: rules_file.multifaces.iter().collect(),
        interchangeable: rules_file
            .interchangeable
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect(),
        steps: test.steps.iter().map(|s| &s.cmd).collect(),
    };
    let mut game = script.build_game(extra_cards.to_vec())?;

    for (idx, step) in test.steps.iter().enumerate() {
        if let Err(err) = check_effects(&game).and_then(|()| script.run_step(&mut game, idx)) {
            return handle_step_error(&game, test, step, &err);
        }
    }

    if let Err(err) = check_effects(&game) {
        let dummy_step = RulesStep {
            line_num: test.line_num,
            raw_text: "effect mismatch verification".to_string(),
            kind: StepKind::Then,
            cmd: ScenarioCmd::ExpectNoEffectMismatch,
        };
        return handle_step_error(&game, test, &dummy_step, &err);
    }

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
        error: format!("{err:#}"),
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
        ScenarioCmd::ExpectAttractionDeck {
            seat,
            limited,
            legal,
        } => {
            let play = if *limited { "limited" } else { "constructed" };
            let not = if *legal { "" } else { "not " };
            (
                format!("Seat {seat} attraction deck is {not}legal in {play} play"),
                format!(
                    "Seat {seat} attraction deck problem: {:?}",
                    game.attraction_deck_problem_of(seat - 1, *limited)
                ),
            )
        }
        ScenarioCmd::ExpectFormatDeck {
            seat,
            format,
            legal,
        } => {
            let not = if *legal { "" } else { "not " };
            (
                format!("Seat {seat} {format} deck is {not}legal"),
                err.to_string(),
            )
        }
        ScenarioCmd::ExpectCardColor { seat, name, color } => {
            let seat_str = seat.map(|s| format!("Seat {s} ")).unwrap_or_default();
            (format!("{seat_str}'{name}' is {color}"), err.to_string())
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

        if let Some(prefix) = prefix_filter
            && !file_name.starts_with(prefix)
            && let Ok(parsed) = parse_rules_file(&file_path)
            && !parsed.rules.iter().any(|r| r.starts_with(prefix))
        {
            continue;
        }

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
        let status = execute_test(&rules_file, test, &[]).unwrap();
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
        let status = execute_test(&rules_file, test, &[]).unwrap();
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
        let status = execute_test(&rules_file, test, &[]).unwrap();
        assert!(matches!(status, TestStatus::UnexpectedPass { .. }));
    }

    fn first_failure(script: &str) -> Option<String> {
        let rules_file = parse_rules(script, PathBuf::from("dummy.rules")).unwrap();
        match execute_test(&rules_file, &rules_file.tests[0], &[]).unwrap() {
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
    when seat 1 takes the companion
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
    then seat 1 cannot turn Test Morpher face up
    then seat 2 cannot block with Test Wall
    then seat 2 has lost
    then the game is a draw
    then the game is over and seat 2 won
    then seat 1 commander deck is legal
    then Test Bear is green
    then every effect did what its text says
    then the legal targets for target 1 are seat 1, seat 2 "Test Bear"
    then the question cannot be cancelled
    then seat 1 is refused attacking with Test Rig against seat 2
    then seat 2 is refused blocking Test Bear with Test Wall
    then seat 1 is refused declaring no attackers
    then seat 2 is refused declaring no blockers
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
