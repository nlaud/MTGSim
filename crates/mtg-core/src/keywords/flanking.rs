use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::ObjRef;
use mtg_ir::trigger::{EventPattern, Trigger, TriggeredAbility};

pub(super) fn trigger() -> TriggeredAbility {
    TriggeredAbility {
        trigger: Trigger::Event {
            event: EventPattern::BecomesBlocked {
                attacker: Filter::SelfRef,
                blocker: Some(Filter::Not(Box::new(Filter::HasKeyword(
                    KeywordId::Flanking,
                )))),
                count: None,
            },
            one_or_more: false,
        },
        effects: vec![Effect::ContinuousMod {
            affected: Affected::Ref(ObjRef::Triggering),
            power_mod: -1,
            toughness_mod: -1,
            keywords: Vec::new(),
        }],
        optional: false,
        intervening_if: None,
        limit: None,
        functions_in: None,
    }
}
