use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::trigger::{Condition, EventPattern, Trigger};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Supplies {
    pub object: bool,
    pub player: bool,
    pub amount: bool,
}

impl Supplies {
    pub const NONE: Self = Self {
        object: false,
        player: false,
        amount: false,
    };

    pub fn union(self, other: Self) -> Self {
        Self {
            object: self.object || other.object,
            player: self.player || other.player,
            amount: self.amount || other.amount,
        }
    }

    pub fn intersection(self, other: Self) -> Self {
        Self {
            object: self.object && other.object,
            player: self.player && other.player,
            amount: self.amount && other.amount,
        }
    }
}

const fn supplies(object: bool, player: bool, amount: bool) -> Supplies {
    Supplies {
        object,
        player,
        amount,
    }
}

pub fn trigger_supplies(trigger: &Trigger) -> Supplies {
    match trigger {
        Trigger::Event { event, .. } => event_supplies(event),
        Trigger::Phase { .. } | Trigger::State(_) | Trigger::VenturedIntoRoom => Supplies::NONE,
    }
}

fn event_supplies(event: &EventPattern) -> Supplies {
    match event {
        EventPattern::ZoneChange { .. }
        | EventPattern::Dies { .. }
        | EventPattern::Sacrificed { .. }
        | EventPattern::SpellCast { .. }
        | EventPattern::TappedForMana { .. }
        | EventPattern::Attacks { .. }
        | EventPattern::AttacksTarget { .. }
        | EventPattern::DealsDamage { .. }
        | EventPattern::Discards { .. }
        | EventPattern::TokenCreated { .. }
        | EventPattern::LandPlayed { .. }
        | EventPattern::ClassLevelUp { .. }
        | EventPattern::UnlocksDoor { .. }
        | EventPattern::Cycle { .. }
        | EventPattern::CardRevealed { .. } => supplies(true, true, true),
        EventPattern::SpellCopied { .. }
        | EventPattern::AbilityActivated { .. }
        | EventPattern::Blocks { .. }
        | EventPattern::BecomesBlocked { .. }
        | EventPattern::DealtDamage { .. }
        | EventPattern::BecomesTapped { .. }
        | EventPattern::BecomesUntapped { .. }
        | EventPattern::CounterAdded { .. }
        | EventPattern::CounterRemoved { .. }
        | EventPattern::BecomesTarget { .. }
        | EventPattern::Unblocked { .. }
        | EventPattern::CounterSpell { .. }
        | EventPattern::Transforms { .. }
        | EventPattern::Mutates { .. }
        | EventPattern::TurnedFaceUp { .. }
        | EventPattern::Attached { .. }
        | EventPattern::Unattached { .. }
        | EventPattern::ControlLost { .. }
        | EventPattern::SagaChapter { .. }
        | EventPattern::BattleDefeated { .. }
        | EventPattern::Explore { .. }
        | EventPattern::Crew { .. }
        | EventPattern::Equip { .. }
        | EventPattern::Fight { .. } => supplies(true, false, true),
        EventPattern::DamagePrevented { .. }
        | EventPattern::LifeGained { .. }
        | EventPattern::LifeLost { .. }
        | EventPattern::DrawCard { .. }
        | EventPattern::AttackDeclared { .. }
        | EventPattern::SearchesLibrary { .. }
        | EventPattern::Shuffles { .. }
        | EventPattern::LosesGame { .. }
        | EventPattern::Scry { .. }
        | EventPattern::Surveil { .. }
        | EventPattern::Proliferate { .. }
        | EventPattern::SpellResolved
        | EventPattern::CommitsCrime { .. }
        | EventPattern::Expends { .. }
        | EventPattern::RollsToVisit { .. }
        | EventPattern::RollsDie { .. }
        | EventPattern::FacesDilemma { .. } => supplies(false, true, true),
        EventPattern::FlipsCoin { .. }
        | EventPattern::WinsCoinFlip { .. }
        | EventPattern::LosesCoinFlip { .. } => supplies(false, true, false),
        EventPattern::TakeInitiative { .. } => Supplies::NONE,
        EventPattern::AnyOf(branches) => branches
            .iter()
            .map(event_supplies)
            .reduce(Supplies::intersection)
            .unwrap_or_default(),
    }
}

