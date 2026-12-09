use anyhow::{Result, anyhow};
use regex::Regex;
use std::sync::LazyLock;

static RE_CARD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^card\s+"([^"]+)"\s*(?:((?:\{[^}]+\})+)\s*)?([^:]+?)(?:\s+(\d+)/(\d+))?(?:\s+loyalty\s+(\d+))?(?:\s+defense\s+(\d+))?(?:\s*:\s*(.+))?$"#)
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

/// An attack declaration: one or more attacks joined by `and`.
static RE_ATTACK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^(expect\s+refused\s+)?attack\s+(".+)$"#).unwrap());

/// One attack of a declaration: `"Attacker" [xN] [defender seat S]`.
static RE_ATTACK_PART: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^"([^"]+)"(?:\s+x(\d+))?(?:\s+defender\s+seat\s+(\d+))?$"#).unwrap()
});

/// A block declaration: one or more blocks joined by `and`.
static RE_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^(expect\s+refused\s+)?block\s+(".+)$"#).unwrap());

/// A division of combat damage: one or more attackers joined by `and`.
static RE_DAMAGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^(expect\s+refused\s+)?damage\s+(".+)$"#).unwrap());

/// One attacker of a division: `"Attacker": "Blocker" C*D [C*D ...], ..., [player N]`, where
/// C copies of the blocker each take D damage from each attacker of the pile.
static RE_DAMAGE_PART: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^"([^"]+)":\s*(.+)$"#).unwrap());

static RE_DAMAGE_BLOCKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^"([^"]+)"((?:\s+\d+\*\d+)+)$"#).unwrap());

static RE_DAMAGE_PLAYER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^player\s+(\d+)$"#).unwrap());

/// One block of a declaration: `"Blocker" "Attacker" [xN] [each K] [with I]`.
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
    /// Set up tapped; expected to be tapped on the battlefield.
    pub tapped: bool,
    /// Expected to be untapped on the battlefield.
    pub untapped: bool,
    /// Set up as having come under its controller's control this turn (rule 302.6).
    pub sick: bool,
    /// Set up face down in exile, where its owner may look at it (rule 601.3f).
    pub face_down: bool,
    /// The seat that owns the card when it is not the seat that holds it (`owned by seat 2`).
    pub owner: Option<usize>,
    pub counters: Vec<(String, i64)>, // kind, count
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

/// How each attacker of one attacking pile divides its combat damage in a scenario.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioDamage {
    pub attacker: String,
    /// Each named blocker, with how many of its copies take how much damage.
    pub blockers: Vec<(String, Vec<(i64, i32)>)>,
    pub player: i32,
}

