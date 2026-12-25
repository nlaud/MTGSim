use super::is_indestructible;
use crate::decision::{Decision, DecisionError, DecisionRequest, PermanentPickPurpose};
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::zone::ZoneId;
use mtg_ir::keyword::KeywordId;

impl Game {
    fn umbras_on(&self, permanent: GroupId) -> Vec<GroupId> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| g.state.attached_to == Some(permanent))
            .filter(|g| {
                self.with_characteristics(g, |c| c.keywords.contains(&KeywordId::UmbraArmor))
            })
            .map(|g| g.id)
            .collect()
    }

    pub(crate) fn has_umbra_armor(&self, permanent: GroupId) -> bool {
        !self.umbras_on(permanent).is_empty()
    }

    pub(crate) fn survives_destruction(
        &mut self,
        permanent: GroupId,
        qty: &Qty,
        can_be_regenerated: bool,
    ) -> bool {
        let Some(state) = self.battlefield.find(permanent).map(|g| g.state.clone()) else {
            return false;
        };
        is_indestructible(&self.keywords_of(&state))
            || can_be_regenerated && self.regenerate_group(permanent, qty)
            || self.consume_shield_counter(permanent, qty)
            || self.save_with_umbra_armor(permanent)
    }

    pub(crate) fn save_with_umbra_armor(&mut self, permanent: GroupId) -> bool {
        let umbras = self.umbras_on(permanent);
        let Some(first) = umbras.first().copied() else {
            return false;
        };
        let Some(qty) = self.battlefield.find(permanent).map(|g| g.qty.clone()) else {
            return false;
        };
        self.modify_battlefield_state(permanent, &qty, |state| {
            state.marked_damage = 0;
            state.deathtouch_damage = false;
        });
        if umbras.len() == 1 {
            self.destroy_umbra(first);
        } else {
            self.umbra_armor_choices.push(permanent);
        }
        true
    }

    fn destroy_umbra(&mut self, umbra: GroupId) {
        if self.survives_destruction(umbra, &Qty::ONE, true) {
            return;
        }
        let Some(state) = self.battlefield.find(umbra).map(|g| g.state.clone()) else {
            return;
        };
        let owner = state.owner.0;
        self.record_battlefield_lki(umbra, state);
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: None,
            object: umbra,
            from: ZoneId::Battlefield,
            to: ZoneId::Graveyard(owner),
            qty: Qty::ONE,
        });
    }

    pub(crate) fn ask_which_umbra(&mut self) -> bool {
        while let Some(permanent) = self.umbra_armor_choices.first().copied() {
            let umbras = self.umbras_on(permanent);
            if let [only] = umbras[..] {
                self.umbra_armor_choices.remove(0);
                self.destroy_umbra(only);
                continue;
            }
            let Some(host) = self
                .battlefield
                .find(permanent)
                .filter(|_| !umbras.is_empty())
            else {
                self.umbra_armor_choices.remove(0);
                continue;
            };
            self.pending_request = Some(DecisionRequest::ChoosePermanent {
                seat: self.effective_controller(host),
                purpose: PermanentPickPurpose::UmbraArmor,
                options: umbras,
                cancellable: false,
                source_name: self.group_name(permanent),
                text: String::new(),
            });
            return true;
        }
        false
    }

    pub(crate) fn answer_which_umbra(&mut self, umbra: GroupId) -> Result<(), DecisionError> {
        self.pending_request = None;
        self.umbra_armor_choices.remove(0);
        self.decision_log
            .push(Decision::ChoosePermanent { choice: umbra });
        self.destroy_umbra(umbra);
        Ok(())
    }

    pub(crate) fn umbra_wearers_first<T>(&self, affected: &mut [T], group: impl Fn(&T) -> GroupId) {
        affected.sort_by_key(|entry| !self.has_umbra_armor(group(entry)));
    }
}
