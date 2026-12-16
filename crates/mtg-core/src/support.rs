use mtg_ir::ability::{Ability, ActivationRestriction, StaticAbility, TriggeredAbility};
use mtg_ir::card_face::CardFace;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::{Filter, SubtypeBatchKind, TargetController};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{CounterKind, ObjProperty, ObjRef, PlayerRef, Value};
use mtg_ir::replacement::{
    AsEntersChoice, DamageModification, DrawReplacementAction, LifeGainModification,
    ReplacementEffect, ReplacementKind,
};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::{
    AttackTargetFilter, Condition, DamageTargetFilter, EventPattern, PlayerFilter, StepPattern,
    Trigger,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsupported {
    pub node: String,
}

impl Unsupported {
    pub fn new(node: impl Into<String>) -> Self {
        Self { node: node.into() }
    }
}

impl std::fmt::Display for Unsupported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unsupported IR: {}", self.node)
    }
}

impl std::error::Error for Unsupported {}

pub const UNSUPPORTED_IR_VARIANTS: &[&str] = &[
    "Trigger::State",
    "PlayerFilter::ControllerOf",
    "AttackTargetFilter::Planeswalker",
    "AttackTargetFilter::Battle",
    "DamageTargetFilter::Planeswalker",
    "DamageTargetFilter::Battle",
    "ObjProperty::Controller",
    "ObjProperty::Owner",
    "ObjProperty::Colors",
    "ObjProperty::CardTypes",
    "ObjProperty::Subtypes",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableLack {
    CastFromExile,
}

pub const TABLE_LACKS: &[TableLack] = &[];

impl TableLack {
    pub fn message(self) -> &'static str {
        match self {
            Self::CastFromExile => "Casting from exile is not available in the table yet",
        }
    }
}

pub fn table_lack(layout: mtg_ir::CardLayout) -> Option<TableLack> {
    let needs = match layout {
        mtg_ir::CardLayout::Adventure => Some(TableLack::CastFromExile),
        _ => None,
    };
    needs.filter(|n| TABLE_LACKS.contains(n))
}

#[inline]
fn check_variant(name: &'static str) -> Result<(), Unsupported> {
    if UNSUPPORTED_IR_VARIANTS.contains(&name) {
        Err(Unsupported::new(name))
    } else {
        Ok(())
    }
}

pub fn engine_supports(face: &CardFace) -> Result<(), Unsupported> {
    for cost in &face.additional_costs {
        check_cost(cost)?;
    }
    for cost in &face.alternative_costs {
        check_cost(cost)?;
    }
    if let Some(filter) = &face.enchant_filter {
        check_filter(filter)?;
    }
    for kw in &face.keywords {
        check_keyword(*kw)?;
    }
    for ability in &face.abilities {
        check_ability(ability)?;
    }
    Ok(())
}

fn check_keyword(kw: KeywordId) -> Result<(), Unsupported> {
    let name = match kw {
        KeywordId::Deathtouch => "KeywordId::Deathtouch",
        KeywordId::Defender => "KeywordId::Defender",
        KeywordId::DoubleStrike => "KeywordId::DoubleStrike",
        KeywordId::FirstStrike => "KeywordId::FirstStrike",
        KeywordId::Flash => "KeywordId::Flash",
        KeywordId::Flying => "KeywordId::Flying",
        KeywordId::Haste => "KeywordId::Haste",
        KeywordId::Hexproof => "KeywordId::Hexproof",
        KeywordId::Indestructible => "KeywordId::Indestructible",
        KeywordId::Lifelink => "KeywordId::Lifelink",
        KeywordId::Menace => "KeywordId::Menace",
        KeywordId::Reach => "KeywordId::Reach",
        KeywordId::Shroud => "KeywordId::Shroud",
        KeywordId::Trample => "KeywordId::Trample",
        KeywordId::Vigilance => "KeywordId::Vigilance",
        KeywordId::Fuse => "KeywordId::Fuse",
        KeywordId::StartYourEngines => "KeywordId::StartYourEngines",
        KeywordId::SpaceSculptor => "KeywordId::SpaceSculptor",
        KeywordId::ReadAhead => "KeywordId::ReadAhead",
        KeywordId::EntersPrepared => "KeywordId::EntersPrepared",
    };
    check_variant(name)
}

fn check_ability(ability: &Ability) -> Result<(), Unsupported> {
    match ability {
        Ability::Spell(effects) => {
            check_variant("Ability::Spell")?;
            for eff in effects {
                check_effect(eff)?;
            }
        }
        Ability::Activated {
            costs,
            effects,
            is_mana_ability: _,
            restrictions,
        } => {
            check_variant("Ability::Activated")?;
            for cost in costs {
                check_cost(cost)?;
            }
            for eff in effects {
                check_effect(eff)?;
            }
            for r in restrictions {
                check_activation_restriction(*r)?;
            }
        }
        Ability::Triggered(ta) => {
            check_variant("Ability::Triggered")?;
            check_triggered_ability(ta)?;
        }
        Ability::Keyword(kw) => {
            check_variant("Ability::Keyword")?;
            check_keyword(*kw)?;
        }
        Ability::CastOnlyAtCombatTiming(_) => {
            check_variant("Ability::CastOnlyAtCombatTiming")?;
        }
        Ability::CastOnlyAfterUpkeep { .. } => {
            check_variant("Ability::CastOnlyAfterUpkeep")?;
        }
        Ability::Ward(costs) => {
            check_variant("Ability::Ward")?;
            for cost in costs {
                check_cost(cost)?;
            }
        }
        Ability::Static(sa) => {
            check_variant("Ability::Static")?;
            check_static_ability(sa)?;
        }
        Ability::OpeningHand(oh) => {
            check_variant("Ability::OpeningHand")?;
            if let mtg_ir::OpeningHandAbility::Reveal { effects } = oh {
                for eff in effects {
                    check_effect(eff)?;
                }
            }
        }
        Ability::ColorIndicator(_) => check_variant("Ability::ColorIndicator")?,
        Ability::SpecialAction(_) => check_variant("Ability::SpecialAction")?,
    }
    Ok(())
}

fn check_activation_restriction(r: ActivationRestriction) -> Result<(), Unsupported> {
    let name = match r {
        ActivationRestriction::SorcerySpeed => "ActivationRestriction::SorcerySpeed",
        ActivationRestriction::OncePerTurn => "ActivationRestriction::OncePerTurn",
        ActivationRestriction::CombatTiming(_) => "ActivationRestriction::CombatTiming",
        ActivationRestriction::AsInstant => "ActivationRestriction::AsInstant",
        ActivationRestriction::ClassLevelIs(_) => "ActivationRestriction::ClassLevelIs",
        ActivationRestriction::ClassLevelAtLeast(_) => "ActivationRestriction::ClassLevelAtLeast",
        ActivationRestriction::ChargeAtLeast(_) => "ActivationRestriction::ChargeAtLeast",
        ActivationRestriction::Solved => "ActivationRestriction::Solved",
    };
    check_variant(name)
}

fn check_static_ability(sa: &StaticAbility) -> Result<(), Unsupported> {
    check_filter(&sa.filter)?;
    for m in &sa.modifications {
        check_continuous_mod(m)?;
    }
    if let Some(cond) = &sa.condition {
        check_condition(cond)?;
    }
    if let Some(repl) = &sa.replacement {
        check_replacement_effect(repl)?;
    }
    Ok(())
}

fn check_triggered_ability(ta: &TriggeredAbility) -> Result<(), Unsupported> {
    check_trigger(&ta.trigger)?;
    for eff in &ta.effects {
        check_effect(eff)?;
    }
    if let Some(cond) = &ta.intervening_if {
        check_condition(cond)?;
    }
    Ok(())
}

fn check_trigger(trigger: &Trigger) -> Result<(), Unsupported> {
    match trigger {
        Trigger::Event {
            event,
            one_or_more: _,
        } => {
            check_variant("Trigger::Event")?;
            check_event_pattern(event)?;
        }
        Trigger::Phase { step, whose } => {
            check_variant("Trigger::Phase")?;
            check_step_pattern(*step)?;
            check_player_filter(whose)?;
        }
        Trigger::State(cond) => {
            check_variant("Trigger::State")?;
            check_condition(cond)?;
        }
        Trigger::VenturedIntoRoom => check_variant("Trigger::VenturedIntoRoom")?,
    }
    Ok(())
}

fn check_step_pattern(step: StepPattern) -> Result<(), Unsupported> {
    let name = match step {
        StepPattern::BeginningOfUpkeep => "StepPattern::BeginningOfUpkeep",
        StepPattern::BeginningOfDraw => "StepPattern::BeginningOfDraw",
        StepPattern::BeginningOfPreCombatMain => "StepPattern::BeginningOfPreCombatMain",
        StepPattern::BeginningOfCombat => "StepPattern::BeginningOfCombat",
        StepPattern::EndOfCombat => "StepPattern::EndOfCombat",
        StepPattern::BeginningOfPostCombatMain => "StepPattern::BeginningOfPostCombatMain",
        StepPattern::BeginningOfEndStep => "StepPattern::BeginningOfEndStep",
        StepPattern::BeginningOfFirstMain => "StepPattern::BeginningOfFirstMain",
        StepPattern::BeginningOfSecondMain => "StepPattern::BeginningOfSecondMain",
    };
    check_variant(name)
}