pub fn event_pattern_emitted(event: &EventPattern) -> bool {
    match event {
        EventPattern::SpellCopied { .. }
        | EventPattern::SearchesLibrary { .. }
        | EventPattern::TakeInitiative { .. } => false,
        EventPattern::AnyOf(branches) => branches.iter().all(event_pattern_emitted),
        EventPattern::ZoneChange { .. }
        | EventPattern::Dies { .. }
        | EventPattern::SpellCast { .. }
        | EventPattern::AbilityActivated { .. }
        | EventPattern::Attacks { .. }
        | EventPattern::AttacksTarget { .. }
        | EventPattern::Blocks { .. }
        | EventPattern::BecomesBlocked { .. }
        | EventPattern::DealsDamage { .. }
        | EventPattern::DealtDamage { .. }
        | EventPattern::DamagePrevented { .. }
        | EventPattern::LifeGained { .. }
        | EventPattern::LifeLost { .. }
        | EventPattern::DrawCard { .. }
        | EventPattern::Discards { .. }
        | EventPattern::BecomesTapped { .. }
        | EventPattern::BecomesTarget { .. }
        | EventPattern::BecomesUntapped { .. }
        | EventPattern::CounterAdded { .. }
        | EventPattern::CounterRemoved { .. }
        | EventPattern::TokenCreated { .. }
        | EventPattern::Sacrificed { .. }
        | EventPattern::LandPlayed { .. }
        | EventPattern::Unblocked { .. }
        | EventPattern::CounterSpell { .. }
        | EventPattern::Shuffles { .. }
        | EventPattern::LosesGame { .. }
        | EventPattern::Transforms { .. }
        | EventPattern::TurnedFaceUp { .. }
        | EventPattern::Attached { .. }
        | EventPattern::Unattached { .. }
        | EventPattern::SagaChapter { .. }
        | EventPattern::ClassLevelUp { .. }
        | EventPattern::BattleDefeated { .. }
        | EventPattern::Scry { .. }
        | EventPattern::Surveil { .. }
        | EventPattern::Explore { .. }
        | EventPattern::Cycle { .. }
        | EventPattern::Crew { .. }
        | EventPattern::Equip { .. }
        | EventPattern::Fight { .. }
        | EventPattern::Proliferate { .. }
        | EventPattern::AttackDeclared { .. }
        | EventPattern::ControlLost { .. }
        | EventPattern::SpellResolved
        | EventPattern::CommitsCrime { .. }
        | EventPattern::Expends { .. }
        | EventPattern::FacesDilemma { .. }
        | EventPattern::RollsToVisit { .. }
        | EventPattern::FlipsCoin { .. }
        | EventPattern::WinsCoinFlip { .. }
        | EventPattern::LosesCoinFlip { .. }
        | EventPattern::RollsDie { .. }
        | EventPattern::UnlocksDoor { .. }
        | EventPattern::Mutates { .. }
        | EventPattern::TappedForMana { .. }
        | EventPattern::CardRevealed { .. } => true,
    }
}

pub fn stat_player_is_read(player: &PlayerRef) -> bool {
    match player {
        PlayerRef::You | PlayerRef::Each(_) => true,
        PlayerRef::Controller(_)
        | PlayerRef::Owner(_)
        | PlayerRef::Target(_)
        | PlayerRef::TriggeringPlayer
        | PlayerRef::DefendingPlayer(_)
        | PlayerRef::Chosen => false,
    }
}

pub fn layers_value_unread(value: &Value) -> bool {
    match value {
        Value::Fixed(_)
        | Value::Sum(..)
        | Value::Product(..)
        | Value::Difference(..)
        | Value::CountMatching(_)
        | Value::GreatestPower(_)
        | Value::Count(_)
        | Value::ChosenAmount
        | Value::StoredDieSum => false,
        Value::X
        | Value::EventAmount
        | Value::Property { .. }
        | Value::OtherSpellsCastThisTurn
        | Value::CreaturesAttackedThisTurn
        | Value::CommanderProperty { .. }
        | Value::CommanderColorIdentityCount(_)
        | Value::PlayerStat { .. }
        | Value::CardsDrawnThisTurn(_)
        | Value::DieResult
        | Value::CardsInHand
        | Value::StickerStat(_)
        | Value::ExcessDamage
        | Value::ColorPairs(_)
        | Value::LinkedExiled(_) => true,
    }
}

