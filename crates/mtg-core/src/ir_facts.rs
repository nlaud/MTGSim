use mtg_ir::keyword_action::KeywordAction;
use mtg_ir::obj_ref::{ObjProperty, ObjRef, PlayerRef, Value};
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
        Trigger::Phase { .. } => supplies(false, true, false),
        Trigger::State(_) | Trigger::VenturedIntoRoom => Supplies::NONE,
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
        | EventPattern::AttacksWith { .. }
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
        | EventPattern::KeywordActivated { .. }
        | EventPattern::Blocks { .. }
        | EventPattern::BecomesBlocked { .. }
        | EventPattern::DealtDamage { .. }
        | EventPattern::BecomesTapped { .. }
        | EventPattern::BecomesUntapped { .. }
        | EventPattern::PhasesOut { .. }
        | EventPattern::PhasesIn { .. }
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
        | EventPattern::Mentors { .. }
        | EventPattern::Connive { .. }
        | EventPattern::Championed { .. }
        | EventPattern::BecomesMonstrous { .. }
        | EventPattern::KeywordDone { .. }
        | EventPattern::Exert { .. }
        | EventPattern::Crew { .. }
        | EventPattern::Crews { .. }
        | EventPattern::Equip { .. }
        | EventPattern::Fight { .. }
        | EventPattern::KeywordAction {
            action: KeywordAction::OpenAttraction,
            ..
        } => supplies(true, false, true),
        EventPattern::DamagePrevented { .. }
        | EventPattern::LifeGained { .. }
        | EventPattern::LifeLost { .. }
        | EventPattern::DrawCard { .. }
        | EventPattern::AttackDeclared { .. }
        | EventPattern::SearchesLibrary { .. }
        | EventPattern::Shuffles { .. }
        | EventPattern::LosesGame { .. }
        | EventPattern::DayNightChanges
        | EventPattern::Foretells { .. }
        | EventPattern::Scry { .. }
        | EventPattern::Surveil { .. }
        | EventPattern::Proliferate { .. }
        | EventPattern::KeywordAction { .. }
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
        | EventPattern::KeywordActivated { .. }
        | EventPattern::Attacks { .. }
        | EventPattern::AttacksWith { .. }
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
        | EventPattern::PhasesOut { .. }
        | EventPattern::PhasesIn { .. }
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
        | EventPattern::DayNightChanges
        | EventPattern::Foretells { .. }
        | EventPattern::Scry { .. }
        | EventPattern::Surveil { .. }
        | EventPattern::Explore { .. }
        | EventPattern::Mentors { .. }
        | EventPattern::Connive { .. }
        | EventPattern::Championed { .. }
        | EventPattern::BecomesMonstrous { .. }
        | EventPattern::KeywordDone { .. }
        | EventPattern::Exert { .. }
        | EventPattern::Cycle { .. }
        | EventPattern::Crew { .. }
        | EventPattern::Crews { .. }
        | EventPattern::Equip { .. }
        | EventPattern::Fight { .. }
        | EventPattern::Proliferate { .. }
        | EventPattern::KeywordAction { .. }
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
        | PlayerRef::Chosen
        | PlayerRef::Enchanted => false,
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
        | Value::TimesKicked { .. }
        | Value::Devoured(_)
        | Value::StoredDieSum => false,
        Value::X
        | Value::EventAmount
        | Value::Property { .. }
        | Value::OtherSpellsCastThisTurn
        | Value::ColorsSpentToCast
        | Value::SpellsCastBefore
        | Value::PermanentsBuriedThisTurn
        | Value::CreaturesAttackedThisTurn
        | Value::VotesFor(_)
        | Value::CommanderProperty { .. }
        | Value::CommanderColorIdentityCount(_)
        | Value::PlayerStat { .. }
        | Value::CardsDrawnThisTurn(_)
        | Value::DieResult
        | Value::CardsInHand
        | Value::StickerStat(_)
        | Value::CreaturesBlocking { .. }
        | Value::ExcessDamage
        | Value::LifeLostThisWay
        | Value::OpponentsAttackedThisCombat
        | Value::ColorPairs(_)
        | Value::LinkedExiled(_) => true,
    }
}

/// The values a side of a comparison in the condition of a static ability reads on top of the
/// ones `layers_value_unread` leaves out: the number of cards in the hand of the controller and
/// a property of the object that has the ability or of the one it is attached to. Anywhere
/// else these are read as 0.
pub fn layers_compare_value_read(value: &Value) -> bool {
    match value {
        Value::CardsInHand => true,
        Value::Property {
            of: ObjRef::Source | ObjRef::AttachedTo,
            prop,
        } => property_is_read(prop),
        _ => false,
    }
}

/// The properties of an object that a condition reads: the ones that are numbers.
pub fn property_is_read(prop: &ObjProperty) -> bool {
    match prop {
        ObjProperty::Power
        | ObjProperty::Toughness
        | ObjProperty::BasePower
        | ObjProperty::BaseToughness
        | ObjProperty::ManaValue
        | ObjProperty::CounterCount(_)
        | ObjProperty::XValue
        | ObjProperty::TimesMutated
        | ObjProperty::ManaSpentToCast => true,
        ObjProperty::Controller
        | ObjProperty::Owner
        | ObjProperty::Colors
        | ObjProperty::CardTypes
        | ObjProperty::Subtypes => false,
    }
}

