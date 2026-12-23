use crate::qty::Qty;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::mana::{ManaColor, ManaCost};
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::trigger::{EventPattern, PlayerFilter, TriggeredAbility};

pub(super) fn trigger() -> TriggeredAbility {
    super::event_trigger(
        EventPattern::SpellCast {
            filter: Filter::And(Vec::new()),
            caster: PlayerFilter::You,
            order: None,
            from_zone: None,
        },
        vec![Effect::UnlessPays {
            cost: vec![Cost::Mana(ManaCost {
                hybrid: vec![(ManaColor::White, ManaColor::Black)],
                ..ManaCost::default()
            })],
            effects: vec![
                Effect::LoseLife {
                    amount: Value::Fixed(Qty::ONE),
                    player: PlayerRef::Each(Filter::Controller(TargetController::Opponent)),
                },
                Effect::GainLife {
                    amount: Value::LifeLostThisWay,
                    player: PlayerRef::You,
                },
            ],
            if_paid: true,
            otherwise: Vec::new(),
        }],
    )
}
