use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{GroupId, ObjectState, TargetChoice};
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::effect::Affected;
use mtg_ir::obj_ref::{CounterKind, ObjRef};

impl Game {
    pub(crate) fn exiled_cards(
        &self,
        affected: &Affected,
        context: &ResolutionContext,
    ) -> Vec<(GroupId, Qty)> {
        let named: Vec<(GroupId, Qty)> = match affected {
            Affected::Ref(ObjRef::Source) => {
                let source = context.source_permanent();
                vec![(source, context.meant_objects(source))]
            }
            Affected::Ref(ObjRef::Triggering) => context
                .trigger_context
                .as_ref()
                .and_then(|trigger| trigger.triggering_object.as_ref())
                .map(|snapshot| (snapshot.old_group_id, Qty::ONE))
                .into_iter()
                .collect(),
            Affected::Ref(ObjRef::Target(place)) => match context.target_at(*place) {
                Some(TargetChoice::Object(card)) => vec![(*card, Qty::ONE)],
                _ => Vec::new(),
            },
            Affected::Ref(result @ (ObjRef::Result(_) | ObjRef::ActedOn(_))) => {
                let mut cards: Vec<(GroupId, Qty)> = Vec::new();
                for item in context.result_objects(result) {
                    let card = match self.lki.moved_to(item.group_id) {
                        Some((ZoneId::Exile, landed)) => landed,
                        _ => item.group_id,
                    };
                    match cards.iter_mut().find(|(known, _)| *known == card) {
                        Some((_, qty)) => *qty += &item.qty,
                        None => cards.push((card, item.qty.clone())),
                    }
                }
                cards
            }
            _ => Vec::new(),
        };
        named
            .into_iter()
            .filter_map(|(card, qty)| Some((card, qty.min(self.exile.find(card)?.qty.clone()))))
            .collect()
    }

    pub(crate) fn modify_exiled_state(
        &mut self,
        card: GroupId,
        qty: &Qty,
        change: impl FnOnce(&mut ObjectState),
    ) -> Option<GroupId> {
        let group = self.exile.find_mut(card)?;
        group.pinned |= group.qty == *qty;
        let spare = self.gen_group_id();
        let changed = self.exile.modify_state(card, qty, change, spare)?;
        self.bump_characteristics_generation();
        Some(changed)
    }

    pub(crate) fn put_counters_on_exiled(
        &mut self,
        card: GroupId,
        qty: &Qty,
        counter: CounterKind,
        count: &Qty,
    ) {
        if !count.is_positive() {
            return;
        }
        let changed = self.modify_exiled_state(card, qty, |state| {
            *state.counters.entry(counter).or_insert(Qty::ZERO) += count;
        });
        if let Some(object) = changed {
            self.game_events.push(GameEvent {
                kind: GameEventKind::Counters {
                    object,
                    counter,
                    count: count.clone(),
                },
                qty: qty.clone(),
            });
        }
    }
}
