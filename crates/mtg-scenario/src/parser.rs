use anyhow::{Result, anyhow};
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaColor;
use regex::Regex;
use std::sync::LazyLock;

static RE_CARD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^card\s+"([^"]+)"\s*(?:((?:\{[^}]+\})+)\s*)?([^:]+?)(?:\s+(-?\d+)/(-?\d+))?(?:\s+loyalty\s+(\d+))?(?:\s+defense\s+(\d+))?(?:\s*:\s*(.+))?$"#)
        .unwrap()
});

static RE_ZONE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+([a-zA-Z]+)(?:\s+token)?:\s*(.+)$"#).unwrap());

static RE_INTERCHANGEABLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^interchangeable\s+"([^"]+)"\s+"([^"]+)"$"#).unwrap());

static RE_LIFE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+life:\s*(-?\d+)$"#).unwrap());

static RE_MANA_SET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat\s+(\d+)\s+mana\s+([a-zA-Z]+):\s*(\d+)$"#).unwrap());

static RE_TURN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^turn\s+(\d+)\s+([a-zA-Z0-9_]+)\s+seat\s+(\d+)$"#).unwrap());

static RE_MULTIFACE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^multiface\s+([a-z_]+)\s+"([^"]+)"\s*=\s*(".+")$"#).unwrap());

static RE_CAST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^cast\s+(unpaid\s+)?"([^"]+)"(?:\s+(.+))?$"#).unwrap());

static RE_PLAY_LAND: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^play\s+land\s+"([^"]+)"$"#).unwrap());

static RE_ACTIVATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^activate\s+seat\s+(\d+)\s+"([^"]+)"(?:\s+(.+))?$"#).unwrap());

static RE_ATTACK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^(expect\s+refused\s+)?attack\s+(".+)$"#).unwrap());

static RE_ATTACK_PART: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^"([^"]+)"(?:\s+x(\d+))?(?:\s+defender\s+seat\s+(\d+))?$"#).unwrap()
});

static RE_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^(expect\s+refused\s+)?block\s+(".+)$"#).unwrap());

static RE_DAMAGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^(expect\s+refused\s+)?damage\s+(".+)$"#).unwrap());

static RE_DAMAGE_PART: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^"([^"]+)":\s*(.+)$"#).unwrap());

static RE_DAMAGE_BLOCKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^"([^"]+)"((?:\s+\d+\*\d+)+)$"#).unwrap());

static RE_DAMAGE_PLAYER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^player\s+(\d+)$"#).unwrap());

static RE_BLOCK_PART: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^"([^"]+)"\s+"([^"]+)"(?:\s+x(\d+))?(?:\s+each\s+(\d+))?(?:\s+with\s+(\d+))?$"#)
        .unwrap()
});

static RE_EXPECT_ZONE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^expect\s+seat\s+(\d+)\s+([a-zA-Z]+)(?::\s*|\s+)(.+)$"#).unwrap()
});

static RE_EXPECT_LIFE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^expect\s+seat\s+(\d+)\s+life:\s*(-?\d+)$"#).unwrap());

static RE_EXPECT_MANA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^expect\s+seat\s+(\d+)\s+mana\s+([a-zA-Z]+):\s*(\d+)$"#).unwrap()
});

