use crate::game::Game;
use crate::object::{GroupId, ObjectState, PlayerId};
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use mtg_ir::effect::{Effect, LibraryCardDest, LibraryRestDest};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(super) fn trigger(count: Value) -> TriggeredAbility {
    super::event_trigger(
        EventPattern::ZoneChange {
            filter: Filter::SelfRef,
            from: None,
            to: Some(ZoneKind::Battlefield),
        },
        vec![Effect::LookAtTop {
            player: PlayerRef::You,
            count,
            pick_count: Value::Fixed(Qty::ONE),
            up_to: false,
            filter: None,
            reveal: false,
            reveal_all: false,
            chosen_to: LibraryCardDest::ExileFaceDown,
            rest_to: LibraryRestDest::BottomRandomOrder,
            tapped: false,
            plus_counters: 0,
            hexproof_until_next_turn: false,
            shuffle: false,
            may_shuffle: false,
        }],
    )
}

impl Game {
    pub(crate) fn hide_away(
        &mut self,
        exiled: GroupId,
        viewer: usize,
        context: &ResolutionContext,
    ) {
        let link = self.pin_exile_link(context);
        let hidden = self.mark_exile_group(exiled, &Qty::ONE, true, link, None);
        let Some(hidden) = hidden else {
            return;
        };
        self.modify_exiled_state(hidden, &Qty::ONE, |state| add_viewer(state, viewer));
    }

    pub(crate) fn show_hidden_cards_to_new_controllers(&mut self) {
        let viewers: Vec<(GroupId, usize)> = self
            .exile
            .groups
            .iter()
            .filter(|card| card.state.face_down)
            .filter_map(|card| {
                let source = self.battlefield.find(card.state.exiled_with?.source)?;
                let hides = self.with_characteristics(source, |chars| {
                    super::keyword_abilities(&chars.abilities, KeywordId::Hideaway)
                        .next()
                        .is_some()
                });
                let controller = self.effective_controller(source);
                let knows = card.state.face_down_viewers.contains(&PlayerId(controller));
                (hides && !knows).then_some((card.id, controller))
            })
            .collect();
        for (card, viewer) in viewers {
            if let Some(group) = self.exile.find_mut(card) {
                add_viewer(&mut group.state, viewer);
            }
        }
    }
}

pub(super) fn add_viewer(state: &mut ObjectState, viewer: usize) {
    if state.face_down_viewers.contains(&PlayerId(viewer)) {
        return;
    }
    state.face_down_viewers.push(PlayerId(viewer));
    state.face_down_viewers.sort_by_key(|seat| seat.0);
}