fn check_event_pattern(event: &EventPattern) -> Result<(), Unsupported> {
    match event {
        EventPattern::ZoneChange {
            filter,
            from: _,
            to: _,
        } => {
            check_variant("EventPattern::ZoneChange")?;
            check_filter(filter)?;
        }
        EventPattern::Dies { filter } => {
            check_variant("EventPattern::Dies")?;
            check_filter(filter)?;
        }
        EventPattern::SpellCast {
            filter,
            caster,
            order: _,
            from_zone: _,
        } => {
            check_variant("EventPattern::SpellCast")?;
            check_filter(filter)?;
            check_player_filter(caster)?;
        }
        EventPattern::SpellCopied { filter } => {
            check_variant("EventPattern::SpellCopied")?;
            check_filter(filter)?;
        }
        EventPattern::AbilityActivated {
            filter,
            not_mana: _,
        } => {
            check_variant("EventPattern::AbilityActivated")?;
            check_filter(filter)?;
        }
        EventPattern::Attacks { filter, alone: _ } => {
            check_variant("EventPattern::Attacks")?;
            check_filter(filter)?;
        }
        EventPattern::AttacksTarget { attacker, target } => {
            check_variant("EventPattern::AttacksTarget")?;
            check_filter(attacker)?;
            check_attack_target_filter(target)?;
        }
        EventPattern::Blocks { blocker, attacker } => {
            check_variant("EventPattern::Blocks")?;
            check_filter(blocker)?;
            if let Some(att) = attacker {
                check_filter(att)?;
            }
        }
        EventPattern::BecomesBlocked {
            attacker, blocker, ..
        } => {
            check_variant("EventPattern::BecomesBlocked")?;
            check_filter(attacker)?;
            if let Some(blk) = blocker {
                check_filter(blk)?;
            }
        }
        EventPattern::DealsDamage {
            source,
            target,
            combat_only: _,
        } => {
            check_variant("EventPattern::DealsDamage")?;
            check_filter(source)?;
            check_damage_target_filter(target)?;
        }
        EventPattern::DealtDamage {
            target,
            combat_only: _,
            excess_only: _,
        } => {
            check_variant("EventPattern::DealtDamage")?;
            check_filter(target)?;
        }
        EventPattern::DamagePrevented { .. } => {
            check_variant("EventPattern::DamagePrevented")?;
        }
        EventPattern::TappedForMana { filter, player } => {
            check_variant("EventPattern::TappedForMana")?;
            check_filter(filter)?;
            check_player_filter(player)?;
        }
        EventPattern::LifeGained { player } => {
            check_variant("EventPattern::LifeGained")?;
            check_player_filter(player)?;
        }
        EventPattern::LifeLost { player } => {
            check_variant("EventPattern::LifeLost")?;
            check_player_filter(player)?;
        }
        EventPattern::DrawCard { player, order: _ } => {
            check_variant("EventPattern::DrawCard")?;
            check_player_filter(player)?;
        }
        EventPattern::Discards { player } => {
            check_variant("EventPattern::Discards")?;
            check_player_filter(player)?;
        }
        EventPattern::BecomesTapped { filter } => {
            check_variant("EventPattern::BecomesTapped")?;
            check_filter(filter)?;
        }
        EventPattern::BecomesUntapped { filter } => {
            check_variant("EventPattern::BecomesUntapped")?;
            check_filter(filter)?;
        }
        EventPattern::CounterAdded {
            filter, counter, ..
        } => {
            check_variant("EventPattern::CounterAdded")?;
            check_filter(filter)?;
            if let Some(c) = counter {
                check_counter_kind(*c)?;
            }
        }
        EventPattern::CounterRemoved { filter, counter } => {
            check_variant("EventPattern::CounterRemoved")?;
            check_filter(filter)?;
            if let Some(c) = counter {
                check_counter_kind(*c)?;
            }
        }
        EventPattern::TokenCreated { filter, player } => {
            check_variant("EventPattern::TokenCreated")?;
            check_filter(filter)?;
            check_player_filter(player)?;
        }
        EventPattern::Sacrificed { filter } => {
            check_variant("EventPattern::Sacrificed")?;
            check_filter(filter)?;
        }
        EventPattern::LandPlayed { player } => {
            check_variant("EventPattern::LandPlayed")?;
            check_player_filter(player)?;
        }
        EventPattern::BecomesTarget { target, targeter } => {
            check_variant("EventPattern::BecomesTarget")?;
            check_filter(target)?;
            if let Some(t) = targeter {
                check_filter(t)?;
            }
        }
        EventPattern::AttackDeclared { attacker, defender } => {
            check_variant("EventPattern::AttackDeclared")?;
            check_player_filter(attacker)?;
            if let Some(d) = defender {
                check_player_filter(d)?;
            }
        }
        EventPattern::Unblocked { attacker } => {
            check_variant("EventPattern::Unblocked")?;
            check_filter(attacker)?;
        }
        EventPattern::CounterSpell { target } => {
            check_variant("EventPattern::CounterSpell")?;
            check_filter(target)?;
        }
        EventPattern::SearchesLibrary { player } => {
            check_variant("EventPattern::SearchesLibrary")?;
            check_player_filter(player)?;
        }
        EventPattern::Shuffles { player } => {
            check_variant("EventPattern::Shuffles")?;
            check_player_filter(player)?;
        }
        EventPattern::LosesGame { player } => {
            check_variant("EventPattern::LosesGame")?;
            check_player_filter(player)?;
        }
        EventPattern::Transforms { filter } => {
            check_variant("EventPattern::Transforms")?;
            check_filter(filter)?;
        }
        EventPattern::TurnedFaceUp { filter } => {
            check_variant("EventPattern::TurnedFaceUp")?;
            check_filter(filter)?;
        }
        EventPattern::UnlocksDoor { .. } => {
            check_variant("EventPattern::UnlocksDoor")?;
        }
        EventPattern::Mutates { filter } => {
            check_variant("EventPattern::Mutates")?;
            check_filter(filter)?;
        }
        EventPattern::ClassLevelUp { .. } => {
            check_variant("EventPattern::ClassLevelUp")?;
        }
        EventPattern::Attached { attachment, target } => {
            check_variant("EventPattern::Attached")?;
            check_filter(attachment)?;
            if let Some(t) = target {
                check_filter(t)?;
            }
        }
        EventPattern::Unattached { attachment } => {
            check_variant("EventPattern::Unattached")?;
            check_filter(attachment)?;
        }
        EventPattern::ControlLost { filter } => {
            check_variant("EventPattern::ControlLost")?;
            check_filter(filter)?;
        }
        EventPattern::SpellResolved => {
            check_variant("EventPattern::SpellResolved")?;
        }
        EventPattern::SagaChapter { saga, chapter: _ } => {
            check_variant("EventPattern::SagaChapter")?;
            check_filter(saga)?;
        }
        EventPattern::BattleDefeated { filter } => {
            check_variant("EventPattern::BattleDefeated")?;
            check_filter(filter)?;
        }
        EventPattern::Scry { player } => {
            check_variant("EventPattern::Scry")?;
            check_player_filter(player)?;
        }
        EventPattern::TakeInitiative { player } => {
            check_variant("EventPattern::TakeInitiative")?;
            check_player_filter(player)?;
        }
        EventPattern::Surveil { player } => {
            check_variant("EventPattern::Surveil")?;
            check_player_filter(player)?;
        }
        EventPattern::Explore { filter } => {
            check_variant("EventPattern::Explore")?;
            check_filter(filter)?;
        }
        EventPattern::Cycle { player, filter } => {
            check_variant("EventPattern::Cycle")?;
            check_player_filter(player)?;
            check_filter(filter)?;
        }
        EventPattern::Crew { vehicle } => {
            check_variant("EventPattern::Crew")?;
            check_filter(vehicle)?;
        }
        EventPattern::Equip { equipment } => {
            check_variant("EventPattern::Equip")?;
            check_filter(equipment)?;
        }
        EventPattern::Fight { filter } => {
            check_variant("EventPattern::Fight")?;
            check_filter(filter)?;
        }
        EventPattern::Proliferate { player } => {
            check_variant("EventPattern::Proliferate")?;
            check_player_filter(player)?;
        }
        EventPattern::AnyOf(patterns) => {
            check_variant("EventPattern::AnyOf")?;
            for p in patterns {
                check_event_pattern(p)?;
            }
        }
        EventPattern::CommitsCrime { player } => {
            check_variant("EventPattern::CommitsCrime")?;
            check_player_filter(player)?;
        }
        EventPattern::Expends { player, amount: _ } => {
            check_variant("EventPattern::Expends")?;
            check_player_filter(player)?;
        }
        EventPattern::RollsToVisit { player, .. } => {
            check_variant("EventPattern::RollsToVisit")?;
            check_player_filter(player)?;
        }
        EventPattern::FacesDilemma { player } => {
            check_variant("EventPattern::FacesDilemma")?;
            check_player_filter(player)?;
        }
        EventPattern::FlipsCoin { player } => {
            check_variant("EventPattern::FlipsCoin")?;
            check_player_filter(player)?;
        }
        EventPattern::WinsCoinFlip { player } => {
            check_variant("EventPattern::WinsCoinFlip")?;
            check_player_filter(player)?;
        }
        EventPattern::LosesCoinFlip { player } => {
            check_variant("EventPattern::LosesCoinFlip")?;
            check_player_filter(player)?;
        }
        EventPattern::RollsDie { player, .. } => {
            check_variant("EventPattern::RollsDie")?;
            check_player_filter(player)?;
        }
        EventPattern::CardRevealed { filter, player } => {
            check_variant("EventPattern::CardRevealed")?;
            check_filter(filter)?;
            check_player_filter(player)?;
        }
    }
    Ok(())
}

fn check_attack_target_filter(target: &AttackTargetFilter) -> Result<(), Unsupported> {
    match target {
        AttackTargetFilter::Any => check_variant("AttackTargetFilter::Any"),
        AttackTargetFilter::Player(pf) => {
            check_variant("AttackTargetFilter::Player")?;
            check_player_filter(pf)
        }
        AttackTargetFilter::Planeswalker => check_variant("AttackTargetFilter::Planeswalker"),
        AttackTargetFilter::Battle => check_variant("AttackTargetFilter::Battle"),
    }
}

fn check_damage_target_filter(target: &DamageTargetFilter) -> Result<(), Unsupported> {
    match target {
        DamageTargetFilter::Any => check_variant("DamageTargetFilter::Any"),
        DamageTargetFilter::Player(pf) => {
            check_variant("DamageTargetFilter::Player")?;
            check_player_filter(pf)
        }
        DamageTargetFilter::PlayerOrPlaneswalker => {
            check_variant("DamageTargetFilter::PlayerOrPlaneswalker")
        }
        DamageTargetFilter::Creature(maybe_f) => {
            check_variant("DamageTargetFilter::Creature")?;
            if let Some(f) = maybe_f {
                check_filter(f)?;
            }
            Ok(())
        }
        DamageTargetFilter::Planeswalker => check_variant("DamageTargetFilter::Planeswalker"),
        DamageTargetFilter::Battle => check_variant("DamageTargetFilter::Battle"),
    }
}

fn check_player_filter(player: &PlayerFilter) -> Result<(), Unsupported> {
    match player {
        PlayerFilter::You => check_variant("PlayerFilter::You"),
        PlayerFilter::Opponent => check_variant("PlayerFilter::Opponent"),
        PlayerFilter::Any => check_variant("PlayerFilter::Any"),
        PlayerFilter::Defending => check_variant("PlayerFilter::Defending"),
        PlayerFilter::Triggering => check_variant("PlayerFilter::Triggering"),
        PlayerFilter::ControllerOf(obj) => {
            check_variant("PlayerFilter::ControllerOf")?;
            check_obj_ref(obj)
        }
    }
}

fn check_cost(cost: &Cost) -> Result<(), Unsupported> {
    match cost {
        Cost::Mana(_) => check_variant("Cost::Mana"),
        Cost::Tap => check_variant("Cost::Tap"),
        Cost::SacrificeSelf => check_variant("Cost::SacrificeSelf"),
        Cost::SacrificeGranter => check_variant("Cost::SacrificeGranter"),
        Cost::ExileSelfFromGraveyard => check_variant("Cost::ExileSelfFromGraveyard"),
        Cost::MayExileFromGraveyard { filter, .. } => {
            check_variant("Cost::MayExileFromGraveyard")?;
            check_filter(filter)
        }
        Cost::Sacrifice { filter, count } => {
            check_variant("Cost::Sacrifice")?;
            check_filter(filter)?;
            check_value(count)
        }
        Cost::PayLife(v) => {
            check_variant("Cost::PayLife")?;
            check_value(v)
        }
        Cost::Loyalty(_) => check_variant("Cost::Loyalty"),
        Cost::Crew(_) => check_variant("Cost::Crew"),
        Cost::DiscardCard(v) => {
            check_variant("Cost::DiscardCard")?;
            check_value(v)
        }
        Cost::Kicker(_) => check_variant("Cost::Kicker"),
        Cost::Flashback(_) => check_variant("Cost::Flashback"),
        Cost::Morph(_) => check_variant("Cost::Morph"),
        Cost::Megamorph(_) => check_variant("Cost::Megamorph"),
        Cost::Disguise(_) => check_variant("Cost::Disguise"),
        Cost::Station => check_variant("Cost::Station"),
        Cost::Mutate(_) => check_variant("Cost::Mutate"),
        Cost::Untap => check_variant("Cost::Untap"),
        Cost::PayPlayerCounters { count, .. } => {
            check_variant("Cost::PayPlayerCounters")?;
            check_value(count)
        }
        Cost::ManaCostOf(obj_ref) => {
            check_variant("Cost::ManaCostOf")?;
            check_obj_ref(obj_ref)
        }
    }
}

