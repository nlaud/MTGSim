use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::trigger::{EventPattern, TriggeredAbility};

pub(super) fn trigger() -> TriggeredAbility {
    super::event_trigger(
        EventPattern::Attacks {
            filter: Filter::SelfRef,
            alone: false,
        },
        vec![Effect::ContinuousMod {
            affected: Affected::Filtered(Filter::And(vec![
                Filter::Attacking,
                Filter::Not(Box::new(Filter::SelfRef)),
            ])),
            power_mod: 1,
            toughness_mod: 0,
            keywords: Vec::new(),
        }],
    )
}
