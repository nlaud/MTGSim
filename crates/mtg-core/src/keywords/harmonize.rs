use crate::ability_text::Asker;
use crate::card_abilities::KeywordCast;
use crate::decision::{Decision, DecisionError, DecisionRequest, PermanentPickPurpose};
use crate::game::{DecisionOutcome, Game, PendingCast};
use crate::object::{Group, GroupId};
use crate::zone::ZoneId;
use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Harmonized {
    Alone,
    With(GroupId),
    Tapped { power: u32 },
}

impl PendingCast {
    fn chooses_what_harmonizes(&self) -> bool {
        self.harmonized.is_none()
            && self
                .keyword_cast
                .as_ref()
                .is_some_and(|cast| cast.keyword == KeywordId::Harmonize)
    }
}

impl Game {
    pub(crate) fn harmonize_casts(&self, seat: usize, card: &Group) -> Vec<KeywordCast> {
        if !self.may_have_keyword(KeywordId::Harmonize) {
            return Vec::new();
        }
        self.keyword_casts(card, ZoneId::Graveyard(seat), KeywordId::Harmonize)
    }

    fn power_to_harmonize(&self, creature: GroupId) -> u32 {
        self.battlefield.find(creature).map_or(0, |group| {
            self.with_characteristics(group, |c| {
                u32::try_from(c.power.unwrap_or(0).max(0)).unwrap_or(0)
            })
        })
    }

    pub(crate) fn less_the_harmonized(&self, pending: &PendingCast, cost: ManaCost) -> ManaCost {
        let power = match pending.harmonized {
            None | Some(Harmonized::Alone) => return cost,
            Some(Harmonized::With(creature)) => self.power_to_harmonize(creature),
            Some(Harmonized::Tapped { power }) => power,
        };
        cost.reduce(&ManaCost {
            generic: power,
            ..ManaCost::default()
        })
    }

    fn can_harmonize_as(&self, pending: &PendingCast, harmonized: Harmonized) -> bool {
        let form = PendingCast {
            harmonized: Some(harmonized),
            ..pending.clone()
        };
        self.pending_spell_cost(&form, 0)
            .is_some_and(|cost| self.can_afford_pending(&form, &cost))
    }

    pub(crate) fn creatures_to_harmonize(&self, pending: &PendingCast) -> Vec<GroupId> {
        if !pending.chooses_what_harmonizes() {
            return Vec::new();
        }
        self.battlefield
            .groups
            .iter()
            .filter(|group| !group.state.tapped)
            .filter(|group| self.effective_controller(group) == pending.seat)
            .filter(|group| {
                self.with_characteristics(group, |c| c.card_types.contains(&CardType::Creature))
            })
            .map(|group| group.id)
            .filter(|creature| self.can_harmonize_as(pending, Harmonized::With(*creature)))
            .collect()
    }

    pub(crate) fn can_harmonize(&self, seat: usize, card: GroupId, face: &CardFace) -> bool {
        self.players[seat]
            .graveyard
            .find(card)
            .into_iter()
            .flat_map(|buried| self.harmonize_casts(seat, buried))
            .any(|cast| {
                let form = PendingCast {
                    from_graveyard: true,
                    keyword_cast: Some(cast),
                    ..PendingCast::new(seat, card)
                };
                self.spell_targets_choosable(seat, card, face, Some(KeywordId::Harmonize))
                    && !self.creatures_to_harmonize(&form).is_empty()
            })
    }

    pub(crate) fn harmonize_request(
        &self,
        pending: &PendingCast,
        asker: Asker,
    ) -> Option<DecisionRequest> {
        let options = self.creatures_to_harmonize(pending);
        (!options.is_empty()).then(|| DecisionRequest::ChoosePermanent {
            seat: pending.seat,
            purpose: PermanentPickPurpose::Harmonize {
                may_decline: self.can_harmonize_as(pending, Harmonized::Alone),
            },
            options,
            cancellable: true,
            source_name: asker.source_name,
            text: asker.text,
        })
    }

    pub(crate) fn is_choosing_what_harmonizes(&self) -> bool {
        matches!(
            self.pending_request,
            Some(DecisionRequest::ChoosePermanent {
                purpose: PermanentPickPurpose::Harmonize { .. },
                ..
            })
        )
    }

    pub(crate) fn may_harmonize_alone(&self) -> bool {
        matches!(
            self.pending_request,
            Some(DecisionRequest::ChoosePermanent {
                purpose: PermanentPickPurpose::Harmonize { may_decline: true },
                ..
            })
        )
    }

    pub(crate) fn apply_harmonize(
        &mut self,
        choice: Option<GroupId>,
    ) -> Result<DecisionOutcome, DecisionError> {
        let Some(DecisionRequest::ChoosePermanent { seat, options, .. }) = &self.pending_request
        else {
            return Err(DecisionError::InvalidDecision(
                "No permanent choice is pending".into(),
            ));
        };
        let seat = *seat;
        if choice.is_some_and(|choice| !options.contains(&choice)) {
            return Err(DecisionError::InvalidDecision(
                "That permanent cannot be chosen".into(),
            ));
        }
        let harmonized = choice
            .and_then(|choice| self.split_and_pin_one(ZoneId::Battlefield, choice))
            .map_or(Harmonized::Alone, Harmonized::With);
        if let Some(pending) = self.pending_cast.as_mut() {
            pending.harmonized = Some(harmonized);
        }
        let outcome = self.advance_cast(seat)?;
        self.decision_log
            .push(
                choice.map_or(Decision::CancelCast, |choice| Decision::ChoosePermanent {
                    choice,
                }),
            );
        Ok(outcome)
    }

    pub(crate) fn tap_to_harmonize(&mut self) {
        let Some(Harmonized::With(creature)) = self
            .pending_cast
            .as_ref()
            .and_then(|pending| pending.harmonized)
        else {
            return;
        };
        let power = self.power_to_harmonize(creature);
        self.tap_one(creature);
        if let Some(pending) = self.pending_cast.as_mut() {
            pending.harmonized = Some(Harmonized::Tapped { power });
        }
    }
}