fn check_effect(eff: &Effect) -> Result<(), Unsupported> {
    match eff {
        Effect::BecomeAura { end_cost } => {
            check_variant("Effect::BecomeAura")?;
            for c in end_cost {
                check_cost(c)?;
            }
        }
        Effect::DealDamageExcessToController { target, amount } => {
            check_variant("Effect::DealDamageExcessToController")?;
            check_affected(target)?;
            check_value(amount)?;
        }
        Effect::DealDamage { target, amount } => {
            check_variant("Effect::DealDamage")?;
            check_affected(target)?;
            check_value(amount)?;
        }
        Effect::DealDamageDivided { amount, .. } => {
            check_variant("Effect::DealDamageDivided")?;
            check_value(amount)?;
        }
        Effect::ExileTopOfLibrary { count, player, .. } => {
            check_variant("Effect::ExileTopOfLibrary")?;
            check_value(count)?;
            check_player_ref(player)?;
        }
        Effect::MayCastResult { .. } => {
            check_variant("Effect::MayCastResult")?;
        }
        Effect::DrawRevealDiscardUnlessLand { player } => {
            check_variant("Effect::DrawRevealDiscardUnlessLand")?;
            check_player_ref(player)?;
        }
        Effect::Draw { count, player } => {
            check_variant("Effect::Draw")?;
            check_value(count)?;
            check_player_ref(player)?;
        }
        Effect::SetLife { value, player } => {
            check_variant("Effect::SetLife")?;
            check_value(value)?;
            check_player_ref(player)?;
        }
        Effect::GainLife { amount, player } => {
            check_variant("Effect::GainLife")?;
            check_value(amount)?;
            check_player_ref(player)?;
        }
        Effect::Mill { count, player } => {
            check_variant("Effect::Mill")?;
            check_value(count)?;
            check_player_ref(player)?;
        }
        Effect::PutTopIntoHand { count, player } => {
            check_variant("Effect::PutTopIntoHand")?;
            check_value(count)?;
            check_player_ref(player)?;
        }
        Effect::Discard { count, player } => {
            check_variant("Effect::Discard")?;
            check_value(count)?;
            check_player_ref(player)?;
        }
        Effect::ReturnAllFromGraveyard { filter, to: _ } => {
            check_variant("Effect::ReturnAllFromGraveyard")?;
            check_filter(filter)?;
        }
        Effect::PutTopOntoBattlefield { player } => {
            check_variant("Effect::PutTopOntoBattlefield")?;
            check_player_ref(player)?;
        }
        Effect::CreateTokenCopyOfLastTarget { .. } => {
            check_variant("Effect::CreateTokenCopyOfLastTarget")?;
        }
        Effect::CreateNamedToken { .. } => {
            check_variant("Effect::CreateNamedToken")?;
        }
        Effect::TakeFromOutsideGame { .. } => {
            check_variant("Effect::TakeFromOutsideGame")?;
        }
        Effect::CreateEmblem { .. } => {
            check_variant("Effect::CreateEmblem")?;
        }
        Effect::ReturnSource { .. } => {
            check_variant("Effect::ReturnSource")?;
        }
        Effect::ReturnGranter { .. } => {
            check_variant("Effect::ReturnGranter")?;
        }
        Effect::DealDamageFrom {
            source,
            target,
            amount,
        } => {
            check_variant("Effect::DealDamageFrom")?;
            check_obj_ref(source)?;
            check_affected(target)?;
            check_value(amount)?;
        }
        Effect::ReturnCard { target, .. } => {
            check_variant("Effect::ReturnCard")?;
            check_target_spec(target)?;
        }
        Effect::LoseLife { amount, player } => {
            check_variant("Effect::LoseLife")?;
            check_value(amount)?;
            check_player_ref(player)?;
        }
        Effect::GameResult { player, .. } => {
            check_variant("Effect::GameResult")?;
            check_player_ref(player)?;
        }
        Effect::SacrificeChoice {
            player,
            filter,
            count,
        } => {
            check_variant("Effect::SacrificeChoice")?;
            check_filter(filter)?;
            check_value(count)?;
            check_player_ref(player)?;
        }
        Effect::GivePlayerCounters { player, count, .. } => {
            check_variant("Effect::GivePlayerCounters")?;
            check_value(count)?;
            check_player_ref(player)?;
        }
        Effect::Destroy { target } => {
            check_variant("Effect::Destroy")?;
            check_affected(target)?;
        }
        Effect::Exile { target, until: _ } => {
            check_variant("Effect::Exile")?;
            check_affected(target)?;
        }
        Effect::CreateToken {
            count,
            power: _,
            toughness: _,
            colors: _,
            subtypes: _,
            card_types: _,
            keywords,
            abilities,
            player,
            name: _,
            supertypes: _,
        } => {
            check_variant("Effect::CreateToken")?;
            check_value(count)?;
            check_player_ref(player)?;
            for kw in keywords {
                check_keyword(*kw)?;
            }
            for ab in abilities {
                check_ability(ab)?;
            }
        }
        Effect::PutCounters {
            target,
            counter,
            count,
        } => {
            check_variant("Effect::PutCounters")?;
            check_affected(target)?;
            check_counter_kind(*counter)?;
            check_value(count)?;
        }
        Effect::RemoveCounters {
            target,
            counter,
            count,
        } => {
            check_variant("Effect::RemoveCounters")?;
            check_affected(target)?;
            check_counter_kind(*counter)?;
            check_value(count)?;
        }
        Effect::PutSticker { .. } => {
            check_variant("Effect::PutSticker")?;
        }
        Effect::MoveAllCounters { from, to } => {
            check_variant("Effect::MoveAllCounters")?;
            check_obj_ref(from)?;
            check_affected(to)?;
        }
        Effect::MoveCounters {
            from,
            to,
            counter,
            count,
        } => {
            check_variant("Effect::MoveCounters")?;
            check_affected(from)?;
            check_affected(to)?;
            check_counter_kind(*counter)?;
            check_value(count)?;
        }
        Effect::Retarget { target, .. } => {
            check_variant("Effect::Retarget")?;
            check_target_spec(target)?;
        }
        Effect::CounterSpell { target } => {
            check_variant("Effect::CounterSpell")?;
            check_target_spec(target)?;
        }
        Effect::CounterAllSpells { except_source: _ } => {
            check_variant("Effect::CounterAllSpells")?;
        }
        Effect::CounterUnlessPays { cost } => {
            check_variant("Effect::CounterUnlessPays")?;
            for c in cost {
                check_cost(c)?;
            }
        }
        Effect::UnlessPays { cost, effect, .. } => {
            check_variant("Effect::UnlessPays")?;
            for c in cost {
                check_cost(c)?;
            }
            check_effect(effect)?;
        }
        Effect::Sacrifice { target } => {
            check_variant("Effect::Sacrifice")?;
            check_affected(target)?;
        }
        Effect::Tap { target } => {
            check_variant("Effect::Tap")?;
            check_affected(target)?;
        }
        Effect::Untap { target } => {
            check_variant("Effect::Untap")?;
            check_affected(target)?;
        }
        Effect::ContinuousMod {
            affected,
            power_mod: _,
            toughness_mod: _,
            keywords,
        } => {
            check_variant("Effect::ContinuousMod")?;
            check_affected(affected)?;
            for kw in keywords {
                check_keyword(*kw)?;
            }
        }
        Effect::Continuous {
            affected,
            modifications,
            duration: _,
        } => {
            check_variant("Effect::Continuous")?;
            check_affected(affected)?;
            for m in modifications {
                check_continuous_mod(m)?;
            }
        }
        Effect::AddMana { player, mana: _ } => {
            check_variant("Effect::AddMana")?;
            check_player_ref(player)?;
        }
        Effect::AddRestrictedMana { player, .. } => {
            check_variant("Effect::AddRestrictedMana")?;
            check_player_ref(player)?;
        }
        Effect::CreateDelayedTrigger {
            ability,
            one_shot: _,
            until_end_of_turn: _,
        } => {
            check_variant("Effect::CreateDelayedTrigger")?;
            check_triggered_ability(ability)?;
        }
        Effect::GrantTrigger {
            target,
            ability,
            until_end_of_turn: _,
        } => {
            check_variant("Effect::GrantTrigger")?;
            check_affected(target)?;
            check_triggered_ability(ability)?;
        }
        Effect::ChooseColor => check_variant("Effect::ChooseColor")?,
        Effect::PreventDamageFromChosenSource {
            source_filter,
            amount,
            ..
        } => {
            check_variant("Effect::PreventDamageFromChosenSource")?;
            if let Some(f) = source_filter {
                check_filter(f)?;
            }
            if let Some(v) = amount {
                check_value(v)?;
            }
        }
        Effect::ChangeText {
            target,
            kind: _,
            from: _,
            to: _,
        } => {
            check_variant("Effect::ChangeText")?;
            check_affected(target)?;
        }
        Effect::ExchangeText { target } => {
            check_variant("Effect::ExchangeText")?;
            check_affected(target)?;
        }
        Effect::NextSpellCostReduction { reduction: _ } => {
            check_variant("Effect::NextSpellCostReduction")?;
        }
        Effect::PumpByValue {
            affected,
            power,
            toughness,
        } => {
            check_variant("Effect::PumpByValue")?;
            check_affected(affected)?;
            check_value(power)?;
            check_value(toughness)?;
        }
        Effect::NoteAmount { value } => {
            check_variant("Effect::NoteAmount")?;
            check_value(value)?;
        }
        Effect::ReflexiveTrigger { ability } => {
            check_variant("Effect::ReflexiveTrigger")?;
            check_triggered_ability(ability)?;
        }
        Effect::PayAnyNumberOfTimes { .. } => {
            check_variant("Effect::PayAnyNumberOfTimes")?;
        }
        Effect::Conditional { condition, effects } => {
            check_variant("Effect::Conditional")?;
            check_condition(condition)?;
            for e in effects {
                check_effect(e)?;
            }
        }
        Effect::SelfReplacement {
            condition,
            replacement,
            replaced,
        } => {
            check_variant("Effect::SelfReplacement")?;
            check_condition(condition)?;
            for e in replacement.iter().chain(std::iter::once(&**replaced)) {
                check_effect(e)?;
            }
        }
        Effect::CreateReplacement {
            replacement,
            duration: _,
        } => {
            check_variant("Effect::CreateReplacement")?;
            check_replacement_effect(replacement)?;
        }
        Effect::CreateTokenCopy {
            target,
            count,
            exceptions,
            player,
        } => {
            check_variant("Effect::CreateTokenCopy")?;
            check_target_spec(target)?;
            check_value(count)?;
            check_player_ref(player)?;
            for m in exceptions {
                check_continuous_mod(m)?;
            }
        }
        Effect::CopySpell {
            target,
            choose_new_targets: _,
        } => {
            check_variant("Effect::CopySpell")?;
            check_affected(target)?;
        }
        Effect::CopyAbility {
            target,
            choose_new_targets: _,
        } => {
            check_variant("Effect::CopyAbility")?;
            check_affected(target)?;
        }
        Effect::Attach { target } => {
            check_variant("Effect::Attach")?;
            check_target_spec(target)?;
        }
        Effect::AttachCreatedToken { target } => {
            check_variant("Effect::AttachCreatedToken")?;
            check_target_spec(target)?;
        }
        Effect::Unattach => {
            check_variant("Effect::Unattach")?;
        }
        Effect::BecomeCopy { .. } => {
            check_variant("Effect::BecomeCopy")?;
        }
        Effect::CopyForEachCouldTarget { spell, .. } => {
            check_variant("Effect::CopyForEachCouldTarget")?;
            check_affected(spell)?;
        }
        Effect::CopyWithTarget { spell, new_target } => {
            check_variant("Effect::CopyWithTarget")?;
            check_affected(spell)?;
            check_target_spec(new_target)?;
        }
        Effect::CastCopy { cards, .. } => {
            check_variant("Effect::CastCopy")?;
            check_affected(cards)?;
        }
        Effect::NoteCardName { card } => {
            check_variant("Effect::NoteCardName")?;
            check_affected(card)?;
        }
        Effect::CastNotedCopy { .. } => {
            check_variant("Effect::CastNotedCopy")?;
        }
        Effect::CastCopyByName { .. } => {
            check_variant("Effect::CastCopyByName")?;
        }
        Effect::CastExiled { .. } => {
            check_variant("Effect::CastExiled")?;
        }
        Effect::Transform { target } => {
            check_variant("Effect::Transform")?;
            check_affected(target)?;
        }
        Effect::Flip { target } => {
            check_variant("Effect::Flip")?;
            check_affected(target)?;
        }
        Effect::SetPrepared { target, .. } => {
            check_variant("Effect::SetPrepared")?;
            check_affected(target)?;
        }
        Effect::ControlPlayer { player } => {
            check_variant("Effect::ControlPlayer")?;
            check_player_ref(player)?;
        }
        Effect::RestartGame { leave_in_exile, .. } => {
            check_variant("Effect::RestartGame")?;
            if let Some(f) = leave_in_exile {
                check_filter(f)?;
            }
        }
        Effect::BecomeDayNight { .. } => {
            check_variant("Effect::BecomeDayNight")?;
        }
        Effect::BecomeMonarch { player } => {
            check_variant("Effect::BecomeMonarch")?;
            check_player_ref(player)?;
        }
        Effect::TakeInitiative { player } => {
            check_variant("Effect::TakeInitiative")?;
            check_player_ref(player)?;
        }
        Effect::RadiationCheck { player } => {
            check_variant("Effect::RadiationCheck")?;
            check_player_ref(player)?;
        }
        Effect::IncreaseSpeed { player } => {
            check_variant("Effect::IncreaseSpeed")?;
            check_player_ref(player)?;
        }
        Effect::EndTurnOrPhase { .. } => {
            check_variant("Effect::EndTurnOrPhase")?;
        }
        Effect::StationCounters => {
            check_variant("Effect::StationCounters")?;
        }
        Effect::BecomeSolved => {
            check_variant("Effect::BecomeSolved")?;
        }
        Effect::ReturnToHand { target } => {
            check_variant("Effect::ReturnToHand")?;
            check_affected(target)?;
        }
        Effect::PutOnTopOfLibrary { target } => {
            check_variant("Effect::PutOnTopOfLibrary")?;
            check_affected(target)?;
        }
        Effect::Flicker { target, .. } => {
            check_variant("Effect::Flicker")?;
            check_affected(target)?;
        }
        Effect::OpenAttraction => {
            check_variant("Effect::OpenAttraction")?;
        }
        Effect::Meld { .. } => {
            check_variant("Effect::Meld")?;
        }
        Effect::SetClassLevel { .. } => {
            check_variant("Effect::SetClassLevel")?;
        }
        Effect::UnlockDoor { target } => {
            check_variant("Effect::UnlockDoor")?;
            check_affected(target)?;
        }
        Effect::LockDoor { target } => {
            check_variant("Effect::LockDoor")?;
            check_affected(target)?;
        }
        Effect::Manifest { player, .. } => {
            check_variant("Effect::Manifest")?;
            check_player_ref(player)?;
        }
        Effect::TurnFaceDown { target } => {
            check_variant("Effect::TurnFaceDown")?;
            check_affected(target)?;
        }
        Effect::TurnFaceUp { target } => {
            check_variant("Effect::TurnFaceUp")?;
            check_affected(target)?;
        }
        Effect::RevealFaceDown { target, .. } => {
            check_variant("Effect::RevealFaceDown")?;
            check_affected(target)?;
        }
        Effect::PutExiledToGraveyard { .. } => {
            check_variant("Effect::PutExiledToGraveyard")?;
        }
        Effect::EachPlayerChoosesParty => {
            check_variant("Effect::EachPlayerChoosesParty")?;
        }
        Effect::SeparateIntoPiles { .. } => {
            check_variant("Effect::SeparateIntoPiles")?;
        }
        Effect::Modal(modes) => {
            check_variant("Effect::Modal")?;
            for m in &modes.modes {
                for c in &m.costs {
                    check_cost(c)?;
                }
                for e in &m.effects {
                    check_effect(e)?;
                }
            }
        }
        Effect::Venture => {
            check_variant("Effect::Venture")?;
        }
        Effect::VentureInto { .. } => {
            check_variant("Effect::VentureInto")?;
        }
        Effect::ExileFaceDown { target } => {
            check_variant("Effect::ExileFaceDown")?;
            check_affected(target)?;
        }
        Effect::MayCastExiled { object } => {
            check_variant("Effect::MayCastExiled")?;
            check_obj_ref(object)?;
        }
        Effect::ReturnExiledWith { .. } => {
            check_variant("Effect::ReturnExiledWith")?;
        }
        Effect::TurnStructure { .. } => {
            check_variant("Effect::TurnStructure")?;
        }
        Effect::DiscardHand { player } => {
            check_variant("Effect::DiscardHand")?;
            check_player_ref(player)?;
        }
        Effect::PutInLibrary { target, .. } => {
            check_variant("Effect::PutInLibrary")?;
            check_target_spec(target)?;
        }
        Effect::AttachEntering { object, target } => {
            check_variant("Effect::AttachEntering")?;
            check_obj_ref(object)?;
            check_target_spec(target)?;
        }
        Effect::PreventAllDamageFrom { target, .. } => {
            check_variant("Effect::PreventAllDamageFrom")?;
            check_target_spec(target)?;
        }
        Effect::EnterCombat { object, entry } => {
            check_variant("Effect::EnterCombat")?;
            check_affected(object)?;
            match entry {
                mtg_ir::effect::CombatEntry::Attacking { defender, .. } => {
                    if let mtg_ir::effect::DefenderSpec::Player(player) = defender {
                        check_player_ref(player)?;
                    }
                }
                mtg_ir::effect::CombatEntry::Blocking { attacker } => {
                    check_target_spec(attacker)?;
                }
            }
        }
        Effect::ReselectAttack { target } => {
            check_variant("Effect::ReselectAttack")?;
            check_affected(target)?;
        }
        Effect::FlipCoin {
            player,
            on_win,
            on_lose,
            on_heads,
            on_tails,
            ..
        } => {
            check_variant("Effect::FlipCoin")?;
            check_player_ref(player)?;
            for e in on_win
                .iter()
                .chain(on_lose.iter())
                .chain(on_heads.iter())
                .chain(on_tails.iter())
            {
                check_effect(e)?;
            }
        }
        Effect::RollDie {
            player,
            results_table,
            effects,
            on_doubles,
            ..
        } => {
            check_variant("Effect::RollDie")?;
            check_player_ref(player)?;
            for e in effects
                .iter()
                .chain(on_doubles.iter())
                .chain(results_table.iter().flat_map(|r| r.effects.iter()))
            {
                check_effect(e)?;
            }
        }
        Effect::RerollStoredDice { .. } => {
            check_variant("Effect::RerollStoredDice")?;
        }
    }
    Ok(())
}

