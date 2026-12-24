use crate::continuous::{ContinuousEffectRecord, EffectFilter};
use crate::game::Game;
use crate::object::{GroupId, ObjectKind, ObjectState, PlayerId};
use crate::resolution::ResolutionContext;
use mtg_ir::ability::{Ability, StaticAbility};
use mtg_ir::card_face::CardFace;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::{KeywordAbility, KeywordId};

const MOST_COPIES_COUNTED: i32 = 32;

impl Game {
    pub(crate) fn abilities_gained_by_spell(
        &self,
        seat: usize,
        card_id: &str,
        face: &CardFace,
    ) -> Vec<(GroupId, Ability)> {
        let colors = face.colors();
        let mut gained = Vec::new();
        let mut collect = |source: GroupId, chosen, grant: &StaticAbility| {
            let gains: Vec<&Vec<Ability>> = grant
                .modifications
                .iter()
                .filter_map(|modification| match modification {
                    ContinuousModification::SpellsCastGain(gains) => Some(gains),
                    _ => None,
                })
                .collect();
            if !gains.is_empty()
                && grant
                    .condition
                    .as_ref()
                    .is_none_or(|condition| self.eval_condition(condition, seat))
                && self.spell_matches(card_id, &grant.filter, face, &colors, true, 0, chosen)
            {
                gained.extend(gains.into_iter().flatten().map(|g| (source, g.clone())));
            }
        };
        for group in &self.battlefield.groups {
            if self.effective_controller(group) != seat {
                continue;
            }
            for ability in &self.abilities_in_play(group) {
                if let Ability::Static(grant) = ability {
                    for _ in 0..group.copies().min(MOST_COPIES_COUNTED) {
                        collect(group.id, group.state.chosen.as_ref(), grant);
                    }
                }
            }
        }
        for group in &self.command.groups {
            if let ObjectKind::Token(emblem) = &group.state.kind
                && emblem.is_emblem
                && group.state.controller.0 == seat
            {
                for ability in &emblem.abilities {
                    if let Ability::Static(grant) = ability {
                        collect(group.id, None, grant);
                    }
                }
            }
        }
        let spell = ObjectState::new_card(card_id, PlayerId(seat));
        for (_, id) in self.next_spell_effects.iter().filter(|(s, _)| *s == seat) {
            let Some(record) = self.continuous_effects.iter().find(|r| r.id == *id) else {
                continue;
            };
            if let ContinuousModification::SpellsCastGain(gains) = &record.modification
                && let EffectFilter::Matching(filter) = &record.filter
                && self.state_matches_filter(&spell, filter, Some(record.source), seat)
            {
                gained.extend(gains.iter().map(|g| (record.source, g.clone())));
            }
        }
        gained
    }

    pub(crate) fn keyword_abilities_of_spell(
        &self,
        seat: usize,
        card_id: &str,
        face: &CardFace,
        keyword: KeywordId,
    ) -> Vec<KeywordAbility> {
        let mut abilities = self.all_keyword_abilities_of_spell(seat, card_id, face);
        abilities.retain(|ability| ability.kind == keyword);
        abilities
    }

    pub(crate) fn all_keyword_abilities_of_spell(
        &self,
        seat: usize,
        card_id: &str,
        face: &CardFace,
    ) -> Vec<KeywordAbility> {
        face.abilities
            .iter()
            .filter(|ability| matches!(ability, Ability::KeywordWith(_)))
            .cloned()
            .chain(
                self.abilities_gained_by_spell(seat, card_id, face)
                    .into_iter()
                    .map(|(_, ability)| ability),
            )
            .filter_map(|ability| match ability {
                Ability::KeywordWith(ability) => Some(ability),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn spell_being_cast_has(
        &self,
        seat: usize,
        spell: &ObjectState,
        keyword: KeywordId,
    ) -> bool {
        let ObjectKind::Card(card_id) = &spell.kind else {
            return false;
        };
        let Some(def) = self.catalog.peek(card_id).filter(|_| !spell.face_down) else {
            return false;
        };
        let face = def.seen_face(spell);
        face.keywords.contains(&keyword)
            || self
                .abilities_gained_by_spell(seat, card_id, face)
                .iter()
                .any(|(_, ability)| *ability == Ability::Keyword(keyword))
    }

    pub(crate) fn give_gained_abilities(&mut self, spell: GroupId, card_id: &str, seat: usize) {
        let Some(state) = self.stack.find(spell).map(|run| run.state.clone()) else {
            return;
        };
        let Some(def) = self.catalog.peek(card_id).filter(|_| !state.face_down) else {
            return;
        };
        let gained = self.abilities_gained_by_spell(seat, card_id, def.seen_face(&state));
        for (source, ability) in gained {
            let modification = match ability {
                Ability::Keyword(keyword) => ContinuousModification::AddKeyword(keyword),
                ability => ContinuousModification::AddAbility(Box::new(ability)),
            };
            self.lock_in_spell_grant(spell, source, seat, modification);
        }
    }

    pub(crate) fn use_up_next_spell_effects(&mut self, card_id: &str, seat: usize) {
        let spell = ObjectState::new_card(card_id, PlayerId(seat));
        let used: Vec<_> = self
            .next_spell_effects
            .iter()
            .filter(|(s, _)| *s == seat)
            .map(|(_, id)| *id)
            .filter(|id| {
                self.continuous_effects
                    .iter()
                    .find(|record| record.id == *id)
                    .is_none_or(|record| match &record.filter {
                        EffectFilter::Matching(filter) => {
                            self.state_matches_filter(&spell, filter, Some(record.source), seat)
                        }
                        EffectFilter::AppliedObjects => true,
                    })
            })
            .collect();
        if !used.is_empty() {
            self.next_spell_effects.retain(|(_, id)| !used.contains(id));
            self.continuous_effects.retain(|e| !used.contains(&e.id));
        }
    }

    pub(crate) fn next_spell_gets(
        &mut self,
        controller: usize,
        context: &ResolutionContext,
        filter: Filter,
        modification: ContinuousModification,
    ) {
        let id = self.gen_effect_id();
        let timestamp = self.gen_timestamp();
        self.continuous_effects.push(ContinuousEffectRecord {
            id,
            timestamp,
            source: context.source,
            controller,
            duration: EffectDuration::UntilEndOfTurn,
            modification,
            filter: EffectFilter::Matching(Filter::And(vec![
                filter,
                Filter::ControlledByPlayer(controller),
            ])),
            condition: None,
        });
        self.next_spell_effects.push((controller, id));
    }
}