pub fn trigger_condition_value_unread(value: &Value) -> bool {
    match value {
        Value::Fixed(_)
        | Value::Sum(..)
        | Value::Product(..)
        | Value::Difference(..)
        | Value::EventAmount
        | Value::CountMatching(_)
        | Value::CardsInHand
        | Value::CommanderProperty { .. }
        | Value::CommanderColorIdentityCount(_)
        | Value::PlayerStat { .. } => false,
        Value::X
        | Value::Property { .. }
        | Value::Count(_)
        | Value::OtherSpellsCastThisTurn
        | Value::CreaturesAttackedThisTurn
        | Value::GreatestPower(_)
        | Value::ChosenAmount
        | Value::CardsDrawnThisTurn(_)
        | Value::DieResult
        | Value::StoredDieSum
        | Value::ExcessDamage
        | Value::StickerStat(_)
        | Value::ColorPairs(_)
        | Value::LinkedExiled(_) => true,
    }
}

pub fn layers_condition_unevaluated(condition: &Condition) -> Option<&'static str> {
    match condition {
        Condition::YourTurn => Some("always true"),
        Condition::AllTriggerConditionsThisTurn
        | Condition::AbilityResolvedThisTurn(_)
        | Condition::PaidAsEntered
        | Condition::CanMeldWith { .. }
        | Condition::ChoseWord(_) => Some("always false"),
        Condition::LifeTotal { player, .. } if !matches!(player, PlayerRef::You) => {
            Some("always false")
        }
        Condition::HasCounter { target, .. } if !matches!(target, mtg_ir::ObjRef::Source) => {
            Some("always false")
        }
        Condition::ControlCount { count, .. } if !matches!(count, Value::Fixed(_)) => {
            Some("count read as 0")
        }
        Condition::LifeTotal { .. }
        | Condition::HasCounter { .. }
        | Condition::ControlCount { .. }
        | Condition::Compare { .. }
        | Condition::YouControl(_)
        | Condition::TargetsMatch(_)
        | Condition::Not(_)
        | Condition::WasKicked
        | Condition::AttackedThisTurn
        | Condition::HadToAttack
        | Condition::CounterRange { .. }
        | Condition::ClassLevel { .. }
        | Condition::Solved
        | Condition::All(_)
        | Condition::SourceInZone(_)
        | Condition::SourceNotInZones(_) => None,
    }
}

pub fn static_zone_condition_works(condition: &Condition, top_level: bool) -> bool {
    use mtg_ir::zone::ZoneKind;
    match condition {
        Condition::SourceInZone(ZoneKind::Battlefield) => true,
        Condition::SourceInZone(ZoneKind::Graveyard | ZoneKind::Hand) => top_level,
        Condition::SourceInZone(
            ZoneKind::Library | ZoneKind::Stack | ZoneKind::Exile | ZoneKind::Command,
        ) => false,
        Condition::SourceNotInZones(_) => false,
        _ => true,
    }
}

pub fn graveyard_activation_pays(cost: &mtg_ir::Cost) -> bool {
    use mtg_ir::Cost;
    match cost {
        Cost::Mana(_) | Cost::ExileSelfFromGraveyard => true,
        Cost::PayLife(value) => matches!(value, Value::Fixed(_)),
        Cost::Tap
        | Cost::SacrificeSelf
        | Cost::Sacrifice { .. }
        | Cost::Loyalty(_)
        | Cost::Crew(_)
        | Cost::DiscardCard(_)
        | Cost::Kicker(_)
        | Cost::Flashback(_)
        | Cost::Morph(_)
        | Cost::Megamorph(_)
        | Cost::Disguise(_)
        | Cost::Station
        | Cost::Mutate(_)
        | Cost::PayPlayerCounters { .. }
        | Cost::Untap
        | Cost::ManaCostOf(_)
        | Cost::SacrificeGranter
        | Cost::MayExileFromGraveyard { .. } => false,
    }
}