fn check_affected(affected: &Affected) -> Result<(), Unsupported> {
    match affected {
        Affected::Target(spec) => {
            check_variant("Affected::Target")?;
            check_target_spec(spec)
        }
        Affected::Filtered(filter) => {
            check_variant("Affected::Filtered")?;
            check_filter(filter)
        }
        Affected::Ref(obj) => {
            check_variant("Affected::Ref")?;
            check_obj_ref(obj)
        }
        Affected::Players(pref) => {
            check_variant("Affected::Players")?;
            check_player_ref(pref)
        }
    }
}

fn check_target_spec(spec: &TargetSpec) -> Result<(), Unsupported> {
    check_target_filter(&spec.filter)
}

fn check_target_filter(tf: &TargetFilter) -> Result<(), Unsupported> {
    match tf {
        TargetFilter::AnyTarget => check_variant("TargetFilter::AnyTarget"),
        TargetFilter::Player => check_variant("TargetFilter::Player"),
        TargetFilter::Opponent => check_variant("TargetFilter::Opponent"),
        TargetFilter::Permanent(f) => {
            check_variant("TargetFilter::Permanent")?;
            check_filter(f)
        }
        TargetFilter::CardInYourGraveyard(f) => {
            check_variant("TargetFilter::CardInYourGraveyard")?;
            check_filter(f)
        }
        TargetFilter::CardInAnyGraveyard(f) => {
            check_variant("TargetFilter::CardInAnyGraveyard")?;
            check_filter(f)
        }
        TargetFilter::Spell(f) => {
            check_variant("TargetFilter::Spell")?;
            check_filter(f)
        }
        TargetFilter::Ability(f) => {
            check_variant("TargetFilter::Ability")?;
            check_filter(f)
        }
        TargetFilter::PerOpponent(inner) => {
            check_variant("TargetFilter::PerOpponent")?;
            check_target_filter(inner)
        }
    }
}

fn check_player_ref(pref: &PlayerRef) -> Result<(), Unsupported> {
    match pref {
        PlayerRef::You => check_variant("PlayerRef::You"),
        PlayerRef::Controller(obj) => {
            check_variant("PlayerRef::Controller")?;
            check_obj_ref(obj)
        }
        PlayerRef::Owner(obj) => {
            check_variant("PlayerRef::Owner")?;
            check_obj_ref(obj)
        }
        PlayerRef::Target(spec) => {
            check_variant("PlayerRef::Target")?;
            check_target_spec(spec)
        }
        PlayerRef::Each(f) => {
            check_variant("PlayerRef::Each")?;
            check_filter(f)
        }
        PlayerRef::TriggeringPlayer => check_variant("PlayerRef::TriggeringPlayer"),
        PlayerRef::Chosen => check_variant("PlayerRef::Chosen"),
        PlayerRef::DefendingPlayer(obj) => {
            check_variant("PlayerRef::DefendingPlayer")?;
            check_obj_ref(obj)
        }
    }
}

fn check_obj_ref(obj: &ObjRef) -> Result<(), Unsupported> {
    match obj {
        ObjRef::Target(_) => check_variant("ObjRef::Target"),
        ObjRef::Source => check_variant("ObjRef::Source"),
        ObjRef::Result(_) => check_variant("ObjRef::Result"),
        ObjRef::Triggering => check_variant("ObjRef::Triggering"),
        ObjRef::AttachedTo => check_variant("ObjRef::AttachedTo"),
        ObjRef::Granter => check_variant("ObjRef::Granter"),
    }
}

fn check_counter_kind(counter: CounterKind) -> Result<(), Unsupported> {
    let name = match counter {
        CounterKind::P1P1 => "CounterKind::P1P1",
        CounterKind::M1M1 => "CounterKind::M1M1",
        CounterKind::Loyalty => "CounterKind::Loyalty",
        CounterKind::Defense => "CounterKind::Defense",
        CounterKind::Lore => "CounterKind::Lore",
        CounterKind::Shield => "CounterKind::Shield",
        CounterKind::Stun => "CounterKind::Stun",
        CounterKind::Level => "CounterKind::Level",
        CounterKind::Charge => "CounterKind::Charge",
        CounterKind::Poison => "CounterKind::Poison",
        CounterKind::Energy => "CounterKind::Energy",
        CounterKind::Experience => "CounterKind::Experience",
        CounterKind::Ticket => "CounterKind::Ticket",
        CounterKind::Finality => "CounterKind::Finality",
        CounterKind::Hone => "CounterKind::Hone",
        CounterKind::Rad => "CounterKind::Rad",
        CounterKind::Keyword(_) => "CounterKind::Keyword",
    };
    check_variant(name)
}

fn check_condition(cond: &Condition) -> Result<(), Unsupported> {
    match cond {
        Condition::Compare { lhs, cmp: _, rhs } => {
            check_variant("Condition::Compare")?;
            check_value(lhs)?;
            check_value(rhs)?;
        }
        Condition::ControlCount {
            filter,
            cmp: _,
            count,
        } => {
            check_variant("Condition::ControlCount")?;
            check_filter(filter)?;
            check_value(count)?;
        }
        Condition::YourTurn => {
            check_variant("Condition::YourTurn")?;
        }
        Condition::YouControl(filter) => {
            check_variant("Condition::YouControl")?;
            check_filter(filter)?;
        }
        Condition::TargetsMatch(filter) => {
            check_variant("Condition::TargetsMatch")?;
            check_filter(filter)?;
        }
        Condition::Not(inner) => {
            check_variant("Condition::Not")?;
            check_condition(inner)?;
        }
        Condition::LifeTotal {
            player,
            cmp: _,
            value,
        } => {
            check_variant("Condition::LifeTotal")?;
            check_player_ref(player)?;
            check_value(value)?;
        }
        Condition::ClassLevel { .. } => {
            check_variant("Condition::ClassLevel")?;
        }
        Condition::Solved => {
            check_variant("Condition::Solved")?;
        }
        Condition::All(all) => {
            check_variant("Condition::All")?;
            for c in all {
                check_condition(c)?;
            }
        }
        Condition::CounterRange { counter, .. } => {
            check_variant("Condition::CounterRange")?;
            check_counter_kind(*counter)?;
        }
        Condition::HasCounter { target, counter } => {
            check_variant("Condition::HasCounter")?;
            check_obj_ref(target)?;
            check_counter_kind(*counter)?;
        }
        Condition::AttackedThisTurn => {
            check_variant("Condition::AttackedThisTurn")?;
        }
        Condition::HadToAttack => {
            check_variant("Condition::HadToAttack")?;
        }
        Condition::AllTriggerConditionsThisTurn => {
            check_variant("Condition::AllTriggerConditionsThisTurn")?;
        }
        Condition::ChoseWord(_) => {
            check_variant("Condition::ChoseWord")?;
        }
        Condition::PaidAsEntered => {
            check_variant("Condition::PaidAsEntered")?;
        }
        Condition::CanMeldWith { .. } => {
            check_variant("Condition::CanMeldWith")?;
        }
        Condition::WasKicked => {
            check_variant("Condition::WasKicked")?;
        }
        Condition::AbilityResolvedThisTurn(_) => {
            check_variant("Condition::AbilityResolvedThisTurn")?;
        }
        Condition::SourceInZone(_) => {
            check_variant("Condition::SourceInZone")?;
        }
        Condition::SourceNotInZones(_) => {
            check_variant("Condition::SourceNotInZones")?;
        }
    }
    Ok(())
}

