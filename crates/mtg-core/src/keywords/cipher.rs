use crate::continuous::{ContinuousEffectRecord, EffectFilter};
use crate::decision::{DecisionRequest, PermanentPickPurpose};
use crate::game::Game;
use crate::object::{GroupId, ObjectState};
use crate::qty::Qty;
use crate::resolution::{PendingResolutionChoice, ResolutionContext};
use mtg_ir::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::ObjRef;
use mtg_ir::trigger::{DamageTargetFilter, EventPattern, PlayerFilter};

fn cast_the_encoded_card() -> Ability {
    Ability::Triggered(super::event_trigger(
        EventPattern::DealsDamage {
            source: mtg_ir::filter::Filter::SelfRef,
            target: DamageTargetFilter::Player(PlayerFilter::Any),
            combat_only: true,
        },
        vec![Effect::CastCopy {
            cards: Affected::Ref(ObjRef::Granter),
            without_paying: true,
            transformed: false,
        }],
    ))
}

pub(super) fn casts_the_encoded_card(ability: &Ability) -> bool {
    *ability == cast_the_encoded_card()
}

impl Game {
    pub(crate) fn begin_encoding(&mut self, seat: usize, context: &mut ResolutionContext) {
        let Some(spell) = self
            .stack
            .find(context.source)
            .filter(|spell| !spell.state.is_copy)
        else {
            return;
        };
        let source_name = self
            .get_card_def(&spell.state.kind)
            .map(|def| def.active_name(&spell.state).to_string())
            .unwrap_or_default();
        let options: Vec<GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|group| self.effective_controller(group) == seat)
            .filter(|group| {
                self.with_characteristics(group, |c| c.card_types.contains(&CardType::Creature))
            })
            .map(|group| group.id)
            .collect();
        if options.is_empty() {
            return;
        }
        context.pending = Some(PendingResolutionChoice::Encode);
        self.pending_request = Some(DecisionRequest::ChoosePermanent {
            seat,
            purpose: PermanentPickPurpose::Encode,
            options,
            cancellable: true,
            source_name,
            text: String::new(),
        });
    }

    pub(crate) fn finish_encoding(&mut self, creature: GroupId, context: &ResolutionContext) {
        if let Some(spell) = self.stack.find_mut(context.source) {
            spell.state.encodes_on = Some(creature);
        }
    }

    pub(crate) fn exile_encoded(
        &mut self,
        card: ObjectState,
        qty: Qty,
        creature: GroupId,
        controller: usize,
    ) {
        let id = self.gen_group_id();
        let exiled = self.exile.insert(card, qty, crate::PilePin::Pinned, id);
        let effect = self.gen_effect_id();
        let timestamp = self.gen_timestamp();
        self.continuous_effects.push(ContinuousEffectRecord {
            id: effect,
            timestamp,
            source: exiled,
            controller,
            duration: EffectDuration::WhileSourceExiled,
            modification: ContinuousModification::AddAbility(Box::new(cast_the_encoded_card())),
            filter: EffectFilter::AppliedObjects,
            condition: None,
        });
        self.modify_battlefield_state(creature, &Qty::ONE, |state| {
            state.applied_effects.push(effect);
            state.encoded_by.push(exiled);
        });
        self.bump_characteristics_generation();
    }
}