pub fn trigger_condition_value_unread(value: &Value) -> bool {
    match value {
        Value::Property { of, prop } => {
            !(matches!(of, ObjRef::Source | ObjRef::Triggering | ObjRef::AttachedTo)
                && property_is_read(prop))
        }
        Value::Fixed(_)
        | Value::Sum(..)
        | Value::Product(..)
        | Value::Difference(..)
        | Value::EventAmount
        | Value::TimesKicked { .. }
        | Value::Devoured(_)
        | Value::CountMatching(_)
        | Value::CardsInHand
        | Value::CommanderProperty { .. }
        | Value::CommanderColorIdentityCount(_)
        | Value::PlayerStat { .. } => false,
        Value::X
        | Value::Count(_)
        | Value::OtherSpellsCastThisTurn
        | Value::ColorsSpentToCast
        | Value::SpellsCastBefore
        | Value::PermanentsBuriedThisTurn
        | Value::CreaturesAttackedThisTurn
        | Value::VotesFor(_)
        | Value::GreatestPower(_)
        | Value::ChosenAmount
        | Value::CardsDrawnThisTurn(_)
        | Value::DieResult
        | Value::StoredDieSum
        | Value::ExcessDamage
        | Value::LifeLostThisWay
        | Value::OpponentsAttackedThisCombat
        | Value::StickerStat(_)
        | Value::CreaturesBlocking { .. }
        | Value::ColorPairs(_)
        | Value::LinkedExiled(_) => true,
    }
}

pub fn layers_condition_unevaluated(condition: &Condition) -> Option<&'static str> {
    match condition {
        Condition::AllTriggerConditionsThisTurn
        | Condition::AbilityResolvedThisTurn(_)
        | Condition::PaidAsEntered
        | Condition::CanMeldWith { .. }
        | Condition::ObjectMatches { .. }
        | Condition::WonClash
        | Condition::WonVote { .. } => Some("always false"),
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
        | Condition::ChoseWord(_)
        | Condition::YouControl(_)
        | Condition::TargetsMatch(_)
        | Condition::Not(_)
        | Condition::AsItTriggers(_)
        | Condition::WasKicked { .. }
        | Condition::WasCastFor(_)
        | Condition::AdditionalCostPaid { .. }
        | Condition::AttackedThisTurn
        | Condition::HadToAttack
        | Condition::CounterRange { .. }
        | Condition::ClassLevel { .. }
        | Condition::Solved
        | Condition::Monstrous
        | Condition::Paired
        | Condition::Attached
        | Condition::CanPair(_)
        | Condition::EchoDue
        | Condition::All(_)
        | Condition::SourceInZone(_)
        | Condition::YourTurn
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
        Cost::Mana(_) | Cost::ExileSelfFromGraveyard | Cost::DiscardCard(_) => true,
        Cost::PayLife(value) => matches!(value, Value::Fixed(_)),
        Cost::DiscardSelf
        | Cost::RevealSelfFromHand
        | Cost::Mill(_)
        | Cost::Tap
        | Cost::SacrificeSelf
        | Cost::Sacrifice { .. }
        | Cost::Loyalty(_)
        | Cost::Crew(_)
        | Cost::Saddle(_)
        | Cost::Waterbend(_)
        | Cost::PerCounter { .. }
        | Cost::RemoveCounters { .. }
        | Cost::CollectEvidence(_)
        | Cost::Forage
        | Cost::ExileOthersFromGraveyard(_)
        | Cost::Blight(_)
        | Cost::Optional { .. }
        | Cost::Champion { .. }
        | Cost::Teamwork(_)
        | Cost::PromiseGift(_)
        | Cost::Craft { .. }
        | Cost::ReturnToHand { .. }
        | Cost::HandCard { .. }
        | Cost::TapUntapped { .. }
        | Cost::Morph(_)
        | Cost::Megamorph(_)
        | Cost::Disguise(_)
        | Cost::Station
        | Cost::Mutate(_)
        | Cost::PayPlayerCounters { .. }
        | Cost::Untap
        | Cost::ExertSelf
        | Cost::GenericMana(_)
        | Cost::ManaCostOf(_)
        | Cost::SacrificeGranter
        | Cost::MayExileFromGraveyard { .. }
        | Cost::Behold { .. } => false,
    }
}

pub fn graveyard_activation_honors(restriction: &mtg_ir::ActivationRestriction) -> bool {
    use mtg_ir::ActivationRestriction;
    match restriction {
        ActivationRestriction::SorcerySpeed | ActivationRestriction::OnlyIf(_) => true,
        ActivationRestriction::OncePerTurn
        | ActivationRestriction::OnlyOnce
        | ActivationRestriction::YourUpkeep
        | ActivationRestriction::CombatTiming(_)
        | ActivationRestriction::AsInstant
        | ActivationRestriction::ClassLevelIs(_)
        | ActivationRestriction::ClassLevelAtLeast(_)
        | ActivationRestriction::Solved
        | ActivationRestriction::ChargeAtLeast(_)
        | ActivationRestriction::AttackedThisTurn => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mtg_ir::filter::Filter;
    use mtg_ir::trigger::PlayerFilter;
    use mtg_ir::zone::ZoneKind;

    #[test]
    fn a_phase_trigger_supplies_the_player_whose_phase_it_is_and_a_death_supplies_everything() {
        let phase = Trigger::Phase {
            step: mtg_ir::trigger::StepPattern::BeginningOfUpkeep,
            whose: PlayerFilter::You,
        };
        assert_eq!(trigger_supplies(&phase), supplies(false, true, false));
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
