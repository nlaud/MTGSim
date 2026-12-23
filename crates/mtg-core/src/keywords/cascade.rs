use crate::decision::DecisionRequest;
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::queued_choices::QueuedChoice;
use crate::replacement::PendingEvent;
use crate::resolution::{CastCopyState, PendingResolutionChoice, ResolutionContext};
use crate::zone::ZoneId;
use mtg_ir::ability::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::ObjProperty;
use mtg_ir::trigger::TriggeredAbility;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cascading {
    pub seat: usize,
    pub mana_value: i64,
    pub hit: Option<GroupId>,
    pub cards: Vec<GroupId>,
    pub lands_to_put: usize,
    pub lands: Vec<GroupId>,
}

pub(super) fn trigger() -> TriggeredAbility {
    super::when_cast(vec![Effect::Cascade])
}

impl Game {
    pub(crate) fn cascade(&mut self, controller: usize, context: &mut ResolutionContext) {
        let spell = context.source_permanent();
        let mana_value = self
            .stack
            .find(spell)
            .map(|group| &group.state)
            .or_else(|| self.lki.get(spell).map(|snapshot| &snapshot.state))
            .map_or(0, |state| {
                self.get_object_property(state, ObjProperty::ManaValue)
            });
        let mut state = Cascading {
            seat: controller,
            mana_value,
            hit: None,
            cards: Vec::new(),
            lands_to_put: self.lands_put_as_you_cascade(controller),
            lands: Vec::new(),
        };
        while let Some(exiled) = self.exile_top_card(controller) {
            state.cards.push(exiled);
            if self.exiled_card_is_land(exiled) {
                state.lands.push(exiled);
            } else if self.exiled_mana_value(exiled) < mana_value {
                state.hit = Some(exiled);
                break;
            }
        }
        self.ask_for_cascade_land(state, context);
    }

    fn ask_for_cascade_land(&mut self, state: Cascading, context: &mut ResolutionContext) {
        if state.lands_to_put == 0 || state.lands.is_empty() {
            self.offer_cascade_cast(state, context);
            return;
        }
        let asker = self.stack_group_asker(context.source);
        let options = state
            .lands
            .iter()
            .filter_map(|land| self.exile.find(*land))
            .map(|group| {
                let name = self.public_object_name(&group.state);
                format!("Put {name} onto the battlefield tapped")
            })
            .chain(["Put no land onto the battlefield".to_string()])
            .collect();
        self.pending_request = Some(DecisionRequest::ChooseEffectOption {
            seat: state.seat,
            title: "Cascade".to_string(),
            options,
            cancellable: false,
            source_name: asker.source_name,
            text: asker.text,
        });
        context.pending = Some(PendingResolutionChoice::Cascade(state));
    }

    pub(crate) fn answer_cascade_land(
        &mut self,
        choice: usize,
        mut state: Cascading,
        context: &mut ResolutionContext,
    ) {
        if choice >= state.lands.len() {
            self.offer_cascade_cast(state, context);
            return;
        }
        let land = state.lands.remove(choice);
        state.lands_to_put -= 1;
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: Some(state.seat),
            object: land,
            from: ZoneId::Exile,
            to: ZoneId::Battlefield,
            qty: Qty::ONE,
        });
        if let Some((ZoneId::Battlefield, entered)) = self.lki.moved_to(land) {
            self.modify_battlefield_state(entered, &Qty::ONE, |state| state.tapped = true);
        }
        self.ask_for_cascade_land(state, context);
    }

    fn offer_cascade_cast(&mut self, state: Cascading, context: &mut ResolutionContext) {
        let Cascading {
            seat,
            mana_value,
            hit,
            cards,
            ..
        } = state;
        context
            .queued_choices
            .insert(0, QueuedChoice::CascadeRest { seat, cards });
        let Some(card) = hit else {
            return;
        };
        context.pending = Some(PendingResolutionChoice::CastCopy(CastCopyState {
            queue: vec![card],
            free: true,
            only_playable: true,
            max_mana_value: u32::try_from(mana_value - 1).ok(),
            ..CastCopyState::default()
        }));
        self.ask_next_cast_copy(context, seat);
    }

    fn lands_put_as_you_cascade(&self, seat: usize) -> usize {
        let mut lands = 0;
        for group in &self.battlefield.groups {
            if self.effective_controller(group) != seat {
                continue;
            }
            for (index, ability) in self.abilities_in_play(group).iter().enumerate() {
                if let Ability::Static(ability) = ability
                    && ability
                        .modifications
                        .contains(&ContinuousModification::PutLandAsYouCascade)
                {
                    lands += usize::try_from(group.copies()).unwrap_or(0);
                    self.record_static_rule_hit_by_group(group.id, index);
                }
            }
        }
        lands
    }

    fn exiled_card_is_land(&self, card: GroupId) -> bool {
        self.exile
            .find(card)
            .and_then(|group| self.get_card_def(&group.state.kind))
            .is_some_and(|def| def.face.card_types.contains(&CardType::Land))
    }

    fn exiled_mana_value(&self, card: GroupId) -> i64 {
        self.exile
            .find(card)
            .and_then(|group| self.get_card_def(&group.state.kind))
            .and_then(|def| def.face.mana_cost)
            .map_or(0, |cost| i64::from(cost.mana_value()))
    }
}
