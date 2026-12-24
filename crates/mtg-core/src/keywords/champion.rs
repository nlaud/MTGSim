use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::{KeywordAbility, KeywordQuality};
use mtg_ir::obj_ref::ObjRef;
use mtg_ir::trigger::{EventPattern, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(super) fn triggers(keyword: &KeywordAbility) -> Vec<TriggeredAbility> {
    let Some(KeywordQuality::Filter(object)) = &keyword.quality else {
        return Vec::new();
    };
    let another = Filter::And(vec![object.clone(), Filter::Not(Box::new(Filter::SelfRef))]);
    let enters = EventPattern::ZoneChange {
        filter: Filter::SelfRef,
        from: None,
        to: Some(ZoneKind::Battlefield),
    };
    let leaves = EventPattern::ZoneChange {
        filter: Filter::SelfRef,
        from: Some(ZoneKind::Battlefield),
        to: None,
    };
    vec![
        super::event_trigger(
            enters,
            vec![Effect::UnlessPays {
                cost: vec![Cost::Champion { filter: another }],
                effects: vec![Effect::Sacrifice {
                    target: Affected::Ref(ObjRef::Source),
                    by_its_controller: false,
                }],
                if_paid: false,
                otherwise: Vec::new(),
            }],
        ),
        super::event_trigger(
            leaves,
            vec![Effect::ReturnExiledWith {
                to: ZoneKind::Battlefield,
            }],
        ),
    ]
}

impl Game {
    pub(crate) fn exile_for_champion(&mut self, permanent: GroupId) {
        let Some(state) = self.battlefield.find(permanent).map(|g| g.state.clone()) else {
            return;
        };
        self.record_battlefield_lki(permanent, state);
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: None,
            object: permanent,
            from: ZoneId::Battlefield,
            to: ZoneId::Exile,
            qty: Qty::ONE,
        });
    }

    pub(crate) fn note_championed(&mut self, permanent: GroupId, context: &ResolutionContext) {
        if !matches!(self.lki.moved_to(permanent), Some((ZoneId::Exile, _))) {
            return;
        }
        self.mark_exiled(permanent, &Qty::ONE, false, None, context);
        self.game_events.push(GameEvent {
            kind: GameEventKind::Championed {
                champion: context.source_permanent(),
                object: permanent,
            },
            qty: Qty::ONE,
        });
    }
}