fn check_value(val: &Value) -> Result<(), Unsupported> {
    match val {
        Value::Fixed(_) => check_variant("Value::Fixed"),
        Value::X => check_variant("Value::X"),
        Value::EventAmount => check_variant("Value::EventAmount"),
        Value::Property { of, prop } => {
            check_variant("Value::Property")?;
            check_obj_ref(of)?;
            check_obj_property(prop)?;
            Ok(())
        }
        Value::Count(obj) => {
            check_variant("Value::Count")?;
            check_obj_ref(obj)
        }
        Value::OtherSpellsCastThisTurn => check_variant("Value::OtherSpellsCastThisTurn"),
        Value::CreaturesAttackedThisTurn => check_variant("Value::CreaturesAttackedThisTurn"),
        Value::CommanderProperty { player, prop } => {
            check_variant("Value::CommanderProperty")?;
            check_player_ref(player)?;
            check_obj_property(prop)
        }
        Value::CommanderColorIdentityCount(player) => {
            check_variant("Value::CommanderColorIdentityCount")?;
            check_player_ref(player)
        }
        Value::CountMatching(filter) => {
            check_variant("Value::CountMatching")?;
            check_filter(filter)
        }
        Value::Sum(a, b) => {
            check_variant("Value::Sum")?;
            check_value(a)?;
            check_value(b)
        }
        Value::Product(a, b) => {
            check_variant("Value::Product")?;
            check_value(a)?;
            check_value(b)
        }
        Value::Difference(a, b) => {
            check_variant("Value::Difference")?;
            check_value(a)?;
            check_value(b)
        }
        Value::GreatestPower(filter) => {
            check_variant("Value::GreatestPower")?;
            check_filter(filter)
        }
        Value::ChosenAmount => check_variant("Value::ChosenAmount"),
        Value::LinkedExiled(_) => check_variant("Value::LinkedExiled"),
        Value::CardsDrawnThisTurn(pref) => {
            check_variant("Value::CardsDrawnThisTurn")?;
            check_player_ref(pref)
        }
        Value::PlayerStat { stat: _, player } => {
            check_variant("Value::PlayerStat")?;
            check_player_ref(player)
        }
        Value::DieResult => check_variant("Value::DieResult"),
        Value::StoredDieSum => check_variant("Value::StoredDieSum"),
        Value::ColorPairs(filter) => {
            check_variant("Value::ColorPairs")?;
            check_filter(filter)
        }
        Value::ExcessDamage => check_variant("Value::ExcessDamage"),
        Value::CardsInHand => check_variant("Value::CardsInHand"),
        Value::StickerStat(_) => check_variant("Value::StickerStat"),
    }
}

fn check_obj_property(prop: &ObjProperty) -> Result<(), Unsupported> {
    match prop {
        ObjProperty::Power => check_variant("ObjProperty::Power"),
        ObjProperty::Toughness => check_variant("ObjProperty::Toughness"),
        ObjProperty::ManaValue => check_variant("ObjProperty::ManaValue"),
        ObjProperty::Controller => check_variant("ObjProperty::Controller"),
        ObjProperty::Owner => check_variant("ObjProperty::Owner"),
        ObjProperty::Colors => check_variant("ObjProperty::Colors"),
        ObjProperty::CardTypes => check_variant("ObjProperty::CardTypes"),
        ObjProperty::Subtypes => check_variant("ObjProperty::Subtypes"),
        ObjProperty::CounterCount(c) => {
            check_variant("ObjProperty::CounterCount")?;
            check_counter_kind(*c)
        }
        ObjProperty::XValue => check_variant("ObjProperty::XValue"),
        ObjProperty::BasePower => check_variant("ObjProperty::BasePower"),
        ObjProperty::BaseToughness => check_variant("ObjProperty::BaseToughness"),
    }
}

fn check_continuous_mod(m: &ContinuousModification) -> Result<(), Unsupported> {
    match m {
        ContinuousModification::Copy {
            values: _,
            exceptions,
        } => {
            check_variant("ContinuousModification::Copy")?;
            for exc in exceptions {
                check_continuous_mod(exc)?;
            }
        }
        ContinuousModification::CopyChosenObject => {
            check_variant("ContinuousModification::CopyChosenObject")?;
        }
        ContinuousModification::ChangeController(_) => {
            check_variant("ContinuousModification::ChangeController")?;
        }
        ContinuousModification::SpellsCastGainKeyword(_) => {
            check_variant("ContinuousModification::SpellsCastGainKeyword")?;
        }
        ContinuousModification::CastFromGraveyard { gains: _ } => {
            check_variant("ContinuousModification::CastFromGraveyard")?;
        }
        ContinuousModification::AddNameWord { .. } => {
            check_variant("ContinuousModification::AddNameWord")?;
        }
        ContinuousModification::SetName(_) => {
            check_variant("ContinuousModification::SetName")?;
        }
        ContinuousModification::AddAllCreatureNames => {
            check_variant("ContinuousModification::AddAllCreatureNames")?;
        }
        ContinuousModification::ReplaceRulesText(_) => {
            check_variant("ContinuousModification::ReplaceRulesText")?;
        }
        ContinuousModification::FullTextOfTopGraveyardCreature => {
            check_variant("ContinuousModification::FullTextOfTopGraveyardCreature")?;
        }
        ContinuousModification::TextChange { from: _, to: _ } => {
            check_variant("ContinuousModification::TextChange")?;
        }
        ContinuousModification::AddType(_) => {
            check_variant("ContinuousModification::AddType")?;
        }
        ContinuousModification::SetType(_) => {
            check_variant("ContinuousModification::SetType")?;
        }
        ContinuousModification::AddSubtype(_) => {
            check_variant("ContinuousModification::AddSubtype")?;
        }
        ContinuousModification::SetSubtype(_) => {
            check_variant("ContinuousModification::SetSubtype")?;
        }
        ContinuousModification::AddAllCreatureTypes => {
            check_variant("ContinuousModification::AddAllCreatureTypes")?;
        }
        ContinuousModification::AddColor(_) => {
            check_variant("ContinuousModification::AddColor")?;
        }
        ContinuousModification::SetColors(_) => {
            check_variant("ContinuousModification::SetColors")?;
        }
        ContinuousModification::ChooseColorBeforeGame => {
            check_variant("ContinuousModification::ChooseColorBeforeGame")?;
        }
        ContinuousModification::AddKeyword(kw) => {
            check_variant("ContinuousModification::AddKeyword")?;
            check_keyword(*kw)?;
        }
        ContinuousModification::RemoveKeyword(kw) => {
            check_variant("ContinuousModification::RemoveKeyword")?;
            check_keyword(*kw)?;
        }
        ContinuousModification::CantHaveKeyword(kw) => {
            check_variant("ContinuousModification::CantHaveKeyword")?;
            check_keyword(*kw)?;
        }
        ContinuousModification::CantHaveCounters(_) => {
            check_variant("ContinuousModification::CantHaveCounters")?;
        }
        ContinuousModification::CastableFromGraveyard => {
            check_variant("ContinuousModification::CastableFromGraveyard")?;
        }
        ContinuousModification::CantBeCopied => {
            check_variant("ContinuousModification::CantBeCopied")?;
        }
        ContinuousModification::CantBeCountered => {
            check_variant("ContinuousModification::CantBeCountered")?;
        }
        ContinuousModification::CantGainLife(_) => {
            check_variant("ContinuousModification::CantGainLife")?;
        }
        ContinuousModification::LoseTapActivatedAbilities => {
            check_variant("ContinuousModification::LoseTapActivatedAbilities")?;
        }
        ContinuousModification::SpendManaAsAnyColor => {
            check_variant("ContinuousModification::SpendManaAsAnyColor")?;
        }
        ContinuousModification::DoubleCountersYouPut(counter) => {
            check_variant("ContinuousModification::DoubleCountersYouPut")?;
            if let Some(counter) = counter {
                check_counter_kind(*counter)?;
            }
        }
        ContinuousModification::RevealFirstDraw => {
            check_variant("ContinuousModification::RevealFirstDraw")?;
        }
        ContinuousModification::CantDraw(_) => {
            check_variant("ContinuousModification::CantDraw")?;
        }
        ContinuousModification::CantDrawMoreThanOne(_) => {
            check_variant("ContinuousModification::CantDrawMoreThanOne")?;
        }
        ContinuousModification::CantLoseLife(_) => {
            check_variant("ContinuousModification::CantLoseLife")?;
        }
        ContinuousModification::PlayerKeyword(kw) => {
            check_variant("ContinuousModification::PlayerKeyword")?;
            check_keyword(*kw)?;
        }
        ContinuousModification::AddAbility(ab) => {
            check_variant("ContinuousModification::AddAbility")?;
            check_ability(ab)?;
        }
        ContinuousModification::HasStickerAbilities => {
            check_variant("ContinuousModification::HasStickerAbilities")?;
        }
        ContinuousModification::LoseAllAbilities => {
            check_variant("ContinuousModification::LoseAllAbilities")?;
        }
        ContinuousModification::SetPtCda { power, toughness } => {
            check_variant("ContinuousModification::SetPtCda")?;
            check_value(power)?;
            check_value(toughness)?;
        }
        ContinuousModification::SetPt { power, toughness } => {
            check_variant("ContinuousModification::SetPt")?;
            check_value(power)?;
            check_value(toughness)?;
        }
        ContinuousModification::ModifyPt { .. } => {
            check_variant("ContinuousModification::ModifyPt")?;
        }
        ContinuousModification::ModifyPtValue { power, toughness } => {
            check_variant("ContinuousModification::ModifyPtValue")?;
            check_value(power)?;
            check_value(toughness)?;
        }
        ContinuousModification::SwitchPt => {
            check_variant("ContinuousModification::SwitchPt")?;
        }
        ContinuousModification::CantAttack => {
            check_variant("ContinuousModification::CantAttack")?;
        }
        ContinuousModification::CantAttackAlone => {
            check_variant("ContinuousModification::CantAttackAlone")?;
        }
        ContinuousModification::CantAttackPlayer(p) => {
            check_variant("ContinuousModification::CantAttackPlayer")?;
            check_player_ref(p)?;
        }
        ContinuousModification::CantBlock => {
            check_variant("ContinuousModification::CantBlock")?;
        }
        ContinuousModification::DoesntUntap => {
            check_variant("ContinuousModification::DoesntUntap")?;
        }
        ContinuousModification::RevealTopOfLibrary => {
            check_variant("ContinuousModification::RevealTopOfLibrary")?;
        }
        ContinuousModification::MayCastFromLibraryTop => {
            check_variant("ContinuousModification::MayCastFromLibraryTop")?;
        }
        ContinuousModification::BlockTax { .. } => {
            check_variant("ContinuousModification::BlockTax")?;
        }
        ContinuousModification::BlocksEachCombatIfAble => {
            check_variant("ContinuousModification::BlocksEachCombatIfAble")?;
        }
        ContinuousModification::AttackTax { .. } => {
            check_variant("ContinuousModification::AttackTax")?;
        }
        ContinuousModification::AdditionalLandPlays(_) => {
            check_variant("ContinuousModification::AdditionalLandPlays")?;
        }
        ContinuousModification::CantBeBlocked => {
            check_variant("ContinuousModification::CantBeBlocked")?;
        }
        ContinuousModification::AttacksEachCombatIfAble => {
            check_variant("ContinuousModification::AttacksEachCombatIfAble")?;
        }
        ContinuousModification::CostReduction(_) => {
            check_variant("ContinuousModification::CostReduction")?;
        }
        ContinuousModification::CostIncrease(_) => {
            check_variant("ContinuousModification::CostIncrease")?;
        }
        ContinuousModification::CostReductionGeneric(_) => {
            check_variant("ContinuousModification::CostReductionGeneric")?;
        }
        ContinuousModification::CounterLimit { counter, max: _ } => {
            check_variant("ContinuousModification::CounterLimit")?;
            check_counter_kind(*counter)?;
        }
        ContinuousModification::EntersWithCounters { .. } => {
            check_variant("ContinuousModification::EntersWithCounters")?;
        }
        ContinuousModification::LinkedTrigger { .. } => {
            check_variant("ContinuousModification::LinkedTrigger")?;
        }
        ContinuousModification::IfCopyHasType { modifications, .. } => {
            check_variant("ContinuousModification::IfCopyHasType")?;
            for m in modifications {
                check_continuous_mod(m)?;
            }
        }
        ContinuousModification::CantBeBlockedByMoreThanOne => {
            check_variant("ContinuousModification::CantBeBlockedByMoreThanOne")?;
        }
        ContinuousModification::CantCastSpells(_) => {
            check_variant("ContinuousModification::CantCastSpells")?;
        }
        ContinuousModification::CastAsThoughFlash => {
            check_variant("ContinuousModification::CastAsThoughFlash")?;
        }
        ContinuousModification::CastOnlyDuring(_) => {
            check_variant("ContinuousModification::CastOnlyDuring")?;
        }
        ContinuousModification::CantActivateAbilities { .. } => {
            check_variant("ContinuousModification::CantActivateAbilities")?;
        }
        ContinuousModification::CastFromFaceDownExile => {
            check_variant("ContinuousModification::CastFromFaceDownExile")?;
        }
        ContinuousModification::DelayedWhenCastFromFaceDownExile(_) => {
            check_variant("ContinuousModification::DelayedWhenCastFromFaceDownExile")?;
        }
        ContinuousModification::TriggersAdditionalTime { .. } => {
            check_variant("ContinuousModification::TriggersAdditionalTime")?;
        }
        ContinuousModification::ActivationCostChange { .. } => {
            check_variant("ContinuousModification::ActivationCostChange")?;
        }
        ContinuousModification::LoyaltyCostChange { .. } => {
            check_variant("ContinuousModification::LoyaltyCostChange")?;
        }
        ContinuousModification::CantEnterBattlefield => {
            check_variant("ContinuousModification::CantEnterBattlefield")?;
        }
        ContinuousModification::SpendManaAsAnyType => {
            check_variant("ContinuousModification::SpendManaAsAnyType")?;
        }
    }
    Ok(())
}

