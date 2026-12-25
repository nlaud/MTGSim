use crate::card_abilities::KeywordCast;
use crate::combat_entry::{PendingCombat, PendingCombatEntry};
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectState};
use crate::qty::Qty;
use crate::turn::Step;
use crate::zone::ZoneId;
use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;
use mtg_ir::obj_ref::Value;

pub(crate) fn return_an_unblocked_creature() -> Cost {
    Cost::ReturnToHand {
        filter: Filter::And(vec![Filter::Unblocked, Filter::HasType(CardType::Creature)]),
        count: Value::Fixed(Qty::ONE),
    }
}

pub(crate) fn sneaks(state: &ObjectState) -> bool {
    state.cast_for == Some(KeywordId::Sneak)
}

impl Game {
    pub(crate) fn may_sneak_now(&self, seat: usize) -> bool {
        self.step == Step::DeclareBlockers
            && self.active_player == seat
            && self.may_have_keyword(KeywordId::Sneak)
    }

    pub(crate) fn sneak_from_graveyard(&self, seat: usize, card: &Group) -> Vec<KeywordCast> {
        if !self.may_sneak_now(seat) || !self.may_cast_from_graveyard_for(card, KeywordId::Sneak) {
            return Vec::new();
        }
        let mut casts = self.keyword_casts(card, ZoneId::Graveyard(seat), KeywordId::Sneak);
        for cast in &mut casts {
            cast.cost.push(return_an_unblocked_creature());
        }
        casts
    }

    pub(crate) fn sneak_costs(
        &self,
        seat: usize,
        card: GroupId,
        card_id: &str,
        face: &CardFace,
    ) -> Vec<ManaCost> {
        if !self.may_sneak_now(seat) {
            return Vec::new();
        }
        let casts = match self.players[seat].graveyard.find(card) {
            Some(buried) => self.sneak_from_graveyard(seat, buried),
            None => self.alternative_casts(seat, card_id, face),
        };
        let tax = self.commander_tax_cost(card);
        casts
            .iter()
            .filter(|cast| cast.keyword == KeywordId::Sneak)
            .filter(|cast| self.can_pay_keyword_cast(seat, card, cast))
            .map(|cast| self.keyword_mana(seat, cast.keyword, cast.mana()).add(&tax))
            .collect()
    }

    pub(crate) fn sneak_into_combat(
        &mut self,
        permanent: GroupId,
        target: Option<crate::combat::AttackTarget>,
    ) {
        let Some(target) = target.filter(|target| self.can_be_attacked(*target)) else {
            return;
        };
        let joins = self.combat_in_progress()
            && self.can_join_combat(permanent)
            && self
                .battlefield
                .find(permanent)
                .is_some_and(|group| self.effective_controller(group) == self.active_player);
        if joins {
            self.pending_combat_entries.push(PendingCombatEntry {
                group: permanent,
                qty: Qty::ONE,
                kind: PendingCombat::Attack {
                    fixed: Some(target),
                },
            });
        }
    }
}
