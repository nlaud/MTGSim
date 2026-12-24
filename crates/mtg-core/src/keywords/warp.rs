use crate::card_abilities::KeywordCast;
use crate::decision::CastBlock;
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectKind};
use crate::priority::OutsideHandCast;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use crate::triggers::DelayedTrigger;
use crate::zone::ZoneId;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::ObjRef;
use mtg_ir::trigger::{PlayerFilter, StepPattern, Trigger, TriggeredAbility};

fn exile_it() -> TriggeredAbility {
    TriggeredAbility {
        trigger: Trigger::Phase {
            step: StepPattern::BeginningOfEndStep,
            whose: PlayerFilter::Any,
        },
        effects: vec![Effect::ExileWarped {
            target: Affected::Ref(ObjRef::Triggering),
        }],
        optional: false,
        intervening_if: None,
        limit: None,
        functions_in: None,
    }
}

pub(super) fn exiles(trigger: &TriggeredAbility) -> bool {
    *trigger == exile_it()
}

impl Game {
    pub(crate) fn warp_casts(&self, seat: usize, card: &Group, zone: ZoneId) -> Vec<KeywordCast> {
        if !self.may_have_keyword(KeywordId::Warp) {
            return Vec::new();
        }
        let allowed = match zone {
            ZoneId::Hand(owner) => owner == seat,
            ZoneId::Graveyard(_) => self.may_cast_from_graveyard_for(card, KeywordId::Warp),
            _ => false,
        };
        if !allowed {
            return Vec::new();
        }
        self.keyword_casts(card, zone, KeywordId::Warp)
    }

    pub(crate) fn exile_warped_at_the_end_step(&mut self, permanent: GroupId, controller: usize) {
        let warped = self
            .battlefield
            .find(permanent)
            .is_some_and(|group| group.state.cast_for == Some(KeywordId::Warp));
        if !warped {
            return;
        }
        let id = self.gen_group_id().0;
        self.delayed_triggers.push(DelayedTrigger {
            object: self
                .snapshot_object(permanent, ZoneId::Battlefield)
                .map(Box::new),
            id,
            source: permanent,
            controller,
            ability: exile_it(),
            one_shot: true,
            until_end_of_turn: false,
            x_value: None,
            granter: None,
        });
    }

    pub(crate) fn exile_warped(
        &mut self,
        target: &Affected,
        controller: usize,
        context: &ResolutionContext,
    ) {
        let turn = self.turn_number;
        for (permanent, qty, state) in self.get_affected_groups(target, controller, context) {
            if self.battlefield.find(permanent).is_none() {
                continue;
            }
            self.record_battlefield_lki(permanent, state);
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                under: None,
                object: permanent,
                from: ZoneId::Battlefield,
                to: ZoneId::Exile,
                qty: qty.clone(),
            });
            if let Some((ZoneId::Exile, exiled)) = self.lki.moved_to(permanent) {
                self.modify_exiled_state(exiled, &qty, |state| state.warped = Some(turn));
            }
        }
    }

    pub(crate) fn warped_spells(&self, seat: usize) -> Vec<OutsideHandCast> {
        let mut cards = Vec::new();
        for card in &self.exile.groups {
            if card.state.warped.is_none()
                || card.state.owner.0 != seat
                || card.state.may_cast_by == Some(seat)
            {
                continue;
            }
            let ObjectKind::Card(card_id) = &card.state.kind else {
                continue;
            };
            let Some(def) = self.catalog.peek(card_id) else {
                continue;
            };
            for face in super::aftermath::halves(def)
                .into_iter()
                .filter(|face| !face.is_land())
            {
                cards.push(OutsideHandCast {
                    group_id: card.id,
                    card_id: card_id.clone(),
                    costs: self.face_cast_costs(seat, card.id, face),
                    face: face.clone(),
                });
            }
        }
        cards
    }

    pub(crate) fn warped_card_waits(&self, seat: usize, card: GroupId) -> Option<CastBlock> {
        let card = self.exile.find(card)?;
        let waits =
            card.state.warped == Some(self.turn_number) && card.state.may_cast_by != Some(seat);
        waits.then_some(CastBlock::WarpedThisTurn)
    }
}