fn check_replacement_effect(repl: &ReplacementEffect) -> Result<(), Unsupported> {
    check_replacement_kind(&repl.kind)?;
    if let Some(cond) = &repl.condition {
        check_condition(cond)?;
    }
    Ok(())
}

fn check_replacement_kind(kind: &ReplacementKind) -> Result<(), Unsupported> {
    match kind {
        ReplacementKind::EntersTapped { filter } => {
            check_variant("ReplacementKind::EntersTapped")?;
            if let Some(f) = filter {
                check_filter(f)?;
            }
        }
        ReplacementKind::EntersWithCounters {
            filter,
            counter,
            count,
        } => {
            check_variant("ReplacementKind::EntersWithCounters")?;
            if let Some(f) = filter {
                check_filter(f)?;
            }
            check_counter_kind(*counter)?;
            check_value(count)?;
        }
        ReplacementKind::EntersUnderControl { filter, .. } => {
            check_variant("ReplacementKind::EntersUnderControl")?;
            if let Some(f) = filter {
                check_filter(f)?;
            }
        }
        ReplacementKind::AsTurnedFaceUp { counter, count } => {
            check_variant("ReplacementKind::AsTurnedFaceUp")?;
            check_counter_kind(*counter)?;
            check_value(count)?;
        }
        ReplacementKind::AsTurnedFaceUpAttach { filter, .. } => {
            check_variant("ReplacementKind::AsTurnedFaceUpAttach")?;
            if let Some(f) = filter {
                check_filter(f)?;
            }
        }
        ReplacementKind::AsEntersChoose { choice } => {
            check_variant("ReplacementKind::AsEntersChoose")?;
            check_as_enters_choice(choice)?;
        }
        ReplacementKind::EntersAsCopy { filter, exceptions } => {
            check_variant("ReplacementKind::EntersAsCopy")?;
            if let Some(f) = filter {
                check_filter(f)?;
            }
            for exc in exceptions {
                check_continuous_mod(exc)?;
            }
        }
        ReplacementKind::ZoneChange {
            filter,
            from: _,
            to: _,
            replacement_to: _,
            delayed: _,
        } => {
            check_variant("ReplacementKind::ZoneChange")?;
            if let Some(f) = filter {
                check_filter(f)?;
            }
        }
        ReplacementKind::Draw {
            player,
            step,
            action,
        } => {
            check_variant("ReplacementKind::Draw")?;
            check_player_filter(player)?;
            if let Some(st) = step {
                check_step_pattern(*st)?;
            }
            check_draw_replacement_action(*action)?;
        }
        ReplacementKind::Damage {
            source_filter,
            target_filter,
            is_combat: _,
            modification,
        } => {
            check_variant("ReplacementKind::Damage")?;
            if let Some(f) = source_filter {
                check_filter(f)?;
            }
            if let Some(tf) = target_filter {
                check_damage_target_filter(tf)?;
            }
            check_damage_modification(modification)?;
        }
        ReplacementKind::DamageCantBePrevented => {
            check_variant("ReplacementKind::DamageCantBePrevented")?;
        }
        ReplacementKind::TokenCreation {
            player,
            multiplier: _,
        } => {
            check_variant("ReplacementKind::TokenCreation")?;
            check_player_filter(player)?;
        }
        ReplacementKind::SkipPart { player, then, .. } => {
            check_variant("ReplacementKind::SkipPart")?;
            check_player_filter(player)?;
            then.iter().try_for_each(check_effect)?;
        }
        ReplacementKind::PayLifeExileTop { player } => {
            check_variant("ReplacementKind::PayLifeExileTop")?;
            check_player_filter(player)?;
        }
        ReplacementKind::CantHappen { player, .. } => {
            check_variant("ReplacementKind::CantHappen")?;
            check_player_filter(player)?;
        }
        ReplacementKind::Counters { player, .. } => {
            check_variant("ReplacementKind::Counters")?;
            check_player_filter(player)?;
        }
        ReplacementKind::LifeGain {
            player,
            modification,
        } => {
            check_variant("ReplacementKind::LifeGain")?;
            check_player_filter(player)?;
            check_lifegain_modification(modification)?;
        }
        ReplacementKind::RadiationGain => {
            check_variant("ReplacementKind::RadiationGain")?;
        }
        ReplacementKind::CoinFlip { player, .. } => {
            check_variant("ReplacementKind::CoinFlip")?;
            check_player_filter(player)?;
        }
        ReplacementKind::DieRoll { player, cost, .. } => {
            check_variant("ReplacementKind::DieRoll")?;
            check_player_filter(player)?;
            for c in cost {
                check_cost(c)?;
            }
        }
        ReplacementKind::ManaProduction {
            player,
            filter,
            multiplier: _,
        } => {
            check_variant("ReplacementKind::ManaProduction")?;
            check_player_filter(player)?;
            if let Some(f) = filter {
                check_filter(f)?;
            }
        }
    }
    Ok(())
}

fn check_as_enters_choice(choice: &AsEntersChoice) -> Result<(), Unsupported> {
    let name = match choice {
        AsEntersChoice::Color => "AsEntersChoice::Color",
        AsEntersChoice::Opponent => "AsEntersChoice::Opponent",
        AsEntersChoice::CardType => "AsEntersChoice::CardType",
        AsEntersChoice::CreatureType => "AsEntersChoice::CreatureType",
        AsEntersChoice::CardName { filter } => {
            if let Some(f) = filter {
                check_filter(f)?;
                if !crate::catalog::oracle_filter_supported(f) {
                    return Err(Unsupported::new("AsEntersChoice::CardName filter"));
                }
            }
            "AsEntersChoice::CardName"
        }
        AsEntersChoice::CharacteristicOptions { .. } => "AsEntersChoice::CharacteristicOptions",
        AsEntersChoice::Words { .. } => "AsEntersChoice::Words",
        AsEntersChoice::MayPayLife { .. } => "AsEntersChoice::MayPayLife",
        AsEntersChoice::PayAnyLife => "AsEntersChoice::PayAnyLife",
        AsEntersChoice::ExileFromGraveyard { filter } => {
            check_filter(filter)?;
            "AsEntersChoice::ExileFromGraveyard"
        }
        AsEntersChoice::Permanent { filter } => {
            check_filter(filter)?;
            "AsEntersChoice::Permanent"
        }
    };
    check_variant(name)
}

fn check_draw_replacement_action(action: DrawReplacementAction) -> Result<(), Unsupported> {
    let name = match action {
        DrawReplacementAction::Skip => "DrawReplacementAction::Skip",
        DrawReplacementAction::ExileTopCard => "DrawReplacementAction::ExileTopCard",
        DrawReplacementAction::OneMoreCard => "DrawReplacementAction::OneMoreCard",
    };
    check_variant(name)
}

fn check_damage_modification(m: &DamageModification) -> Result<(), Unsupported> {
    match m {
        DamageModification::Double => check_variant("DamageModification::Double"),
        DamageModification::PreventAll => check_variant("DamageModification::PreventAll"),
        DamageModification::PreventAllThenGainLife => {
            check_variant("DamageModification::PreventAllThenGainLife")
        }
        DamageModification::RedirectToSource => {
            check_variant("DamageModification::RedirectToSource")
        }
        DamageModification::PreventNext(v) => {
            check_variant("DamageModification::PreventNext")?;
            check_value(v)
        }
        DamageModification::Add(v) => {
            check_variant("DamageModification::Add")?;
            check_value(v)
        }
        DamageModification::Reduce(v) => {
            check_variant("DamageModification::Reduce")?;
            check_value(v)
        }
    }
}

fn check_lifegain_modification(m: &LifeGainModification) -> Result<(), Unsupported> {
    match m {
        LifeGainModification::Add(v) => {
            check_variant("LifeGainModification::Add")?;
            check_value(v)
        }
        LifeGainModification::Double => check_variant("LifeGainModification::Double"),
        LifeGainModification::DrawThatMany => check_variant("LifeGainModification::DrawThatMany"),
    }
}

fn check_filter(filter: &Filter) -> Result<(), Unsupported> {
    match filter {
        Filter::SelfRef => check_variant("Filter::SelfRef"),
        Filter::TriggeredAbility => check_variant("Filter::TriggeredAbility"),
        Filter::ActivatedAbility => check_variant("Filter::ActivatedAbility"),
        Filter::AttachedToSelf => check_variant("Filter::AttachedToSelf"),
        Filter::HasType(_) => check_variant("Filter::HasType"),
        Filter::HasSupertype(_) => check_variant("Filter::HasSupertype"),
        Filter::HasSubtype(_) => check_variant("Filter::HasSubtype"),
        Filter::SubtypeBatch(batch) => {
            check_variant("Filter::SubtypeBatch")?;
            check_subtype_batch(*batch)
        }
        Filter::Controller(ctrl) => {
            check_variant("Filter::Controller")?;
            check_target_controller(*ctrl)
        }
        Filter::Owner(ctrl) => {
            check_variant("Filter::Owner")?;
            check_target_controller(*ctrl)
        }
        Filter::ControlledByPlayer(_) => check_variant("Filter::ControlledByPlayer"),
        Filter::ControlledBy(player) => {
            check_variant("Filter::ControlledBy")?;
            check_player_ref(player)
        }
        Filter::OwnedByPlayer(_) => check_variant("Filter::OwnedByPlayer"),
        Filter::Token => check_variant("Filter::Token"),
        Filter::Commander => check_variant("Filter::Commander"),
        Filter::Color(_) => check_variant("Filter::Color"),
        Filter::Tapped => check_variant("Filter::Tapped"),
        Filter::Attacking => check_variant("Filter::Attacking"),
        Filter::DealtDamageThisTurn => check_variant("Filter::DealtDamageThisTurn"),
        Filter::ChosenColor => check_variant("Filter::ChosenColor"),
        Filter::ChosenName => check_variant("Filter::ChosenName"),
        Filter::ChosenType => check_variant("Filter::ChosenType"),
        Filter::CreatedWithSource => check_variant("Filter::CreatedWithSource"),
        Filter::Modified => check_variant("Filter::Modified"),
        Filter::Historic => check_variant("Filter::Historic"),
        Filter::FaceDown => check_variant("Filter::FaceDown"),
        Filter::HasAdventure => check_variant("Filter::HasAdventure"),
        Filter::HasOmen => check_variant("Filter::HasOmen"),
        Filter::HasPrepareSpell => check_variant("Filter::HasPrepareSpell"),
        Filter::Worthy => check_variant("Filter::Worthy"),
        Filter::ActivatedThisTurn => check_variant("Filter::ActivatedThisTurn"),
        Filter::Stickered => check_variant("Filter::Stickered"),
        Filter::PropertyCompare {
            prop,
            cmp: _,
            value,
        } => {
            check_variant("Filter::PropertyCompare")?;
            check_obj_property(prop)?;
            check_value(value)
        }
        Filter::And(filters) => {
            check_variant("Filter::And")?;
            for f in filters {
                check_filter(f)?;
            }
            Ok(())
        }
        Filter::Or(filters) => {
            check_variant("Filter::Or")?;
            for f in filters {
                check_filter(f)?;
            }
            Ok(())
        }
        Filter::Targets(inner) | Filter::TargetsOnly(inner) => {
            check_variant("Filter::Targets")?;
            check_filter(inner)
        }
        Filter::TargetCount(_) => check_variant("Filter::TargetCount"),
        Filter::SameNameAsSelf => check_variant("Filter::SameNameAsSelf"),
        Filter::DifferentNameThanSelf => check_variant("Filter::DifferentNameThanSelf"),
        Filter::Not(inner) => {
            check_variant("Filter::Not")?;
            check_filter(inner)
        }
        Filter::SpellCast(inner) => {
            check_variant("Filter::SpellCast")?;
            check_filter(inner)
        }
    }
}

