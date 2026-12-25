use crate::ability_text::Asker;
use crate::decision::{Decision, DecisionError, DecisionRequest, PermanentPickPurpose};
use crate::game::{DecisionOutcome, Game, PendingCast};
use crate::object::GroupId;
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::ability::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::keyword::{KeywordId, KeywordQuality};
use mtg_ir::mana::ManaCost;

impl PendingCast {
    pub(crate) fn makes_an_offering(&self) -> bool {
        self.optional
            .iter()
            .flatten()
            .any(|paid| paid.keyword == KeywordId::Offering)
    }
}

impl Game {
    pub(crate) fn permanents_to_offer(
        &self,
        seat: usize,
        spell: GroupId,
        face: &CardFace,
    ) -> Vec<(GroupId, ManaCost)> {
        face.abilities
            .iter()
            .filter_map(|ability| match ability {
                Ability::KeywordWith(ability) if ability.kind == KeywordId::Offering => {
                    match &ability.quality {
                        Some(KeywordQuality::Filter(filter)) => Some(filter),
                        _ => None,
                    }
                }
                _ => None,
            })
            .flat_map(|filter| self.sacrifice_options(seat, spell, filter))
            .map(|(id, _)| (id, self.mana_cost_of_offered(id)))
            .collect()
    }

    fn mana_cost_of_offered(&self, permanent: GroupId) -> ManaCost {
        self.battlefield
            .find(permanent)
            .and_then(|group| self.with_characteristics(group, |c| c.mana_cost.clone()))
            .unwrap_or_default()
    }

    pub(crate) fn less_the_sacrifice(&self, pending: &PendingCast, cost: ManaCost) -> ManaCost {
        let cost = self.less_the_emerged(pending, cost);
        match pending.offered {
            Some(offered) => cost.reduce(&self.mana_cost_of_offered(offered)),
            None => cost,
        }
    }

    pub(crate) fn affordable_offerings(
        &self,
        pending: &PendingCast,
        face: &CardFace,
    ) -> Vec<GroupId> {
        self.permanents_to_offer(pending.seat, pending.spell_group_id, face)
            .into_iter()
            .map(|(id, _)| id)
            .filter(|id| pending.emerged_from != Some(*id))
            .filter(|id| {
                let form = PendingCast {
                    offered: Some(*id),
                    ..pending.clone()
                };
                self.pending_spell_cost(&form, 0)
                    .is_some_and(|cost| self.can_afford_pending(&form, &cost))
            })
            .collect()
    }

    pub(crate) fn offering_request(
        &self,
        pending: &PendingCast,
        face: &CardFace,
        asker: Asker,
        cancellable: bool,
    ) -> Option<DecisionRequest> {
        (pending.makes_an_offering() && pending.offered.is_none()).then(|| {
            DecisionRequest::ChoosePermanent {
                seat: pending.seat,
                purpose: PermanentPickPurpose::Offering,
                options: self.affordable_offerings(pending, face),
                cancellable,
                source_name: asker.source_name,
                text: asker.text,
            }
        })
    }

    pub(crate) fn is_choosing_a_sacrifice_to_cast(&self) -> bool {
        matches!(
            self.pending_request,
            Some(DecisionRequest::ChoosePermanent {
                purpose: PermanentPickPurpose::Offering | PermanentPickPurpose::Emerge,
                ..
            })
        )
    }

    pub(crate) fn apply_offering(
        &mut self,
        choice: GroupId,
    ) -> Result<DecisionOutcome, DecisionError> {
        let Some(DecisionRequest::ChoosePermanent {
            seat,
            options,
            purpose,
            ..
        }) = &self.pending_request
        else {
            return Err(DecisionError::InvalidDecision(
                "No permanent choice is pending".into(),
            ));
        };
        let seat = *seat;
        let emerges = *purpose == PermanentPickPurpose::Emerge;
        if !options.contains(&choice) {
            return Err(DecisionError::InvalidDecision(
                "That permanent cannot be chosen".into(),
            ));
        }
        let sacrificed = self.split_and_pin_one(ZoneId::Battlefield, choice);
        if let Some(pending) = self.pending_cast.as_mut() {
            if emerges {
                pending.emerged_from = sacrificed;
            } else {
                pending.offered = sacrificed;
            }
        }
        let outcome = self.advance_cast(seat)?;
        self.decision_log.push(Decision::ChoosePermanent { choice });
        Ok(outcome)
    }

    pub(crate) fn sacrifice_offering(&mut self) {
        if let Some(offered) = self.pending_cast.as_ref().and_then(|cast| cast.offered) {
            self.sacrifice_permanent(offered, &Qty::ONE);
        }
    }
}