/// One block of a scenario declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioBlock {
    pub blocker: String,
    pub attacker: String,
    pub qty: i64,
    /// Blockers on each attacker: `qty` blockers block `qty / each` attackers. Without it,
    /// the blockers each block one attacker, as many as the attacking pile holds.
    pub each: Option<i64>,
    /// An earlier block of the declaration (from 0) whose attackers this one blocks too.
    pub with: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScenarioCmd {
    Card(CardDefLine),
    /// `multiface <layout> "Name" = "Face one" + "Face two"`: a card made of faces defined above.
    MultiFace {
        layout: String,
        name: String,
        faces: Vec<String>,
    },
    SetLife {
        seat: usize,
        life: i64,
    },
    /// The two cards have interchangeable names (rule 201.3).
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
        targets: Vec<TargetArg>,
        sacrifice: Option<String>,
        /// Auto pay the mana cost. `cast unpaid` leaves the payment to later commands.
        auto_pay: bool,
        /// The modes a modal spell asks for, as `modes 0,2`.
        modes: Vec<usize>,
        /// The X a spell asks for, as `x 3`.
        x: Option<i64>,
    },
    /// The card chosen from outside the game, by name (rule 108.3b).
    ChooseOutsideCard {
        name: String,
    },
    /// A special action of a card in hand or a permanent (rule 116.2).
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
        /// The permanent the activation sacrifices, when it asks.
        sacrifice: Option<String>,
    },
    /// One declaration of attackers: each attack names the attacker, how many of its pile
    /// attack, and the seat they attack.
    /// One attacker attacks a battle, by name; the battle's protector defends.
    AttackBattle {
        attacker: String,
        battle: String,
        refused: bool,
    },
    Attack {
        /// Attacker name, quantity, defending seat and, when a planeswalker or battle is attacked,
        /// the name of that permanent.
        attacks: Vec<(String, i64, usize, Option<String>)>,
        /// The engine must refuse this declaration, and the game waits for another one.
        refused: bool,
    },
    AttackTargets {
        attacks: Vec<(String, i64, ScenarioAttackTarget)>,
        refused: bool,
    },
    /// How the attacking player divides combat damage. Attackers it does not name take the
    /// suggested division.
    Damage {
        divisions: Vec<ScenarioDamage>,
        /// The engine must refuse this division.
        refused: bool,
    },
    /// One declaration of blockers, made of one or more blocks.
    Block {
        blocks: Vec<ScenarioBlock>,
        /// The engine must refuse this declaration, and the game waits for another one.
        refused: bool,
    },
    /// A step that names who acts, as `seat 1 casts ...`: the decision must belong to that seat.
    As {
        seat: usize,
        cmd: Box<ScenarioCmd>,
    },
    AutoPay,
    /// Activates mana abilities one by one until the cost is paid.
    PayByHand,
    /// Stops casting the spell that waits for targets or payment.
    CancelCast,
    Pass,
    PassAll,
    ChooseTargets(Vec<TargetArg>),
    /// The engine must refuse this choice of targets, and the game keeps waiting for one.
    ExpectRefusedTargets(Vec<TargetArg>),
    /// The engine refuses this color for the pending color choice (rule 105.4).
    ExpectRefusedColor(String),
    /// The engine refuses this value of X for the pending X choice (rule 107.3b).
    ExpectRefusedX(i64),
    /// The targets the pending question offers for one slot (counting from 1), exactly.
    ExpectLegalTargets {
        slot: usize,
        targets: Vec<TargetArg>,
    },
    /// The name and the rules text that the pending question shows, such as one about targets.
    /// The lines of the text are joined with " | ".
    ExpectQuestionText {
        source: String,
        text: String,
    },
    /// The name of the source and the rules text that the stack shows for an ability on it.
    ExpectStackText {
        source: String,
        text: String,
    },
    /// One of the activated abilities of a permanent with this name shows this rules text.
    ExpectAbilityText {
        name: String,
        text: String,
    },
    /// The engine must refuse to cancel the pending question: it is a mandatory choice.
    ExpectCancelRefused,
    /// The game does not offer the seat to turn this permanent face up now (rule 116.2b).
    ExpectCannotTurnUp {
        seat: usize,
        name: String,
    },
    /// What a seat sees of another seat's hand: `Some(n)` for n hidden cards, or the card names.
    ExpectSeenHand {
        viewer: usize,
        owner: usize,
        hidden: Option<i64>,
        names: Vec<String>,
    },
    /// What a seat sees of the exile zone: card names, and "a face-down card" for each card
    /// that is exiled face down.
    ExpectSeenExile {
        viewer: usize,
        names: Vec<String>,
    },
    /// What a seat sees of a library: only its size.
    ExpectSeenLibrary {
        viewer: usize,
        owner: usize,
        count: i64,
    },
    /// What an entering permanent copies: a permanent of the seat, or nothing.
    ChooseCopy(Option<(usize, String)>),
    /// The value an entering permanent chooses: a color, a card type or a seat, as `chooses the
    /// option red` or `chooses the option seat 2` (rule 607.2d).
    ChooseNamed(String),
    /// An open-ended named choice (a card name or a creature type) validated by the engine
    /// (rules 201.4, 205.3e).
    ChooseNamedText(String),
    /// The cards of the seat's graveyard that an entering permanent exiles, by name: none or
    /// more, as `chooses the cards "A", "B"` (rule 614.13a).
    ChooseGraveyardCards(Vec<String>),
    /// Applies first the replacement or prevention effect whose source has this name (rule 616.1).
    ChooseReplacement(String),
    /// The source of damage a shield applies to: a permanent of the seat, or a spell on the
    /// stack, as `chooses the source seat 2 "Name"` (rule 609.7a).
    ChooseDamageSource(usize, String),
    /// The legendary permanent to keep under the legend rule, as `keep legend 2`: the second
    /// pile the question offers, counting from 1.
    KeepLegend(usize),
    /// The permanent an Aura that entered without being cast enchants, as
    /// `enchants seat 1 "Name"`.
    ChooseAttachment(Option<(usize, String)>),
    /// What a creature put onto the battlefield attacking attacks: a seat, or a planeswalker or
    /// battle of that seat, as `chooses to attack seat 2 "Name"`.
    ChooseAttackTarget(usize, Option<String>),
    /// A permanent's place in combat, as `Name is attacking seat 2`, `is not attacking`,
    /// `is blocking`, `is blocked` or `is unblocked`.
    ExpectCombatState {
        name: String,
        state: String,
        defender: Option<usize>,
    },
    /// The order of cards put into a library together, top first, as
    /// `arranges the library as "A", "B"` (rule 401.4).
    OrderLibrary(Vec<String>),
    /// The top cards of a library, in order, as `seat 1 library starts with "A", "B"`.
    ExpectLibraryTop {
        seat: usize,
        names: Vec<String>,
    },
    /// Notes which object is on top of a library, as `remember seat 1 library top`.
    RememberLibraryTop(usize),
    /// Whether the top of a library is the object noted before, as
    /// `seat 1 library top is the same object` or `is a new object`.
    ExpectLibraryTopObject {
        seat: usize,
        same: bool,
    },
    /// What a seat sees of the top card of a library: its name when it is revealed, or
    /// nothing, as `seat 2 sees seat 1 library top as "Name"` or `as hidden`.
    ExpectSeenLibraryTop {
        viewer: usize,
        owner: usize,
        name: Option<String>,
    },
    /// The dungeon card to bring into the game, by name.
    ChooseDungeon(String),
    /// The room to move the venture marker into, by name.
    ChooseRoom(String),
    /// A seat owns a dungeon card in the command zone with its marker in a room (dungeon name,
    /// room name), or owns none.
    ExpectDungeon {
        seat: usize,
        dungeon: Option<(String, String)>,
    },
    /// A seat has completed this many dungeons (rule 309.7).
    ExpectDungeonsCompleted {
        seat: usize,
        count: u32,
    },
    /// Every player keeps their opening hand (rule 103.5).
    KeepHands,
    /// The seat whose turn it is now.
    ExpectActiveSeat(usize),
    ChooseColor(String),
    /// The player names the value of X that the pending question asks for (rule 107.3).
    ChooseXValue(i64),
    /// Answers a "you may" ability: do it or not.
    ChooseOptional(bool),
    /// Divides the amount of the spell being cast among its targets, as `divides the amount
    /// 2, 1`: one part for each target in order (rule 601.2d).
    DivideAmount(Vec<u32>),
    /// Reveals the card just drawn, or keeps it hidden (rule 121.9).
    RevealDrawn(bool),
    /// Answers an "unless you pay" effect: pay the cost or not.
    ChoosePay(bool),
    /// The player who must discard picks these cards from their hand.
    Discard(Vec<String>),
    /// The permanents a player picks when an effect makes them sacrifice.
    SacrificeChoice(Vec<String>),
    ChooseColors(Vec<(String, i64)>),
    ExpectLife {
        seat: usize,
        life: i64,
    },
    /// The seat controls this many separate battlefield piles of the card, tapped or not.
    ExpectPiles {
        seat: usize,
        name: String,
        piles: usize,
    },
    /// A creature the seat controls has this power and toughness now, as `expect seat 1 "Name" is 3/3`.
    ExpectPowerToughness {
        seat: usize,
        name: String,
        power: i32,
        toughness: i32,
    },
    /// The seat's permanents untap and have been under its control since the turn began.
    StartOfTurn {
        seat: usize,
    },
    /// A permanent the seat controls is summoning sick, as `expect seat 1 "Name" is summoning sick`.
    ExpectSummoningSick {
        seat: usize,
        name: String,
    },
    /// The seat holds the card in hand but has no legal action to cast it now.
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
    /// `then seat 1 attraction deck is legal in constructed play` (rules 718.2a and 718.2b).
    ExpectAttractionDeck {
        seat: usize,
        limited: bool,
        legal: bool,
    },
    /// `then Test Piper is red` / `then Test Piper is colorless`: checks computed card colors across zones.
    ExpectCardColor {
        seat: Option<usize>,
        name: String,
        color: String,
    },
    /// `then seat 1 commander deck is legal` / `then seat 1 brawl deck is not legal` (rules 903.5, 903.12).
    ExpectFormatDeck {
        seat: usize,
        format: String,
        legal: bool,
    },
    ExpectGameOver {
        winner: Option<usize>,
    },
    /// Fails the scenario when an effect did not do what its own text asked, such as a wrong
    /// token count, as the smoke test does.
    ExpectNoEffectMismatch,
    OrderTriggers(Vec<usize>),
    /// Starts or stops recording the decisions of one loop iteration (rule 733).
    Record {
        start: bool,
    },
    /// Repeats the recorded decisions this many times (rule 733).
    Repeat(mtg_core::Qty),
    /// Answers a proposed shortcut: `None` accepts, `Some(n)` shortens it to n repeats (733.2b).
    AnswerShortcut {
        shorten: Option<mtg_core::Qty>,
    },
    /// The engine must refuse the wrapped step and leave the question as it was.
    ExpectRefused(Box<ScenarioCmd>),
    /// The game ended in a draw.
    ExpectDraw,
    /// The player puts these revealed cards in the first pile (positions, may be empty).
    SeparatePilesStep(Vec<usize>),
    /// The player picks pile 0 or 1.
    ChoosePileStep(usize),
    /// The player picks the face or half to cast by name.
    ChooseFaceStep(String),
    /// The player takes a special action of a permanent, named by its card: `door` is `None`
    /// to turn it face up, or the half to unlock (0 left, 1 right).
    SpecialStep {
        name: String,
        door: Option<usize>,
    },
    /// The player picks the half of a Room an effect changes (0 left, 1 right).
    ChooseDoorStep(usize),
    /// The permanent of this card is face down (or face up) now.
    ExpectFaceDown {
        name: String,
        face_down: bool,
    },
    /// What a seat's view shows of the permanent of this card: its card, or nothing.
    ExpectSees {
        seat: usize,
        name: String,
        sees: bool,
    },
    /// Whether a seat's view shows the hand of another seat (rule 724.4).
    ExpectSeesHand {
        seat: usize,
        of_seat: usize,
        sees: bool,
    },
    /// Whether a seat's view shows the permanent of this card as flipped (rule 710.3).
    ExpectSeesFlipped {
        seat: usize,
        name: String,
        flipped: bool,
    },
    /// The log a seat sees has a line with this text, or none.
    ExpectLogLine {
        seat: usize,
        text: String,
        present: bool,
    },
    /// The seat controls this many face-down permanents.
    ExpectFaceDownCount {
        seat: usize,
        count: usize,
    },
    /// The Room of this card has a half unlocked (or locked) now (0 left, 1 right).
    ExpectDoor {
        name: String,
        door: usize,
        unlocked: bool,
    },
    /// The player gives the creatures of a sector question these sectors in order.
    ChooseSectorStep(Vec<u8>),
    /// The creature has this sector (0 alpha, 1 beta, 2 gamma, none when absent).
    ExpectSector {
        name: String,
        sector: String,
    },
    /// The player keeps these creatures as their party (names, one entry per creature).
    ChoosePartyStep(Vec<String>),
    /// The player answers a pending mode choice of a triggered ability.
    ChooseModesStep(Vec<usize>),
    /// Sets the day or night designation (`day`, `night` or `neither`).
    SetDesignation(String),
    /// Makes a seat the monarch (rule 726.1).
    SetMonarch {
        seat: usize,
    },
    /// Answers the pending question the way a simple bot does, with a legal decision.
    BotAnswers,
    /// Gives a seat the initiative (rule 727.1).
    SetInitiative {
        seat: usize,
    },
    /// Gives a seat rad counters (rule 729.1).
    SetRadCounters {
        seat: usize,
        count: u32,
    },
    /// A named game number: `speed` of a seat (0 for none) or the day or night designation.
    ExpectStat {
        seat: usize,
        stat: String,
        value: String,
    },
    /// Calls heads or tails for a pending coin flip (rule 705.2).
    CallCoinFlipStep(String),
    /// Applies a die roll modifier (0-based option and die index) or skips (rule 706.2).
    ModifyDieRollStep {
        option: Option<usize>,
        die_index: usize,
    },
    /// Chooses which tied lowest die roll to ignore (0-based) (rule 706.6).
    IgnoreDieRollStep(usize),
    /// Chooses which stored die rolls to reroll (0-based) (rule 706.8b).
    ChooseStoredDieRollsStep(Vec<usize>),
    /// Asserts how many stored die rolls a permanent has (rule 706.8a).
    ExpectStoredDieRolls {
        name: String,
        count: usize,
    },
    /// Sets a configuration option for the scenario.
    Option {
        name: String,
        value: String,
    },
    /// The owner of a commander answers whether it goes to the command zone (rule 903.9).
    ChooseCommandZone(bool),
    /// A player takes their companion from outside the game into their hand (rules 702.139a, 903.11).
    TakeCompanion,
    /// A player concedes the game (rule 104.3a).
    Concede {
        seat: usize,
    },
    /// Expects a player seat to have lost.
    ExpectPlayerLost {
        seat: usize,
    },
    ExpectCardTapped {
        seat: Option<usize>,
        name: String,
        tapped: bool,
    },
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
    /// The card on top of a graveyard or library has this name.
    ExpectTopCard {
        seat: usize,
        zone: String,
        name: String,
    },
    ExpectCanCast {
        seat: usize,
        name: String,
    },
    /// The seat has (or has not) a legal action to activate an ability of a permanent it
    /// controls, the ability being the one with this index (any ability when none is named).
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
    /// The game is in this step, as `the step is endofcombat`.
    ExpectStep(String),
    /// "seat 1 decides for seat 2": the player who answers the pending request of
    /// another player they control (rule 724.5).
    ExpectDecider {
        seat: usize,
        for_seat: usize,
    },
    ExpectPowerToughnessAnySeat {
        name: String,
        power: i32,
        toughness: i32,
    },
    /// A step about the game as a whole (see `game_steps`).
    Game(crate::game_steps::GameStep),
}