fn check_subtype_batch(batch: SubtypeBatchKind) -> Result<(), Unsupported> {
    let name = match batch {
        SubtypeBatchKind::Outlaw => "SubtypeBatchKind::Outlaw",
    };
    check_variant(name)
}

fn check_target_controller(ctrl: TargetController) -> Result<(), Unsupported> {
    let name = match ctrl {
        TargetController::You => "TargetController::You",
        TargetController::Opponent => "TargetController::Opponent",
    };
    check_variant(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_casts_adventure_cards_from_exile() {
        use mtg_ir::CardLayout;
        assert_eq!(table_lack(CardLayout::Adventure), None);
        assert_eq!(table_lack(CardLayout::Normal), None);
        assert_eq!(table_lack(CardLayout::Transform), None);
        assert_eq!(
            TableLack::CastFromExile.message(),
            "Casting from exile is not available in the table yet"
        );
    }

    fn assert_classified(name: &'static str, engine_implemented: bool) {
        let in_unsupported = UNSUPPORTED_IR_VARIANTS.contains(&name);
        if engine_implemented {
            assert!(
                !in_unsupported,
                "Variant {name} is implemented by the engine but also listed in UNSUPPORTED_IR_VARIANTS"
            );
        } else {
            assert!(
                in_unsupported,
                "Variant {name} is NOT implemented by the engine and must be listed in UNSUPPORTED_IR_VARIANTS"
            );
        }
    }

    fn assert_all_classified(variants: Vec<(&'static str, bool)>) {
        for (name, implemented) in variants {
            assert_classified(name, implemented);
        }
    }

    fn cost_variants() -> Vec<(&'static str, bool)> {
        let dummy_mana = mtg_ir::mana::ManaCost::default();
        let dummy_val = Value::Fixed(mtg_ir::Qty::ZERO);
        let dummy_filter = Filter::SelfRef;
        let costs = [
            (Cost::Mana(dummy_mana.clone()), true),
            (Cost::Tap, true),
            (Cost::SacrificeSelf, true),
            (Cost::SacrificeGranter, true),
            (Cost::ExileSelfFromGraveyard, true),
            (
                Cost::Sacrifice {
                    filter: dummy_filter.clone(),
                    count: dummy_val.clone(),
                },
                true,
            ),
            (Cost::PayLife(dummy_val.clone()), true),
            (Cost::Loyalty(1), true),
            (Cost::Crew(1), true),
            (Cost::DiscardCard(dummy_val.clone()), true),
            (Cost::Kicker(dummy_mana.clone()), true),
            (Cost::Flashback(dummy_mana.clone()), true),
            (Cost::Morph(dummy_mana.clone()), true),
            (Cost::Megamorph(dummy_mana.clone()), true),
            (Cost::Disguise(dummy_mana.clone()), true),
            (Cost::Station, true),
            (Cost::Mutate(dummy_mana), true),
            (Cost::Untap, true),
            (
                Cost::PayPlayerCounters {
                    kind: mtg_ir::obj_ref::CounterKind::Energy,
                    count: dummy_val.clone(),
                },
                true,
            ),
            (Cost::ManaCostOf(mtg_ir::obj_ref::ObjRef::Source), true),
            (
                Cost::MayExileFromGraveyard {
                    filter: dummy_filter.clone(),
                    max: Some(1),
                },
                true,
            ),
        ];
        costs
            .iter()
            .map(|(c, implemented)| {
                let name = match c {
                    Cost::Mana(_) => "Cost::Mana",
                    Cost::Tap => "Cost::Tap",
                    Cost::SacrificeSelf => "Cost::SacrificeSelf",
                    Cost::SacrificeGranter => "Cost::SacrificeGranter",
                    Cost::ExileSelfFromGraveyard => "Cost::ExileSelfFromGraveyard",
                    Cost::MayExileFromGraveyard { .. } => "Cost::MayExileFromGraveyard",
                    Cost::Sacrifice { .. } => "Cost::Sacrifice",
                    Cost::PayLife(_) => "Cost::PayLife",
                    Cost::Loyalty(_) => "Cost::Loyalty",
                    Cost::Crew(_) => "Cost::Crew",
                    Cost::DiscardCard(_) => "Cost::DiscardCard",
                    Cost::Kicker(_) => "Cost::Kicker",
                    Cost::Flashback(_) => "Cost::Flashback",
                    Cost::Morph(_) => "Cost::Morph",
                    Cost::Megamorph(_) => "Cost::Megamorph",
                    Cost::Disguise(_) => "Cost::Disguise",
                    Cost::Station => "Cost::Station",
                    Cost::Mutate(_) => "Cost::Mutate",
                    Cost::Untap => "Cost::Untap",
                    Cost::PayPlayerCounters { .. } => "Cost::PayPlayerCounters",
                    Cost::ManaCostOf(_) => "Cost::ManaCostOf",
                };
                (name, *implemented)
            })
            .collect()
    }

    fn trigger_variants() -> Vec<(&'static str, bool)> {
        let dummy_filter = Filter::SelfRef;
        let triggers = [
            (
                Trigger::Event {
                    event: EventPattern::Dies {
                        filter: dummy_filter.clone(),
                    },
                    one_or_more: false,
                },
                true,
            ),
            (
                Trigger::Phase {
                    step: StepPattern::BeginningOfUpkeep,
                    whose: PlayerFilter::You,
                },
                true,
            ),
            (Trigger::State(Condition::YourTurn), false),
            (Trigger::VenturedIntoRoom, true),
        ];
        triggers
            .iter()
            .map(|(t, implemented)| {
                let name = match t {
                    Trigger::Event { .. } => "Trigger::Event",
                    Trigger::Phase { .. } => "Trigger::Phase",
                    Trigger::State(_) => "Trigger::State",
                    Trigger::VenturedIntoRoom => "Trigger::VenturedIntoRoom",
                };
                (name, *implemented)
            })
            .collect()
    }

    fn event_pattern_variants() -> Vec<(&'static str, bool)> {
        let dummy_filter = Filter::SelfRef;
        let patterns = [
            (
                EventPattern::ZoneChange {
                    filter: dummy_filter.clone(),
                    from: None,
                    to: None,
                },
                true,
            ),
            (
                EventPattern::Dies {
                    filter: dummy_filter.clone(),
                },
                true,
            ),
            (
                EventPattern::SpellCast {
                    filter: dummy_filter.clone(),
                    caster: PlayerFilter::You,
                    order: None,
                    from_zone: None,
                },
                true,
            ),
            (
                EventPattern::SpellCopied {
                    filter: dummy_filter.clone(),
                },
                true,
            ),
            (
                EventPattern::AbilityActivated {
                    filter: dummy_filter.clone(),
                    not_mana: false,
                },
                true,
            ),
            (
                EventPattern::Attacks {
                    filter: dummy_filter.clone(),
                    alone: false,
                },
                true,
            ),
            (
                EventPattern::AttacksTarget {
                    attacker: dummy_filter.clone(),
                    target: AttackTargetFilter::Any,
                },
                true,
            ),
            (
                EventPattern::Blocks {
                    blocker: dummy_filter.clone(),
                    attacker: None,
                },
                true,
            ),
            (
                EventPattern::BecomesBlocked {
                    attacker: dummy_filter.clone(),
                    blocker: None,
                    count: None,
                },
                true,
            ),
            (
                EventPattern::DealsDamage {
                    source: dummy_filter.clone(),
                    target: DamageTargetFilter::Any,
                    combat_only: false,
                },
                true,
            ),
            (
                EventPattern::DealtDamage {
                    target: dummy_filter.clone(),
                    combat_only: false,
                    excess_only: false,
                },
                true,
            ),
            (
                EventPattern::LifeGained {
                    player: PlayerFilter::You,
                },
                true,
            ),
            (
                EventPattern::LifeLost {
                    player: PlayerFilter::You,
                },
                true,
            ),
            (
                EventPattern::DrawCard {
                    player: PlayerFilter::You,
                    order: None,
                },
                true,
            ),
            (
                EventPattern::Discards {
                    player: PlayerFilter::You,
                },
                true,
            ),
            (
                EventPattern::BecomesTapped {
                    filter: dummy_filter.clone(),
                },
                true,
            ),
            (
                EventPattern::BecomesUntapped {
                    filter: dummy_filter.clone(),
                },
                true,
            ),
            (
                EventPattern::CounterAdded {
                    filter: dummy_filter.clone(),
                    counter: Some(CounterKind::P1P1),
                    nth: None,
                },
                true,
            ),
            (
                EventPattern::CounterRemoved {
                    filter: dummy_filter.clone(),
                    counter: Some(CounterKind::P1P1),
                },
                true,
            ),
            (
                EventPattern::TokenCreated {
                    filter: dummy_filter.clone(),
                    player: PlayerFilter::You,
                },
                true,
            ),
            (
                EventPattern::Sacrificed {
                    filter: dummy_filter.clone(),
                },
                true,
            ),
            (
                EventPattern::LandPlayed {
                    player: PlayerFilter::You,
                },
                true,
            ),
            (
                EventPattern::BecomesTarget {
                    target: dummy_filter.clone(),
                    targeter: None,
                },
                true,
            ),
            (
                EventPattern::AttackDeclared {
                    attacker: PlayerFilter::You,
                    defender: None,
                },
                true,
            ),
            (
                EventPattern::Unblocked {
                    attacker: dummy_filter.clone(),
                },
                true,
            ),
            (
                EventPattern::CounterSpell {
                    target: dummy_filter.clone(),
                },
                true,
            ),
            (
                EventPattern::SearchesLibrary {
                    player: PlayerFilter::You,
                },
                true,
            ),
            (
                EventPattern::Shuffles {
                    player: PlayerFilter::You,
                },
                true,
            ),
            (
                EventPattern::LosesGame {
                    player: PlayerFilter::You,
                },
                true,
            ),
            (
                EventPattern::Transforms {
                    filter: dummy_filter.clone(),
                },
                true,
            ),
            (
                EventPattern::TurnedFaceUp {
                    filter: dummy_filter.clone(),
                },
                true,
            ),
            (EventPattern::UnlocksDoor { fully: false }, true),
            (
                EventPattern::Mutates {
                    filter: dummy_filter.clone(),
                },
                true,
            ),
            (EventPattern::ClassLevelUp { level: None }, true),
            (
                EventPattern::Attached {
                    attachment: dummy_filter.clone(),
                    target: None,
                },
                true,
            ),
            (
                EventPattern::Unattached {
                    attachment: dummy_filter.clone(),
                },
                true,
            ),
            (
                EventPattern::ControlLost {
                    filter: dummy_filter.clone(),
                },
                true,
            ),
            (EventPattern::SpellResolved, true),
            (
                EventPattern::SagaChapter {
                    saga: dummy_filter.clone(),
                    chapter: None,
                },
                true,
            ),
            (
                EventPattern::BattleDefeated {
                    filter: dummy_filter.clone(),
                },
                true,
            ),
            (
                EventPattern::Scry {
                    player: PlayerFilter::You,
                },
                true,
            ),
            (
                EventPattern::TakeInitiative {
                    player: PlayerFilter::You,
                },
                true,
            ),
            (
                EventPattern::Surveil {
                    player: PlayerFilter::You,
                },
                true,
            ),
            (
                EventPattern::Explore {
                    filter: dummy_filter.clone(),
                },
                true,
            ),
            (
                EventPattern::Cycle {
                    player: PlayerFilter::You,
                    filter: dummy_filter.clone(),
                },
                true,
            ),
            (
                EventPattern::Crew {
                    vehicle: dummy_filter.clone(),
                },
                true,
            ),
            (
                EventPattern::Equip {
                    equipment: dummy_filter.clone(),
                },
                true,
            ),
            (
                EventPattern::Fight {
                    filter: dummy_filter.clone(),
                },
                true,
            ),
            (
                EventPattern::Proliferate {
                    player: PlayerFilter::You,
                },
                true,
            ),
            (
                EventPattern::TappedForMana {
                    filter: dummy_filter.clone(),
                    player: PlayerFilter::Any,
                },
                true,
            ),
            (EventPattern::AnyOf(vec![]), true),
            (
                EventPattern::CardRevealed {
                    filter: dummy_filter.clone(),
                    player: PlayerFilter::You,
                },
                true,
            ),
        ];
        patterns
            .iter()
            .map(|(p, implemented)| {
                let name = match p {
                    EventPattern::ZoneChange { .. } => "EventPattern::ZoneChange",
                    EventPattern::Dies { .. } => "EventPattern::Dies",
                    EventPattern::SpellCast { .. } => "EventPattern::SpellCast",
                    EventPattern::SpellCopied { .. } => "EventPattern::SpellCopied",
                    EventPattern::AbilityActivated { .. } => "EventPattern::AbilityActivated",
                    EventPattern::Attacks { .. } => "EventPattern::Attacks",
                    EventPattern::AttacksTarget { .. } => "EventPattern::AttacksTarget",
                    EventPattern::Blocks { .. } => "EventPattern::Blocks",
                    EventPattern::BecomesBlocked { .. } => "EventPattern::BecomesBlocked",
                    EventPattern::DealsDamage { .. } => "EventPattern::DealsDamage",
                    EventPattern::DealtDamage { .. } => "EventPattern::DealtDamage",
                    EventPattern::DamagePrevented { .. } => "EventPattern::DamagePrevented",
                    EventPattern::LifeGained { .. } => "EventPattern::LifeGained",
                    EventPattern::TappedForMana { .. } => "EventPattern::TappedForMana",
                    EventPattern::LifeLost { .. } => "EventPattern::LifeLost",
                    EventPattern::DrawCard { .. } => "EventPattern::DrawCard",
                    EventPattern::Discards { .. } => "EventPattern::Discards",
                    EventPattern::BecomesTapped { .. } => "EventPattern::BecomesTapped",
                    EventPattern::BecomesUntapped { .. } => "EventPattern::BecomesUntapped",
                    EventPattern::CounterAdded { .. } => "EventPattern::CounterAdded",
                    EventPattern::CounterRemoved { .. } => "EventPattern::CounterRemoved",
                    EventPattern::TokenCreated { .. } => "EventPattern::TokenCreated",
                    EventPattern::Sacrificed { .. } => "EventPattern::Sacrificed",
                    EventPattern::LandPlayed { .. } => "EventPattern::LandPlayed",
                    EventPattern::BecomesTarget { .. } => "EventPattern::BecomesTarget",
                    EventPattern::AttackDeclared { .. } => "EventPattern::AttackDeclared",
                    EventPattern::Unblocked { .. } => "EventPattern::Unblocked",
                    EventPattern::CounterSpell { .. } => "EventPattern::CounterSpell",
                    EventPattern::SearchesLibrary { .. } => "EventPattern::SearchesLibrary",
                    EventPattern::Shuffles { .. } => "EventPattern::Shuffles",
                    EventPattern::LosesGame { .. } => "EventPattern::LosesGame",
                    EventPattern::Transforms { .. } => "EventPattern::Transforms",
                    EventPattern::TurnedFaceUp { .. } => "EventPattern::TurnedFaceUp",
                    EventPattern::UnlocksDoor { .. } => "EventPattern::UnlocksDoor",
                    EventPattern::Mutates { .. } => "EventPattern::Mutates",
                    EventPattern::ClassLevelUp { .. } => "EventPattern::ClassLevelUp",
                    EventPattern::Attached { .. } => "EventPattern::Attached",
                    EventPattern::Unattached { .. } => "EventPattern::Unattached",
                    EventPattern::ControlLost { .. } => "EventPattern::ControlLost",
                    EventPattern::SpellResolved => "EventPattern::SpellResolved",
                    EventPattern::SagaChapter { .. } => "EventPattern::SagaChapter",
                    EventPattern::BattleDefeated { .. } => "EventPattern::BattleDefeated",
                    EventPattern::Scry { .. } => "EventPattern::Scry",
                    EventPattern::TakeInitiative { .. } => "EventPattern::TakeInitiative",
                    EventPattern::Surveil { .. } => "EventPattern::Surveil",
                    EventPattern::Explore { .. } => "EventPattern::Explore",
                    EventPattern::Cycle { .. } => "EventPattern::Cycle",
                    EventPattern::Crew { .. } => "EventPattern::Crew",
                    EventPattern::Equip { .. } => "EventPattern::Equip",
                    EventPattern::Fight { .. } => "EventPattern::Fight",
                    EventPattern::Proliferate { .. } => "EventPattern::Proliferate",
                    EventPattern::AnyOf(_) => "EventPattern::AnyOf",
                    EventPattern::CommitsCrime { .. } => "EventPattern::CommitsCrime",
                    EventPattern::Expends { .. } => "EventPattern::Expends",
                    EventPattern::FacesDilemma { .. } => "EventPattern::FacesDilemma",
                    EventPattern::RollsToVisit { .. } => "EventPattern::RollsToVisit",
                    EventPattern::FlipsCoin { .. } => "EventPattern::FlipsCoin",
                    EventPattern::WinsCoinFlip { .. } => "EventPattern::WinsCoinFlip",
                    EventPattern::LosesCoinFlip { .. } => "EventPattern::LosesCoinFlip",
                    EventPattern::RollsDie { .. } => "EventPattern::RollsDie",
                    EventPattern::CardRevealed { .. } => "EventPattern::CardRevealed",
                };
                (name, *implemented)
            })
            .collect()
    }

    fn attack_target_variants() -> Vec<(&'static str, bool)> {
        let at_targets = [
            (AttackTargetFilter::Any, true),
            (AttackTargetFilter::Player(PlayerFilter::You), true),
            (AttackTargetFilter::Planeswalker, false),
            (AttackTargetFilter::Battle, false),
        ];
        at_targets
            .iter()
            .map(|(at, implemented)| {
                let name = match at {
                    AttackTargetFilter::Any => "AttackTargetFilter::Any",
                    AttackTargetFilter::Player(_) => "AttackTargetFilter::Player",
                    AttackTargetFilter::Planeswalker => "AttackTargetFilter::Planeswalker",
                    AttackTargetFilter::Battle => "AttackTargetFilter::Battle",
                };
                (name, *implemented)
            })
            .collect()
    }

    fn damage_target_variants() -> Vec<(&'static str, bool)> {
        let dummy_filter = Filter::SelfRef;
        let dt_targets = [
            (DamageTargetFilter::Any, true),
            (DamageTargetFilter::Player(PlayerFilter::You), true),
            (DamageTargetFilter::PlayerOrPlaneswalker, true),
            (
                DamageTargetFilter::Creature(Some(dummy_filter.clone())),
                true,
            ),
            (DamageTargetFilter::Planeswalker, false),
            (DamageTargetFilter::Battle, false),
        ];
        dt_targets
            .iter()
            .map(|(dt, implemented)| {
                let name = match dt {
                    DamageTargetFilter::Any => "DamageTargetFilter::Any",
                    DamageTargetFilter::Player(_) => "DamageTargetFilter::Player",
                    DamageTargetFilter::PlayerOrPlaneswalker => {
                        "DamageTargetFilter::PlayerOrPlaneswalker"
                    }
                    DamageTargetFilter::Creature(_) => "DamageTargetFilter::Creature",
                    DamageTargetFilter::Planeswalker => "DamageTargetFilter::Planeswalker",
                    DamageTargetFilter::Battle => "DamageTargetFilter::Battle",
                };
                (name, *implemented)
            })
            .collect()
    }

    fn player_filter_variants() -> Vec<(&'static str, bool)> {
        let p_filters = [
            (PlayerFilter::You, true),
            (PlayerFilter::Opponent, true),
            (PlayerFilter::Any, true),
            (PlayerFilter::Defending, true),
            (PlayerFilter::Triggering, true),
            (PlayerFilter::ControllerOf(ObjRef::Source), false),
        ];
        p_filters
            .iter()
            .map(|(pf, implemented)| {
                let name = match pf {
                    PlayerFilter::You => "PlayerFilter::You",
                    PlayerFilter::Opponent => "PlayerFilter::Opponent",
                    PlayerFilter::Any => "PlayerFilter::Any",
                    PlayerFilter::Defending => "PlayerFilter::Defending",
                    PlayerFilter::Triggering => "PlayerFilter::Triggering",
                    PlayerFilter::ControllerOf(_) => "PlayerFilter::ControllerOf",
                };
                (name, *implemented)
            })
            .collect()
    }

    fn property_variants() -> Vec<(&'static str, bool)> {
        let props = [
            (ObjProperty::Power, true),
            (ObjProperty::Toughness, true),
            (ObjProperty::ManaValue, true),
            (ObjProperty::Controller, false),
            (ObjProperty::Owner, false),
            (ObjProperty::Colors, false),
            (ObjProperty::CardTypes, false),
            (ObjProperty::Subtypes, false),
            (ObjProperty::CounterCount(CounterKind::P1P1), true),
            (ObjProperty::XValue, true),
            (ObjProperty::BasePower, true),
            (ObjProperty::BaseToughness, true),
        ];
        props
            .iter()
            .map(|(pr, implemented)| {
                let name = match pr {
                    ObjProperty::Power => "ObjProperty::Power",
                    ObjProperty::Toughness => "ObjProperty::Toughness",
                    ObjProperty::ManaValue => "ObjProperty::ManaValue",
                    ObjProperty::Controller => "ObjProperty::Controller",
                    ObjProperty::Owner => "ObjProperty::Owner",
                    ObjProperty::Colors => "ObjProperty::Colors",
                    ObjProperty::CardTypes => "ObjProperty::CardTypes",
                    ObjProperty::Subtypes => "ObjProperty::Subtypes",
                    ObjProperty::CounterCount(_) => "ObjProperty::CounterCount",
                    ObjProperty::XValue => "ObjProperty::XValue",
                    ObjProperty::BasePower => "ObjProperty::BasePower",
                    ObjProperty::BaseToughness => "ObjProperty::BaseToughness",
                };
                (name, *implemented)
            })
            .collect()
    }

    #[test]
    fn every_cost_is_classified() {
        assert_all_classified(cost_variants());
    }

    #[test]
    fn every_trigger_is_classified() {
        assert_all_classified(trigger_variants());
    }

    #[test]
    fn every_event_pattern_is_classified() {
        assert_all_classified(event_pattern_variants());
    }

    #[test]
    fn every_attack_target_is_classified() {
        assert_all_classified(attack_target_variants());
    }

    #[test]
    fn every_damage_target_is_classified() {
        assert_all_classified(damage_target_variants());
    }

    #[test]
    fn every_player_filter_is_classified() {
        assert_all_classified(player_filter_variants());
    }

    #[test]
    fn every_object_property_is_classified() {
        assert_all_classified(property_variants());
    }

    #[test]
    fn every_unsupported_variant_is_produced_by_an_ir_enum() {
        let seen: Vec<&str> = [
            cost_variants(),
            trigger_variants(),
            event_pattern_variants(),
            attack_target_variants(),
            damage_target_variants(),
            player_filter_variants(),
            property_variants(),
        ]
        .concat()
        .into_iter()
        .map(|(name, _)| name)
        .collect();
        for listed in UNSUPPORTED_IR_VARIANTS {
            assert!(
                seen.contains(listed),
                "UNSUPPORTED_IR_VARIANTS lists {listed}, which no IR enum produces"
            );
        }
    }

    #[test]
    fn a_card_name_choice_refuses_a_filter_that_cards_cannot_answer() {
        let with = |filter| {
            check_as_enters_choice(&AsEntersChoice::CardName {
                filter: Some(filter),
            })
        };
        assert!(
            with(Filter::Not(Box::new(Filter::HasType(
                mtg_ir::card_type::CardType::Land
            ))))
            .is_ok()
        );
        assert!(with(Filter::Tapped).is_err());
        assert!(
            with(Filter::And(vec![
                Filter::HasType(mtg_ir::card_type::CardType::Creature),
                Filter::Controller(TargetController::You),
            ]))
            .is_err()
        );
    }
}
