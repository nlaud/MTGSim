use crate::ability_text::Asker;
use crate::decision::{DecisionError, DecisionRequest, HandCardsPurpose};
use crate::game::{DecisionOutcome, Game, PendingCast};
use crate::keywords::Source;
use crate::object::{Group, GroupId, ObjectKind};
use mtg_ir::ability::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::keyword::{KeywordId, KeywordQuality};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SplicedCard {
    pub card_id: String,
    pub name: String,
    pub cost: Vec<Cost>,
}

impl Game {
    pub(crate) fn spliced_text(&self, spliced: &[SplicedCard]) -> Vec<Effect> {
        spliced
            .iter()
            .filter_map(|card| self.catalog.peek(&card.card_id))
            .flat_map(|def| {
                std::iter::once(Effect::NextCardText)
                    .chain(def.face.spell_effects().into_iter().cloned())
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    fn splice_cost_onto(
        &self,
        card: &Group,
        spell_id: &str,
        spell_face: &CardFace,
    ) -> Option<SplicedCard> {
        let ObjectKind::Card(card_id) = &card.state.kind else {
            return None;
        };
        let def = self.catalog.peek(card_id)?;
        let colors = spell_face.colors();
        def.face.abilities.iter().find_map(|ability| match ability {
            Ability::KeywordWith(ability) if ability.kind == KeywordId::Splice => {
                let Some(KeywordQuality::Filter(filter)) = &ability.quality else {
                    return None;
                };
                self.spell_matches(spell_id, filter, spell_face, &colors, true, 0, None)
                    .then(|| SplicedCard {
                        card_id: card_id.clone(),
                        name: def.face.name.clone(),
                        cost: ability.cost.clone(),
                    })
            }
            _ => None,
        })
    }

    fn can_splice(&self, pending: &PendingCast, spliced: &[SplicedCard]) -> bool {
        let source = Source::object(pending.spell_group_id);
        let choosable = self.spliced_text(spliced).iter().all(|effect| {
            let targets: Vec<_> = effect.targets_for_modes(&[]).into_iter().cloned().collect();
            self.targets_choosable(pending.seat, Some(source), &targets)
        });
        let form = PendingCast {
            spliced: Some(spliced.to_vec()),
            ..pending.clone()
        };
        choosable
            && self.pending_spell_cost(&form, 0).is_some_and(|cost| {
                self.can_afford_pending(&form, &cost)
                    && self.can_pay_queued_costs(
                        form.seat,
                        form.spell_group_id,
                        &form.chosen_queued_costs(),
                        &cost,
                    )
            })
    }

    pub(crate) fn splice_request(
        &self,
        pending: &PendingCast,
        spell_id: &str,
        face: &CardFace,
        asker: Asker,
        cancellable: bool,
    ) -> Option<DecisionRequest> {
        if pending.spliced.is_some() || pending.face_down || pending.mutate {
            return None;
        }
        let mut options = Vec::new();
        let mut copies = 0;
        for card in &self.players[pending.seat].hand.groups {
            let held = card.copies() - i32::from(card.id == pending.spell_group_id);
            if held > 0
                && let Some(spliced) = self.splice_cost_onto(card, spell_id, face)
                && self.can_splice(pending, &[spliced])
            {
                options.push(card.id);
                copies += held as u32;
            }
        }
        (!options.is_empty()).then_some(DecisionRequest::ChooseHandCards {
            seat: pending.seat,
            object: pending.spell_group_id,
            options,
            min: 0,
            max: Some(copies),
            purpose: HandCardsPurpose::Splice,
            cancellable,
            source_name: asker.source_name,
            text: asker.text,
        })
    }

    fn spliced_cards(
        &self,
        pending: &PendingCast,
        chosen: &[GroupId],
    ) -> Result<Vec<SplicedCard>, DecisionError> {
        let wrong = |why: &str| DecisionError::InvalidDecision(why.to_string());
        let hand = &self.players[pending.seat].hand;
        let own_pile = chosen
            .iter()
            .filter(|id| **id == pending.spell_group_id)
            .count();
        if own_pile > 0
            && hand
                .find(pending.spell_group_id)
                .is_none_or(|pile| own_pile >= pile.copies() as usize)
        {
            return Err(wrong("A card cannot be spliced onto itself"));
        }
        let (spell_id, _) = self.find_cast_spell_info(
            pending.seat,
            pending.spell_group_id,
            pending.from_graveyard,
        )?;
        let def = self
            .catalog
            .peek(&spell_id)
            .ok_or(DecisionError::ObjectNotFound(pending.spell_group_id.0))?;
        let face = Self::cast_active_face(def, pending);
        let spliced: Vec<SplicedCard> = chosen
            .iter()
            .filter_map(|id| hand.find(*id))
            .filter_map(|card| self.splice_cost_onto(card, &spell_id, face))
            .collect();
        if spliced.len() == chosen.len()
            && (spliced.is_empty() || self.can_splice(pending, &spliced))
        {
            Ok(spliced)
        } else {
            Err(wrong("Those cards cannot be spliced together"))
        }
    }

    pub(crate) fn cards_to_splice(&self) -> Vec<GroupId> {
        let (Some(pending), Some(DecisionRequest::ChooseHandCards { seat, options, .. })) =
            (&self.pending_cast, &self.pending_request)
        else {
            return Vec::new();
        };
        let mut chosen = Vec::new();
        for id in options {
            for _ in 0..self.copies_in_hand(*seat, *id) {
                chosen.push(*id);
                if self.spliced_cards(pending, &chosen).is_err() {
                    chosen.pop();
                    break;
                }
            }
        }
        chosen
    }

    pub(crate) fn finish_splice(
        &mut self,
        seat: usize,
        chosen: &[GroupId],
    ) -> Result<DecisionOutcome, DecisionError> {
        let pending = self
            .pending_cast
            .clone()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;
        let spliced = self.spliced_cards(&pending, chosen)?;
        self.reveal_hand_cards(seat, chosen);
        self.pending_cast = Some(PendingCast {
            spliced: Some(spliced),
            ..pending
        });
        self.advance_cast(seat)
    }
}