/// A repeat count: a whole number, or a power of ten written `10^N`.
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
            cmds.push(ScenarioCmd::ZoneSetup { seat, zone, items });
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
            let name = caps.get(2).unwrap().as_str().to_string();
            let rest = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            let (targets, sacrifice) = parse_cast_args(rest)?;
            let (modes, x) = parse_cast_choices(rest)?;
            cmds.push(ScenarioCmd::Cast {
                name,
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
                attacks.push((name, qty, defender_seat, None));
            }
            cmds.push(ScenarioCmd::Attack { attacks, refused });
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
                            split.push((copies.parse()?, each.parse()?));
                        }
                        division
                            .blockers
                            .push((b.get(1).unwrap().as_str().to_string(), split));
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

        // "targets no one" chooses no target for a spell with "up to" targets (rule 115.6).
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
            cmds.push(ScenarioCmd::KeepLegend(rest.trim().parse::<usize>()?));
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
    // A name in double quotes may hold commas, as in "Test Vora, the Bold" x1.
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
        // Flags after the name: 'tapped', 'untapped' and 'sick'.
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

        // Check for 'counters +1/+1: 2'
        let mut i = 0;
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
                counters.push((kind, count));
                tokens.drain(i..=(i + 2).min(tokens.len() - 1));
                continue;
            }
            i += 1;
        }

        // Check for quantity, e.g. x3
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
            });
        }
    }

    Ok(items)
}

/// The choices a cast makes besides its targets: `modes 0,2` and `x 3`.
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

    // A target is a player seat, or an object of a seat, in the order they are chosen.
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