static RE_EXPECT_GAME_OVER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^expect\s+game\s+over(?:\s+winner\s+seat\s+(\d+))?$"#).unwrap());

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardDefLine {
    pub name: String,
    pub mana_cost: Option<String>,
    pub type_line: String,
    pub power: Option<String>,
    pub toughness: Option<String>,
    pub loyalty: Option<String>,
    pub defense: Option<String>,
    pub oracle_text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoneItem {
    pub name: String,
    pub qty: i64,
    pub tapped: bool,
    pub untapped: bool,
    pub sick: bool,
    pub face_down: bool,
    pub owner: Option<usize>,
    pub counters: Vec<ItemCounters>,
    pub lights: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemCounters {
    pub kind: String,
    pub count: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioAttack {
    pub attacker: String,
    pub qty: i64,
    pub defender_seat: usize,
    pub attacked_permanent: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioBlockerDamage {
    pub blocker: String,
    pub split: Vec<ScenarioCopyDamage>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScenarioCopyDamage {
    pub copies: i64,
    pub each: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DungeonRoom {
    pub dungeon: String,
    pub room: String,
}

pub use mtg_core::room::Door;

pub fn parse_door(text: &str) -> Result<Door> {
    Door::BOTH
        .into_iter()
        .find(|door| door.name() == text.trim())
        .ok_or_else(|| anyhow!("Unknown door '{}'", text.trim()))
}

pub use mtg_core::sectors::Sector;

pub fn parse_sector(text: &str) -> Result<Sector> {
    Sector::ALL
        .into_iter()
        .find(|sector| sector.name() == text.trim())
        .ok_or_else(|| anyhow!("Unknown sector '{}'", text.trim()))
}

pub fn parse_one_based(text: &str) -> Result<usize> {
    text.trim()
        .parse::<usize>()?
        .checked_sub(1)
        .ok_or_else(|| anyhow!("'{text}' counts from 1"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScenarioAttackTarget {
    Seat(usize),
    Planeswalker(String),
    Battle(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TargetArg {
    Object { seat: usize, name: String },
    Player(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioDamage {
    pub attacker: String,
    pub blockers: Vec<ScenarioBlockerDamage>,
    pub player: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioBlock {
    pub blocker: String,
    pub attacker: String,
    pub qty: i64,
    pub each: Option<i64>,
    pub with: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CastMode {
    Fuse,
    Prototype,
    Kicked,
    Buyback,
    Entwined,
    Offering,
    Paying(Vec<u32>),
    For(KeywordId),
    Alternative,
    FaceDown,
    Mutate,
}

fn cast_keyword(name: &str) -> Option<KeywordId> {
    [
        KeywordId::Flashback,
        KeywordId::Evoke,
        KeywordId::Overload,
        KeywordId::Prowl,
        KeywordId::Bestow,
        KeywordId::Dash,
        KeywordId::Surge,
        KeywordId::Awaken,
        KeywordId::Emerge,
        KeywordId::Spectacle,
        KeywordId::Disturb,
        KeywordId::Cleave,
        KeywordId::Blitz,
        KeywordId::MoreThanMeetsTheEye,
        KeywordId::Plot,
        KeywordId::Freerunning,
        KeywordId::Impending,
        KeywordId::Harmonize,
        KeywordId::Warp,
        KeywordId::Mayhem,
        KeywordId::WebSlinging,
        KeywordId::Sneak,
        KeywordId::BeamMeUp,
    ]
    .into_iter()
    .find(|keyword| keyword.name().eq_ignore_ascii_case(name))
}

impl CastMode {
    const NAMED: [Self; 9] = [
        Self::Fuse,
        Self::Prototype,
        Self::Kicked,
        Self::Buyback,
        Self::Entwined,
        Self::Offering,
        Self::Alternative,
        Self::FaceDown,
        Self::Mutate,
    ];

    fn label(&self) -> &'static str {
        match self {
            Self::Fuse => "Fuse",
            Self::Prototype => "Prototype",
            Self::Kicked => "Kicked",
            Self::Buyback => "Buyback",
            Self::Entwined => "Entwined",
            Self::Offering => "Offering",
            Self::Paying(_) => "Paying",
            Self::For(keyword) => keyword.name(),
            Self::Alternative => "Alternative",
            Self::FaceDown => "Face down",
            Self::Mutate => "Mutate",
        }
    }

    pub fn face_option_name(&self, card: &str) -> String {
        format!("{card} ({})", self.label())
    }

    pub fn split_from(spell: &str) -> (String, Option<Self>) {
        if let Some((card, times)) = spell
            .strip_suffix(')')
            .and_then(|spell| spell.split_once(" (Paying "))
            && let Ok(times) = times
                .split(',')
                .map(|times| times.trim().parse())
                .collect::<Result<Vec<u32>, _>>()
        {
            return (card.to_string(), Some(Self::Paying(times)));
        }
        if let Some((card, keyword)) = spell
            .strip_suffix(')')
            .and_then(|spell| spell.rsplit_once(" ("))
            .and_then(|(card, keyword)| Some((card, cast_keyword(keyword)?)))
        {
            return (card.to_string(), Some(Self::For(keyword)));
        }
        Self::NAMED
            .into_iter()
            .find_map(|mode| {
                spell
                    .strip_suffix(&format!(" ({})", mode.label()))
                    .map(|card| (card.to_string(), Some(mode)))
            })
            .unwrap_or_else(|| (spell.to_string(), None))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScenarioCmd {
    Card(CardDefLine),
    MultiFace {
        layout: String,
        name: String,
        faces: Vec<String>,
    },
    SetSpeed {
        seat: usize,
        speed: u32,
    },
    SetLife {
        seat: usize,
        life: i64,
    },
    Interchangeable {
        a: String,
        b: String,
    },
    SetMana {
        seat: usize,
        color: String,
        amount: i64,
    },
    ZoneSetup {
        seat: usize,
        zone: String,
        items: Vec<ZoneItem>,
    },
    CircleColors {
        seat: usize,
        colors: Vec<ManaColor>,
        items: Vec<ZoneItem>,
    },
    TurnSetup {
        turn: u64,
        step: String,
        seat: usize,
    },
    PlayLand {
        name: String,
    },
    Cast {
        name: String,
        mode: Option<CastMode>,
        targets: Vec<TargetArg>,
        sacrifice: Option<String>,
        auto_pay: bool,
        modes: Vec<usize>,
        x: Option<i64>,
    },
    ChooseOutsideCard {
        name: String,
    },
    SpecialAction {
        seat: usize,
        name: String,
    },
    Activate {
        seat: usize,
        name: String,
        qty: Option<i64>,
        ability_index: Option<usize>,
        loyalty: Option<i64>,
        targets: Vec<TargetArg>,
        color: Option<String>,
        colors: Vec<(String, i64)>,
        sacrifice: Option<String>,
    },
    AttackBattle {
        attacker: String,
        battle: String,
        refused: bool,
    },
    Attack {
        attacks: Vec<ScenarioAttack>,
        bands: Vec<Vec<usize>>,
        refused: bool,
    },
    AttackTargets {
        attacks: Vec<(String, i64, ScenarioAttackTarget)>,
        bands: Vec<Vec<usize>>,
        refused: bool,
    },
    Damage {
        divisions: Vec<ScenarioDamage>,
        refused: bool,
    },
    Block {
        blocks: Vec<ScenarioBlock>,
        refused: bool,
    },
    As {
        seat: usize,
        cmd: Box<ScenarioCmd>,
    },
    AutoPay,
    PayByHand,
    CancelCast,
    Pass,
    PassAll,
    AdvanceTo {
        turn: u32,
        step: String,
    },
    ChooseTargets(Vec<TargetArg>),
    ExpectRefusedTargets(Vec<TargetArg>),
    ExpectRefusedColor(String),
    ExpectRefusedX(i64),
    ExpectLegalTargets {
        slot: usize,
        targets: Vec<TargetArg>,
    },
    ExpectQuestionText {
        source: String,
        text: String,
    },
    ExpectStackText {
        source: String,
        text: String,
    },
    ExpectAbilityText {
        name: String,
        text: String,
    },
    ExpectColorsShown {
        name: String,
        colors: Vec<mtg_ir::mana::ManaColor>,
    },
    ExpectCancelRefused,
    ExpectCannotTurnUp {
        seat: usize,
        name: String,
    },
    ExpectSeenHand {
        viewer: usize,
        owner: usize,
        hidden: Option<i64>,
        names: Vec<String>,
    },
    ExpectSeenExile {
        viewer: usize,
        names: Vec<String>,
    },
    ExpectSeenLibrary {
        viewer: usize,
        owner: usize,
        count: i64,
    },
    ChooseCopy(Option<(usize, String)>),
    ChooseBehold(Option<String>),
    ChooseProliferate(Vec<(TargetArg, Option<mtg_core::Qty>)>),
    ChoosePermanent(usize, String),
    ChooseVote(Option<usize>),
    ChooseEffectOption(usize),
    ChooseTimeTravel(Vec<(String, bool)>),
    ChooseWaterbend(Vec<String>),
    TeamUpWith(Vec<String>),
    ChooseOptionalCosts(Vec<u32>),
    ChooseExert(Vec<(String, u32)>),
    ChoosePlayer(usize),
    ChooseNamed(String),
    ChooseNamedText(String),
    ChooseGraveyardCards(Vec<String>),
    ChooseHandCards(Vec<String>),
    ConvokeWith(Vec<String>),
    PaySymbolWithLife(mtg_ir::mana::ManaColor),
    ExpectSymbolNeedsMana(mtg_ir::mana::ManaColor),
    ChooseReplacement(String),
    ChooseDamageSource(usize, String),
    KeepLegend {
        option: usize,
    },
    ChooseAttachment(Option<(usize, String)>),
    ChooseAttackTarget(usize, Option<String>),
    ExpectCombatState {
        name: String,
        state: String,
        defender: Option<usize>,
    },
    OrderLibrary(Vec<String>),
    ExpectLibraryTop {
        seat: usize,
        names: Vec<String>,
    },
    RememberLibraryTop(usize),
    ExpectLibraryTopObject {
        seat: usize,
        same: bool,
    },
    ExpectSeenLibraryTop {
        viewer: usize,
        owner: usize,
        name: Option<String>,
    },
    ChooseDungeon(String),
    ChooseRoom(String),
    ExpectDungeon {
        seat: usize,
        dungeon: Option<DungeonRoom>,
    },
    ExpectDungeonsCompleted {
        seat: usize,
        count: u32,
    },
    KeepHands,
    ExpectActiveSeat(usize),
    ChooseColor(String),
    ChooseXValue(i64),
    ChooseOptional(bool),
    DivideAmount(Vec<u32>),
    RevealDrawn(bool),
    ChoosePay(bool),
    Discard(Vec<String>),
    SacrificeChoice(Vec<String>),
    ChooseColors(Vec<(String, i64)>),
    ExpectLife {
        seat: usize,
        life: i64,
    },
    ExpectPiles {
        seat: usize,
        name: String,
        piles: usize,
    },
    ExpectPowerToughness {
        seat: usize,
        name: String,
        power: i32,
        toughness: i32,
    },
    StartOfTurn {
        seat: usize,
    },
    ExpectSummoningSick {
        seat: usize,
        name: String,
    },
    ExpectCannotCast {
        seat: usize,
        name: String,
    },
    ExpectMana {
        seat: usize,
        color: String,
        amount: i64,
    },
    ExpectZone {
        seat: usize,
        zone: String,
        items: Vec<ZoneItem>,
    },
    ExpectZoneEmpty {
        seat: usize,
        zone: String,
    },
    ExpectAttractionDeck {
        seat: usize,
        limited: bool,
        legal: bool,
    },
    ExpectCardColor {
        seat: Option<usize>,
        name: String,
        color: String,
    },
    ExpectFormatDeck {
        seat: usize,
        format: String,
        legal: bool,
    },
    ExpectGameOver {
        winner: Option<usize>,
    },
    ExpectNoEffectMismatch,
    OrderTriggers(Vec<usize>),
    Record {
        start: bool,
    },
    Repeat(mtg_core::Qty),
    AnswerShortcut {
        shorten: Option<mtg_core::Qty>,
    },
    ExpectRefused(Box<ScenarioCmd>),
    ExpectDraw,
    SeparatePilesStep(Vec<usize>),
    ChoosePileStep(usize),
    ArrangeLibraryStep {
        top: Vec<String>,
        other: Vec<String>,
    },
    ChooseLibraryCardsStep(Vec<String>),
    ExpectShownLibraryCards(Vec<String>),
    ExpectLibraryShuffled(usize),
    ExpectScryEvent(usize),
    ExpectSurveilEvent(usize),
    ExpectSearchEvent(usize),
    ExpectBottomLibrary {
        seat: usize,
        card_name: String,
    },
    ChooseFaceStep(String),
    PlotStep(String),
    ExpectCannotPlot {
        seat: usize,
        name: String,
    },
    ForetellStep(String),
    ExpectCannotForetell {
        seat: usize,
        name: String,
    },
    SuspendStep(String),
    ExpectCannotSuspend {
        seat: usize,
        name: String,
    },
    SpecialStep {
        name: String,
        door: Option<Door>,
        cost: Option<String>,
    },
    ChooseDoorStep(Door),
    ExpectFaceDown {
        name: String,
        face_down: bool,
    },
    ExpectSees {
        seat: usize,
        name: String,
        sees: bool,
    },
    ExpectSeesHand {
        seat: usize,
        of_seat: usize,
        sees: bool,
    },
    ExpectSeesFlipped {
        seat: usize,
        name: String,
        flipped: bool,
    },
    ExpectLogLine {
        seat: usize,
        text: String,
        present: bool,
    },
    ExpectFaceDownCount {
        seat: usize,
        count: usize,
    },
    ExpectDoor {
        name: String,
        door: Door,
        unlocked: bool,
    },
    ChooseSectorStep(Vec<Sector>),
    ExpectSector {
        name: String,
        sector: Sector,
    },
    ChoosePartyStep(Vec<String>),
    ChooseModesStep(Vec<usize>),
    SetDesignation(String),
    SetMonarch {
        seat: usize,
    },
    BotAnswers,
    SetInitiative {
        seat: usize,
    },
    SetRadCounters {
        seat: usize,
        count: u32,
    },
    ExpectStat {
        seat: usize,
        stat: String,
        value: String,
    },
    CallCoinFlipStep(String),
    ModifyDieRollStep {
        option: Option<usize>,
        die_index: usize,
    },
    IgnoreDieRollStep(usize),
    ChooseStoredDieRollsStep(Vec<usize>),
    ExpectStoredDieRolls {
        name: String,
        count: usize,
    },
    Option {
        name: String,
        value: String,
    },
    ChooseCommandZone(bool),
    TakeCompanion,
    Concede {
        seat: usize,
    },
    ExpectPlayerLost {
        seat: usize,
    },
    ExpectCardTapped {
        seat: Option<usize>,
        name: String,
        tapped: bool,
    },
    ExpectAttachedTo {
        item: String,
        host: String,
    },
    ExpectAttachedToPlayer {
        item: String,
        seat: usize,
    },
    ExpectNotAttached(String),
    ExpectCounters {
        seat: Option<usize>,
        name: String,
        counter_kind: String,
        count: i64,
    },
    ExpectDamage {
        seat: Option<usize>,
        name: String,
        damage: i64,
    },
    ExpectStackHas {
        name: String,
    },
    ExpectTopCard {
        seat: usize,
        zone: String,
        name: String,
    },
    ExpectCanCast {
        seat: usize,
        name: String,
    },
    ExpectMostX {
        seat: usize,
        x: u32,
    },
    ExpectActivation {
        seat: usize,
        name: String,
        ability_index: Option<usize>,
        can: bool,
    },
    ExpectCannotBlock {
        seat: usize,
        name: String,
    },
    ExpectDecisionKind {
        seat: usize,
        kind: String,
    },
    ExpectStep(String),
    ExpectDecider {
        seat: usize,
        for_seat: usize,
    },
    ExpectPowerToughnessAnySeat {
        name: String,
        power: i32,
        toughness: i32,
    },
    Game(crate::game_steps::GameStep),
}

pub fn parse_repeat_count(text: &str) -> Result<mtg_core::Qty> {
    if let Some(exp) = text.strip_prefix("10^") {
        let exp: usize = exp.parse()?;
        let digits = format!("1{}", "0".repeat(exp));
        return digits.parse::<mtg_core::Qty>().map_err(|e| anyhow!("{e}"));
    }
    text.parse::<mtg_core::Qty>().map_err(|e| anyhow!("{e}"))
}

pub fn parse_scenario_line(line: &str) -> Result<Option<ScenarioCmd>> {
    let mut cmds = parse_scenario(line)?;
    Ok(cmds.pop())
}

pub fn parse_scenario(input: &str) -> Result<Vec<ScenarioCmd>> {
    let mut cmds = Vec::new();

    for (line_idx, raw_line) in input.lines().enumerate() {
        let line_num = line_idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some(caps) = RE_CARD.captures(line) {
            let name = caps.get(1).unwrap().as_str().to_string();
            let mana_cost = caps.get(2).map(|m| m.as_str().to_string());
            let type_line = caps.get(3).unwrap().as_str().trim().to_string();
            let power = caps.get(4).map(|m| m.as_str().to_string());
            let toughness = caps.get(5).map(|m| m.as_str().to_string());
            let loyalty = caps.get(6).map(|m| m.as_str().to_string());
            let defense = caps.get(7).map(|m| m.as_str().to_string());
            let oracle_text = caps.get(8).map(|m| m.as_str().to_string());

            cmds.push(ScenarioCmd::Card(CardDefLine {
                name,
                mana_cost,
                type_line,
                power,
                toughness,
                loyalty,
                defense,
                oracle_text,
            }));
            continue;
        }

        if let Some(caps) = RE_MULTIFACE.captures(line) {
            let faces = caps[3]
                .split('+')
                .map(|f| f.trim().trim_matches('"').to_string())
                .collect();
            cmds.push(ScenarioCmd::MultiFace {
                layout: caps[1].to_string(),
                name: caps[2].to_string(),
                faces,
            });
            continue;
        }

        if let Some(v) = line.strip_prefix("the designation: ") {
            cmds.push(ScenarioCmd::SetDesignation(v.trim().to_string()));
            continue;
        }

        if let Some(v) = line.strip_prefix("the monarch: seat ") {
            cmds.push(ScenarioCmd::SetMonarch {
                seat: v.trim().parse::<usize>()?,
            });
            continue;
        }
        if let Some(v) = line.strip_prefix("the initiative: seat ") {
            cmds.push(ScenarioCmd::SetInitiative {
                seat: v.trim().parse::<usize>()?,
            });
            continue;
        }

        if let Some(r) = line.strip_prefix("seat ")
            && let Some((n, v)) = r.split_once(" rad counters: ")
        {
            cmds.push(ScenarioCmd::SetRadCounters {
                seat: n.trim().parse::<usize>()?,
                count: v.trim().parse::<u32>()?,
            });
            continue;
        }
        if let Some(caps) = RE_INTERCHANGEABLE.captures(line) {
            cmds.push(ScenarioCmd::Interchangeable {
                a: caps[1].to_string(),
                b: caps[2].to_string(),
            });
            continue;
        }

        if let Some((seat, speed)) = line
            .strip_prefix("seat ")
            .and_then(|rest| rest.split_once(" speed: "))
        {
            cmds.push(ScenarioCmd::SetSpeed {
                seat: seat.trim().parse()?,
                speed: speed.trim().parse()?,
            });
            continue;
        }

        if let Some(caps) = RE_LIFE.captures(line) {
            let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
            let life = caps.get(2).unwrap().as_str().parse::<i64>()?;
            cmds.push(ScenarioCmd::SetLife { seat, life });
            continue;
        }

        if let Some(caps) = RE_MANA_SET.captures(line) {
            let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
            let color = caps.get(2).unwrap().as_str().to_lowercase();
            let amount = caps.get(3).unwrap().as_str().parse::<i64>()?;
            cmds.push(ScenarioCmd::SetMana {
                seat,
                color,
                amount,
            });
            continue;
        }

        if let Some(caps) = RE_ZONE.captures(line) {
            let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
            let zone = caps.get(2).unwrap().as_str().to_lowercase();
            let rest = caps.get(3).unwrap().as_str().trim();

            let items = parse_zone_items(rest)?;
            if let Some(empty) = items.iter().find(|item| item.qty < 1) {
                return Err(anyhow!(
                    "Line {line_num}: A zone cannot start with {} of '{}'",
                    empty.qty,
                    empty.name
                ));
            }
            cmds.push(match zone.strip_prefix("circled") {
                Some(letters) => ScenarioCmd::CircleColors {
                    seat,
                    colors: mtg_core::circled::parse_circled(letters),
                    items,
                },
                None => ScenarioCmd::ZoneSetup { seat, zone, items },
            });
            continue;
        }

        if let Some(caps) = RE_TURN.captures(line) {
            let turn = caps.get(1).unwrap().as_str().parse::<u64>()?;
            let step = caps.get(2).unwrap().as_str().to_lowercase();
            let seat = caps.get(3).unwrap().as_str().parse::<usize>()?;
            cmds.push(ScenarioCmd::TurnSetup { turn, step, seat });
            continue;
        }

        if let Some(caps) = RE_PLAY_LAND.captures(line) {
            let name = caps.get(1).unwrap().as_str().to_string();
            cmds.push(ScenarioCmd::PlayLand { name });
            continue;
        }

        if let Some(caps) = RE_CAST.captures(line) {
            let auto_pay = caps.get(1).is_none();
            let (name, mode) = CastMode::split_from(caps.get(2).unwrap().as_str());
            let rest = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            let (targets, sacrifice) = parse_cast_args(rest)?;
            let (modes, x) = parse_cast_choices(rest)?;
            cmds.push(ScenarioCmd::Cast {
                name,
                mode,
                targets,
                sacrifice,
                auto_pay,
                modes,
                x,
            });
            continue;
        }

        if let Some(caps) = RE_ACTIVATE.captures(line) {
            let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
            let name = caps.get(2).unwrap().as_str().to_string();
            let rest = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            let act_args = parse_activate_args(rest)?;
            cmds.push(ScenarioCmd::Activate {
                seat,
                name,
                qty: act_args.qty,
                ability_index: act_args.ability_index,
                loyalty: act_args.loyalty,
                targets: act_args.targets,
                color: act_args.color,
                colors: act_args.colors,
                sacrifice: act_args.sacrifice,
            });
            continue;
        }

        if let Some(caps) = RE_ATTACK.captures(line) {
            let refused = caps.get(1).is_some();
            let mut attacks = Vec::new();
            for part in caps.get(2).unwrap().as_str().split(" and \"") {
                let part = if part.starts_with('"') {
                    part.to_string()
                } else {
                    format!("\"{part}")
                };
                let caps = RE_ATTACK_PART
                    .captures(part.trim())
                    .ok_or_else(|| anyhow!("Line {line_num}: Bad attack '{part}'"))?;
                let name = caps.get(1).unwrap().as_str().to_string();
                let qty = caps
                    .get(2)
                    .map(|m| m.as_str().parse::<i64>())
                    .transpose()?
                    .unwrap_or(1);
                let defender_seat = caps
                    .get(3)
                    .map(|m| m.as_str().parse::<usize>())
                    .transpose()?
                    .unwrap_or(2);
                attacks.push(ScenarioAttack {
                    attacker: name,
                    qty,
                    defender_seat,
                    attacked_permanent: None,
                });
            }
            cmds.push(ScenarioCmd::Attack {
                attacks,
                bands: Vec::new(),
                refused,
            });
            continue;
        }

        if let Some(caps) = RE_DAMAGE.captures(line) {
            let refused = caps.get(1).is_some();
            let all = caps.get(2).unwrap().as_str();
            let mut divisions = Vec::new();
            for part in all.split(" and \"") {
                let part = if part.starts_with('"') {
                    part.to_string()
                } else {
                    format!("\"{part}")
                };
                let caps = RE_DAMAGE_PART
                    .captures(part.trim())
                    .ok_or_else(|| anyhow!("Line {line_num}: Bad damage division '{part}'"))?;
                let mut division = ScenarioDamage {
                    attacker: caps.get(1).unwrap().as_str().to_string(),
                    blockers: Vec::new(),
                    player: 0,
                };
                for item in caps.get(2).unwrap().as_str().split(',') {
                    let item = item.trim();
                    if let Some(p) = RE_DAMAGE_PLAYER.captures(item) {
                        division.player = p.get(1).unwrap().as_str().parse()?;
                    } else if let Some(b) = RE_DAMAGE_BLOCKER.captures(item) {
                        let mut split = Vec::new();
                        for pair in b.get(2).unwrap().as_str().split_whitespace() {
                            let (copies, each) = pair
                                .split_once('*')
                                .ok_or_else(|| anyhow!("Line {line_num}: Bad damage '{pair}'"))?;
                            split.push(ScenarioCopyDamage {
                                copies: copies.parse()?,
                                each: each.parse()?,
                            });
                        }
                        division.blockers.push(ScenarioBlockerDamage {
                            blocker: b.get(1).unwrap().as_str().to_string(),
                            split,
                        });
                    } else {
                        return Err(anyhow!("Line {line_num}: Bad damage '{item}'"));
                    }
                }
                divisions.push(division);
            }
            cmds.push(ScenarioCmd::Damage { divisions, refused });
            continue;
        }

        if let Some(caps) = RE_BLOCK.captures(line) {
            let refused = caps.get(1).is_some();
            let all = caps.get(2).unwrap().as_str();
            let mut blocks = Vec::new();
            for part in all.split(" and \"") {
                let part = if part.starts_with('"') {
                    part.to_string()
                } else {
                    format!("\"{part}")
                };
                let caps = RE_BLOCK_PART
                    .captures(part.trim())
                    .ok_or_else(|| anyhow!("Line {line_num}: Bad block '{part}'"))?;
                let number = |i: usize| caps.get(i).map(|m| m.as_str().parse::<i64>()).transpose();
                blocks.push(ScenarioBlock {
                    blocker: caps.get(1).unwrap().as_str().to_string(),
                    attacker: caps.get(2).unwrap().as_str().to_string(),
                    qty: number(3)?.unwrap_or(1),
                    each: number(4)?,
                    with: number(5)?
                        .map(|w| usize::try_from(w - 1))
                        .transpose()
                        .map_err(|_| anyhow!("Line {line_num}: Blocks count from 1"))?,
                });
            }
            cmds.push(ScenarioCmd::Block { blocks, refused });
            continue;
        }

        if let Some(rest) = line.strip_prefix("option ") {
            let (name, value) = rest
                .split_once(' ')
                .ok_or_else(|| anyhow!("Expected 'option <name> <value>' on line {line_num}"))?;
            cmds.push(ScenarioCmd::Option {
                name: name.trim().to_string(),
                value: value.trim().to_string(),
            });
            continue;
        }

        if let Some(rest) = line.strip_prefix("concede seat ") {
            let seat = rest
                .trim()
                .parse::<usize>()
                .map_err(|e| anyhow!("Invalid seat in concede on line {line_num}: {e}"))?;
            cmds.push(ScenarioCmd::Concede { seat });
            continue;
        }

        if line == "auto pay" {
            cmds.push(ScenarioCmd::AutoPay);
            continue;
        }

        if line == "pass" {
            cmds.push(ScenarioCmd::Pass);
            continue;
        }

        if line == "cancel cast" {
            cmds.push(ScenarioCmd::CancelCast);
            continue;
        }

        if line == "record start" || line == "record stop" {
            cmds.push(ScenarioCmd::Record {
                start: line == "record start",
            });
            continue;
        }

        if let Some(rest) = line.strip_prefix("repeat ") {
            cmds.push(ScenarioCmd::Repeat(
                parse_repeat_count(rest.trim())
                    .map_err(|e| anyhow!("Invalid repeat count on line {line_num}: {e}"))?,
            ));
            continue;
        }

        if line == "expect draw" {
            cmds.push(ScenarioCmd::ExpectDraw);
            continue;
        }

        if line == "pass all" {
            cmds.push(ScenarioCmd::PassAll);
            continue;
        }

        if line == "expect cancel refused" {
            cmds.push(ScenarioCmd::ExpectCancelRefused);
            continue;
        }

        if let Some(rest) = line.strip_prefix("expect refused ")
            && (rest.starts_with("target ") || rest.starts_with("choose target "))
        {
            let (targets, _) = parse_cast_args(rest)?;
            cmds.push(ScenarioCmd::ExpectRefusedTargets(targets));
            continue;
        }

        if let Some(rest) = line.strip_prefix("expect question text \"")
            && let Some((source, text)) = rest.split_once("\":")
        {
            cmds.push(ScenarioCmd::ExpectQuestionText {
                source: source.to_string(),
                text: text.trim().to_string(),
            });
            continue;
        }

        if let Some(rest) = line.strip_prefix("expect legal targets ")
            && let Some((slot, list)) = rest.split_once(':')
        {
            let (targets, _) = parse_cast_args(list)?;
            cmds.push(ScenarioCmd::ExpectLegalTargets {
                slot: slot.trim().parse::<usize>()?,
                targets,
            });
            continue;
        }

        if line == "targets no one" {
            cmds.push(ScenarioCmd::ChooseTargets(Vec::new()));
            continue;
        }

        if line.starts_with("target ")
            || line.starts_with("targets ")
            || line.starts_with("choose target ")
            || line.starts_with("choose targets ")
        {
            let (targets, _) = parse_cast_args(line)?;
            cmds.push(ScenarioCmd::ChooseTargets(targets));
            continue;
        }

        if let Some(rest) = line.strip_prefix("keep legend ") {
            cmds.push(ScenarioCmd::KeepLegend {
                option: parse_one_based(rest)?,
            });
            continue;
        }

        if line == "decline copy" {
            cmds.push(ScenarioCmd::ChooseCopy(None));
            continue;
        }

        if let Some(rest) = line.strip_prefix("choose copy ") {
            let (targets, _) = parse_cast_args(&format!("target {}", rest.trim()))?;
            match targets.into_iter().next() {
                Some(TargetArg::Object { seat, name }) => {
                    cmds.push(ScenarioCmd::ChooseCopy(Some((seat, name))));
                }
                _ => {
                    return Err(anyhow!(
                        "Expected `choose copy seat N \"Name\"` on line {line_num}"
                    ));
                }
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("order triggers ") {
            let indices: std::result::Result<Vec<usize>, _> = rest
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|s| !s.is_empty())
                .map(|s| s.parse::<usize>())
                .collect();
            let order = indices.map_err(|e| {
                anyhow!("Invalid indices for order triggers on line {line_num}: {e}")
            })?;
            cmds.push(ScenarioCmd::OrderTriggers(order));
            continue;
        }

        if let Some(rest) = line.strip_prefix("choose optional ") {
            let accept = match rest.trim() {
                "yes" => true,
                "no" => false,
                other => {
                    return Err(anyhow!(
                        "Line {line_num}: expected yes or no, got '{other}'"
                    ));
                }
            };
            cmds.push(ScenarioCmd::ChooseOptional(accept));
            continue;
        }

        if let Some(rest) = line.strip_prefix("discard ") {
            let names = rest
                .split(',')
                .map(|n| n.trim().trim_matches('"').to_string())
                .filter(|n| !n.is_empty())
                .collect();
            cmds.push(ScenarioCmd::Discard(names));
            continue;
        }

        if let Some(rest) = line.strip_prefix("choose pay ") {
            let pay = match rest.trim() {
                "yes" => true,
                "no" => false,
                other => {
                    return Err(anyhow!(
                        "Line {line_num}: expected yes or no, got '{other}'"
                    ));
                }
            };
            cmds.push(ScenarioCmd::ChoosePay(pay));
            continue;
        }

        if let Some(rest) = line.strip_prefix("choose color ") {
            let color = rest.trim().trim_matches('"').to_string();
            cmds.push(ScenarioCmd::ChooseColor(color));
            continue;
        }

        if let Some(rest) = line.strip_prefix("choose colors ") {
            let choices = parse_color_pairs(rest)?;
            cmds.push(ScenarioCmd::ChooseColors(choices));
            continue;
        }

        if let Some((seat, rest)) = line
            .strip_prefix("expect seat ")
            .and_then(|rest| rest.split_once(' '))
            && rest.trim() == "lost"
        {
            cmds.push(ScenarioCmd::ExpectPlayerLost {
                seat: seat.trim().parse::<usize>()?,
            });
            continue;
        }

        if let Some((seat, rest)) = line
            .strip_prefix("expect seat ")
            .and_then(|rest| rest.split_once(" piles "))
            && let Some((name, piles)) = rest.rsplit_once(':')
        {
            cmds.push(ScenarioCmd::ExpectPiles {
                seat: seat.trim().parse::<usize>()?,
                name: name.trim().trim_matches('"').to_string(),
                piles: piles.trim().parse::<usize>()?,
            });
            continue;
        }

        if let Some((seat, rest)) = line
            .strip_prefix("expect seat ")
            .and_then(|rest| rest.split_once(' '))
            && let Some(name) = rest.strip_suffix(" is summoning sick")
        {
            cmds.push(ScenarioCmd::ExpectSummoningSick {
                seat: seat.trim().parse::<usize>()?,
                name: name.trim().trim_matches('"').to_string(),
            });
            continue;
        }

        if let Some((seat, rest)) = line
            .strip_prefix("expect seat ")
            .and_then(|rest| rest.split_once(' '))
            && let Some((name, pt)) = rest.rsplit_once(" is ")
            && let Some((p, t)) = pt.trim().split_once('/')
            && let (Ok(power), Ok(toughness)) = (p.parse::<i32>(), t.parse::<i32>())
        {
            cmds.push(ScenarioCmd::ExpectPowerToughness {
                seat: seat.trim().parse::<usize>()?,
                name: name.trim().trim_matches('"').to_string(),
                power,
                toughness,
            });
            continue;
        }

        if let Some((seat, name)) = line
            .strip_prefix("expect seat ")
            .and_then(|rest| rest.split_once(" cannot cast "))
        {
            cmds.push(ScenarioCmd::ExpectCannotCast {
                seat: seat.trim().parse::<usize>()?,
                name: name.trim().trim_matches('"').to_string(),
            });
            continue;
        }

        if let Some(caps) = RE_EXPECT_LIFE.captures(line) {
            let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
            let life = caps.get(2).unwrap().as_str().parse::<i64>()?;
            cmds.push(ScenarioCmd::ExpectLife { seat, life });
            continue;
        }

        if let Some(caps) = RE_EXPECT_MANA.captures(line) {
            let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
            let color = caps.get(2).unwrap().as_str().to_lowercase();
            let amount = caps.get(3).unwrap().as_str().parse::<i64>()?;
            cmds.push(ScenarioCmd::ExpectMana {
                seat,
                color,
                amount,
            });
            continue;
        }

        if let Some(caps) = RE_EXPECT_ZONE.captures(line) {
            let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
            let zone = caps.get(2).unwrap().as_str().to_lowercase();
            let rest = caps.get(3).unwrap().as_str().trim();

            if rest == "empty" {
                cmds.push(ScenarioCmd::ExpectZoneEmpty { seat, zone });
            } else {
                let items = parse_zone_items(rest)?;
                cmds.push(ScenarioCmd::ExpectZone { seat, zone, items });
            }
            continue;
        }

        if let Some(seat) = line.strip_prefix("start of turn seat ") {
            cmds.push(ScenarioCmd::StartOfTurn {
                seat: seat.trim().parse::<usize>()?,
            });
            continue;
        }

        if line == "expect no effect mismatch" {
            cmds.push(ScenarioCmd::ExpectNoEffectMismatch);
            continue;
        }

        if let Some(caps) = RE_EXPECT_GAME_OVER.captures(line) {
            let winner = caps
                .get(1)
                .map(|m| m.as_str().parse::<usize>())
                .transpose()?;
            cmds.push(ScenarioCmd::ExpectGameOver { winner });
            continue;
        }

        return Err(anyhow!("Line {line_num}: Unrecognized command: '{line}'"));
    }

    Ok(cmds)
}

pub fn parse_zone_items(s: &str) -> Result<Vec<ZoneItem>> {
    let mut items = Vec::new();
    let mut pieces: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in s.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => pieces.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    pieces.push(current);
    let parts = pieces.iter().map(|p| p.trim()).filter(|p| !p.is_empty());

    for part in parts {
        let mut tokens: Vec<&str> = part.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }

        let mut qty = 1i64;
        let mut counters = Vec::new();

        let mut owner = None;
        if let Some(pos) = tokens.iter().position(|&t| t == "owned")
            && tokens.get(pos + 1) == Some(&"by")
            && tokens.get(pos + 2) == Some(&"seat")
            && let Some(n) = tokens.get(pos + 3).and_then(|t| t.parse::<usize>().ok())
        {
            owner = Some(n);
            tokens.drain(pos..pos + 4);
        }
        let mut flag = |word: &str| {
            let pos = tokens.iter().position(|&t| t == word);
            if let Some(pos) = pos {
                tokens.remove(pos);
            }
            pos.is_some()
        };
        let tapped = flag("tapped");
        let untapped = flag("untapped");
        let sick = flag("sick");
        let face_down = flag("facedown");

        let mut i = 0;
        let mut lights = Vec::new();
        while i < tokens.len() {
            if tokens[i] == "counters" && i + 1 < tokens.len() {
                let kind_colon = tokens[i + 1];
                let kind = kind_colon.trim_end_matches(':').to_string();
                let count_str = if i + 2 < tokens.len() {
                    tokens[i + 2]
                } else {
                    "1"
                };
                let count = count_str.parse::<i64>().unwrap_or(1);
                counters.push(ItemCounters { kind, count });
                tokens.drain(i..=(i + 2).min(tokens.len() - 1));
                continue;
            }
            if tokens[i] == "lights" && i + 1 < tokens.len() {
                let raw = tokens[i + 1].trim_matches('"');
                for part in raw.split(['/', ',']) {
                    let trimmed = part.trim();
                    if !trimmed.is_empty()
                        && let Ok(n) = trimmed.parse::<u32>()
                    {
                        lights.push(n);
                    }
                }
                tokens.drain(i..=i + 1);
                continue;
            }
            i += 1;
        }

        if let Some(last) = tokens.last()
            && let Some(stripped) = last.strip_prefix('x')
            && let Ok(q) = stripped.parse::<i64>()
        {
            qty = q;
            tokens.pop();
        }

        let name = tokens.join(" ").trim_matches('"').to_string();
        if !name.is_empty() {
            items.push(ZoneItem {
                name,
                qty,
                tapped,
                untapped,
                sick,
                face_down,
                owner,
                counters,
                lights,
            });
        }
    }

    Ok(items)
}

pub fn parse_cast_choices(rest: &str) -> Result<(Vec<usize>, Option<i64>)> {
    let re_modes = Regex::new(r#"\bmodes\s+(\d+(?:\s*,\s*\d+)*)"#).unwrap();
    let re_x = Regex::new(r#"\bx\s+(\d+)\b"#).unwrap();
    let mut modes = Vec::new();
    if let Some(caps) = re_modes.captures(rest) {
        for part in caps[1].split(',') {
            modes.push(part.trim().parse::<usize>()?);
        }
    }
    let x = match re_x.captures(rest) {
        Some(caps) => Some(caps[1].parse::<i64>()?),
        None => None,
    };
    Ok((modes, x))
}

pub fn parse_cast_args(rest: &str) -> Result<(Vec<TargetArg>, Option<String>)> {
    let mut targets = Vec::new();
    let mut sacrifice = None;

    let s = rest.trim();
    if s.is_empty() {
        return Ok((targets, sacrifice));
    }

    let re_target = Regex::new(r#"target\s+seat\s+(\d+)(?:\s+"([^"]+)")?"#).unwrap();
    let re_sacrifice = Regex::new(r#"sacrifice\s+"([^"]+)""#).unwrap();

    if let Some(caps) = re_sacrifice.captures(s) {
        sacrifice = Some(caps.get(1).unwrap().as_str().to_string());
    }

    for caps in re_target.captures_iter(s) {
        let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
        match caps.get(2) {
            Some(name) => targets.push(TargetArg::Object {
                seat,
                name: name.as_str().to_string(),
            }),
            None => targets.push(TargetArg::Player(seat)),
        }
    }

    Ok((targets, sacrifice))
}

#[derive(Clone, Debug, Default)]
pub struct ActivateArgs {
    pub qty: Option<i64>,
    pub ability_index: Option<usize>,
    pub loyalty: Option<i64>,
    pub targets: Vec<TargetArg>,
    pub color: Option<String>,
    pub colors: Vec<(String, i64)>,
    pub sacrifice: Option<String>,
}

pub fn parse_activate_args(rest: &str) -> Result<ActivateArgs> {
    let mut qty = None;
    let mut ability_index = None;
    let mut loyalty = None;
    let mut color = None;
    let mut colors = Vec::new();
    let mut targets = Vec::new();
    let mut sacrifice = None;

    let s = rest.trim();
    if s.is_empty() {
        return Ok(ActivateArgs {
            qty,
            ability_index,
            loyalty,
            targets,
            color,
            colors,
            sacrifice,
        });
    }

    let re_sacrifice = Regex::new(r#"sacrifice\s+"([^"]+)""#).unwrap();
    if let Some(caps) = re_sacrifice.captures(s) {
        sacrifice = Some(caps.get(1).unwrap().as_str().to_string());
    }

    let re_qty = Regex::new(r#"x(\d+)"#).unwrap();
    if let Some(caps) = re_qty.captures(s) {
        qty = Some(caps.get(1).unwrap().as_str().parse::<i64>()?);
    }

    let re_ab = Regex::new(r#"ability\s+(\d+)"#).unwrap();
    if let Some(caps) = re_ab.captures(s) {
        ability_index = Some(caps.get(1).unwrap().as_str().parse::<usize>()?);
    }

    let re_loyalty = Regex::new(r#"loyalty\s+([+\-−]?\d+)"#).unwrap();
    if let Some(caps) = re_loyalty.captures(s) {
        let l_str = caps
            .get(1)
            .unwrap()
            .as_str()
            .replace('−', "-")
            .replace('+', "");
        loyalty = Some(l_str.parse::<i64>()?);
    }

    let re_color = Regex::new(r#"color\s+([a-zA-Z]+)"#).unwrap();
    if let Some(caps) = re_color.captures(s) {
        color = Some(caps.get(1).unwrap().as_str().to_lowercase());
    }

    let re_colors = Regex::new(r#"colors\s+(.+)$"#).unwrap();
    if let Some(caps) = re_colors.captures(s) {
        colors = parse_color_pairs(caps.get(1).unwrap().as_str())?;
    }

    let re_target_obj = Regex::new(r#"target\s+seat\s+(\d+)\s+"([^"]+)""#).unwrap();
    let re_target_player = Regex::new(r#"target\s+seat\s+(\d+)(?:\s|$)"#).unwrap();

    for caps in re_target_obj.captures_iter(s) {
        let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
        let name = caps.get(2).unwrap().as_str().to_string();
        targets.push(TargetArg::Object { seat, name });
    }

    if targets.is_empty() {
        for caps in re_target_player.captures_iter(s) {
            let seat = caps.get(1).unwrap().as_str().parse::<usize>()?;
            targets.push(TargetArg::Player(seat));
        }
    }

    Ok(ActivateArgs {
        qty,
        ability_index,
        loyalty,
        targets,
        color,
        colors,
        sacrifice,
    })
}

pub fn parse_color_pairs(s: &str) -> Result<Vec<(String, i64)>> {
    let mut pairs = Vec::new();
    for token in s.split_whitespace() {
        if let Some((c, count_str)) = token.split_once(':') {
            let count = count_str.parse::<i64>()?;
            pairs.push((c.to_lowercase(), count));
        }
    }
    Ok(pairs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeat_counts_take_whole_numbers_and_powers_of_ten() {
        let cmds = parse_scenario("repeat 25\nrepeat 10^30\nrecord start\nrecord stop\n").unwrap();
        assert_eq!(cmds[0], ScenarioCmd::Repeat(mtg_core::Qty::from(25)));
        assert_eq!(
            cmds[1],
            ScenarioCmd::Repeat("1000000000000000000000000000000".parse().unwrap())
        );
        assert_eq!(cmds[2], ScenarioCmd::Record { start: true });
        assert_eq!(cmds[3], ScenarioCmd::Record { start: false });
    }
}
