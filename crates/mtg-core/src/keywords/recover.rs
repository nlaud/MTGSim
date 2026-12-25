use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::trigger::{EventPattern, TriggerZones, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(super) fn trigger(cost: &[Cost]) -> TriggeredAbility {
    let your_creature = Filter::And(vec![
        Filter::HasType(CardType::Creature),
        Filter::Owner(TargetController::You),
    ]);
    TriggeredAbility {
        functions_in: Some(TriggerZones::Only(ZoneKind::Graveyard)),
        ..super::event_trigger(
            EventPattern::ZoneChange {
                filter: your_creature,
                from: Some(ZoneKind::Battlefield),
                to: Some(ZoneKind::Graveyard),
            },
            vec![Effect::UnlessPays {
                cost: cost.to_vec(),
                effects: vec![from_graveyard(ZoneKind::Hand)],
                if_paid: true,
                otherwise: vec![from_graveyard(ZoneKind::Exile)],
            }],
        )
    }
}

fn from_graveyard(to: ZoneKind) -> Effect {
    Effect::ReturnSource {
        from: ZoneKind::Graveyard,
        to,
        with_counter: None,
        under_owner: false,
    }
}
