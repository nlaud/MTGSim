use crate::decision::{DecisionRequest, GraveyardCardsPurpose};
use crate::game::Game;
use crate::keyword_costs::{KeywordCostAnswers, KeywordCostPayer};
use crate::object::{ExileLink, GroupId};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::filter::Filter;

fn total(permanents: &[(GroupId, Qty)]) -> u32 {
    permanents
        .iter()
        .fold(Qty::ZERO, |sum, (_, qty)| &sum + qty)
        .to_usize()
        .and_then(|sum| u32::try_from(sum).ok())
        .unwrap_or(u32::MAX)
}

impl Game {
    fn craft_permanents(
        &self,
        seat: usize,
        source: GroupId,
        materials: &Filter,
    ) -> Vec<(GroupId, Qty)> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| {
                self.effective_controller(g) == seat
                    && self.matches_filter_static(g, materials, seat)
            })
            .filter_map(|g| {
                let others = if g.id == source {
                    &g.qty - &Qty::ONE
                } else {
                    g.qty.clone()
                };
                others.is_positive().then_some((g.id, others))
            })
            .collect()
    }

    fn craft_cards(&self, seat: usize, source: GroupId, materials: &Filter) -> Vec<GroupId> {
        self.exile_cost_options(seat, source, materials)
            .into_iter()
            .flat_map(|id| {
                let copies = self.players[seat]
                    .graveyard
                    .find(id)
                    .and_then(|group| group.qty.to_usize())
                    .unwrap_or(1);
                std::iter::repeat_n(id, copies)
            })
            .collect()
    }

    pub(crate) fn has_craft_materials(
        &self,
        seat: usize,
        source: GroupId,
        materials: &Filter,
        min: u32,
    ) -> bool {
        let permanents = total(&self.craft_permanents(seat, source, materials));
        permanents >= min
            || self.craft_cards(seat, source, materials).len() >= (min - permanents) as usize
    }

    pub(crate) fn next_craft_question(
        &self,
        payer: &KeywordCostPayer,
        answers: &mut KeywordCostAnswers,
        materials: &Filter,
        min: u32,
        max: Option<u32>,
    ) -> Option<DecisionRequest> {
        let mut cards = self.craft_cards(payer.seat, payer.asking, materials);
        let in_graveyard = u32::try_from(cards.len()).unwrap_or(u32::MAX);
        if answers.sacrifices.is_none() {
            let permanents = self.craft_permanents(payer.seat, payer.asking, materials);
            let on_battlefield = total(&permanents);
            if on_battlefield == 0
                || (cards.is_empty() && (max == Some(on_battlefield) || min == on_battlefield))
            {
                answers.sacrifices = Some(permanents);
            } else {
                return Some(DecisionRequest::ChooseSacrifice {
                    seat: payer.seat,
                    filter: materials.clone(),
                    count: Qty::from(u64::from(
                        max.map_or(on_battlefield, |max| max.min(on_battlefield)),
                    )),
                    up_to: true,
                    materials_at_least: Some(min.saturating_sub(in_graveyard)),
                    options: permanents,
                    cancellable: payer.cancellable,
                    source_name: payer.asker.source_name.clone(),
                    text: payer.asker.text.clone(),
                });
            }
        }
        if answers.cards.is_some() {
            return None;
        }
        let taken = answers.sacrifices.as_deref().map_or(0, total);
        let least = min.saturating_sub(taken);
        let most = max.map(|max| max.saturating_sub(taken));
        if most == Some(0) || cards.is_empty() {
            answers.cards = Some(Vec::new());
            return None;
        }
        if least == in_graveyard {
            answers.cards = Some(cards);
            return None;
        }
        cards.dedup();
        Some(DecisionRequest::ChooseGraveyardCards {
            seat: payer.seat,
            object: payer.asking,
            options: cards,
            max: most,
            min_mana_value: 0,
            min_cards: least,
            cost: true,
            purpose: GraveyardCardsPurpose::Exile,
            cancellable: payer.cancellable,
            source_name: payer.asker.source_name.clone(),
            text: payer.asker.text.clone(),
        })
    }

    pub(crate) fn exile_for_craft(
        &mut self,
        seat: usize,
        source: GroupId,
        materials: &KeywordCostAnswers,
    ) {
        let link = ExileLink {
            source,
            grant: None,
            copy: None,
        };
        let permanents = materials.sacrifices.iter().flatten();
        let mut leaving: Vec<(GroupId, Qty, crate::object::ObjectState)> = permanents
            .chain(std::iter::once(&(source, Qty::ONE)))
            .filter_map(|(id, qty)| {
                let group = self.battlefield.find(*id)?;
                Some((*id, qty.clone(), group.state.clone()))
            })
            .collect();
        self.record_leaving_together(&leaving);
        let itself = leaving.pop();
        let cards = materials.cards.iter().flatten();
        let from_graveyard = cards.map(|id| (*id, Qty::ONE, ZoneId::Graveyard(seat)));
        let exiled: Vec<(GroupId, Qty, ZoneId)> = leaving
            .into_iter()
            .map(|(id, qty, _)| (id, qty, ZoneId::Battlefield))
            .chain(from_graveyard)
            .collect();
        for (object, qty, from) in exiled {
            self.replacement_exiles.push((object, link));
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                under: None,
                object,
                from,
                to: ZoneId::Exile,
                qty,
            });
        }
        if let Some((object, qty, _)) = itself {
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                under: None,
                object,
                from: ZoneId::Battlefield,
                to: ZoneId::Exile,
                qty,
            });
        }
        self.release_held_replacements();
    }

    pub(crate) fn return_crafted(&mut self, context: &ResolutionContext) {
        let source = context.source_permanent();
        let Some((ZoneId::Exile, card)) = self.lki.moved_to(source) else {
            return;
        };
        let Some(state) = self.exile.find(card).map(|group| group.state.clone()) else {
            return;
        };
        if !self.card_can_enter_battlefield(&state, true) {
            return;
        }
        self.enters_transformed = true;
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: Some(state.owner.0),
            object: card,
            from: ZoneId::Exile,
            to: ZoneId::Battlefield,
            qty: Qty::ONE,
        });
        self.enters_transformed = false;
        if let Some((ZoneId::Battlefield, landed)) = self.lki.moved_to(card) {
            self.follow_exile_link(source, landed);
        }
    }
}