pub fn graveyard_activation_honors(restriction: &mtg_ir::ActivationRestriction) -> bool {
    use mtg_ir::ActivationRestriction;
    match restriction {
        ActivationRestriction::SorcerySpeed => true,
        ActivationRestriction::OncePerTurn
        | ActivationRestriction::CombatTiming(_)
        | ActivationRestriction::AsInstant
        | ActivationRestriction::ClassLevelIs(_)
        | ActivationRestriction::ClassLevelAtLeast(_)
        | ActivationRestriction::Solved
        | ActivationRestriction::ChargeAtLeast(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mtg_ir::filter::Filter;
    use mtg_ir::trigger::PlayerFilter;
    use mtg_ir::zone::ZoneKind;

    /// `event_pattern_emitted` says `BecomesTapped` is emitted, which is only true while every place
    /// that taps a permanent emits it. Each write of `tapped = true` must emit the event close
    /// after it, unless the permanent enters tapped: a permanent that enters tapped does not become
    /// tapped, so it triggers nothing (rule 603.2, rule 701.26a).
    #[test]
    fn every_place_that_taps_a_permanent_emits_the_event() {
        const ENTERS_TAPPED: [&str; 2] = ["linked.rs", "replacement.rs"];
        const EMITS_WITHIN: usize = 20;
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = Vec::new();
        for entry in std::fs::read_dir(&src).expect("source folder") {
            let path = entry.expect("source file").path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.ends_with(".rs") || ENTERS_TAPPED.contains(&name) {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("source file text");
            let lines: Vec<&str> = text
                .lines()
                .take_while(|l| !l.contains("#[cfg(test)]"))
                .collect();
            for (i, line) in lines.iter().enumerate() {
                let taps = line.contains("tapped = true") && !line.contains("keep_untapped");
                if !taps {
                    continue;
                }
                let end = (i + EMITS_WITHIN).min(lines.len());
                let emits = lines[i..end]
                    .iter()
                    .any(|l| l.contains("emit_becomes_tapped") || l.contains("PaidStatus::Tapped"));
                if !emits {
                    missing.push(format!("{name}:{}", i + 1));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "these places tap a permanent without emitting BecomesTapped: {missing:?}"
        );
    }

    #[test]
    fn a_phase_trigger_supplies_nothing_and_a_death_supplies_everything() {
        let phase = Trigger::Phase {
            step: mtg_ir::trigger::StepPattern::BeginningOfUpkeep,
            whose: PlayerFilter::You,
        };
        assert_eq!(trigger_supplies(&phase), Supplies::NONE);
        let dies = Trigger::Event {
            event: EventPattern::Dies {
                filter: Filter::SelfRef,
            },
            one_or_more: false,
        };
        assert_eq!(trigger_supplies(&dies), supplies(true, true, true));
    }

    #[test]
    fn an_any_of_trigger_supplies_what_every_branch_supplies() {
        let event = EventPattern::AnyOf(vec![
            EventPattern::LifeGained {
                player: PlayerFilter::You,
            },
            EventPattern::Dies {
                filter: Filter::SelfRef,
            },
        ]);
        let trigger = Trigger::Event {
            event,
            one_or_more: false,
        };
        assert_eq!(trigger_supplies(&trigger), supplies(false, true, true));
    }

    #[test]
    fn a_static_ability_works_from_the_zones_the_zone_scan_covers() {
        for zone in [ZoneKind::Graveyard, ZoneKind::Hand] {
            let condition = Condition::SourceInZone(zone);
            assert!(
                crate::zone_abilities::static_condition_in_zone(Some(&condition), zone).is_some()
            );
            assert!(static_zone_condition_works(&condition, true));
            assert!(!static_zone_condition_works(&condition, false));
        }
        assert!(!static_zone_condition_works(
            &Condition::SourceInZone(ZoneKind::Exile),
            true
        ));
    }
}
