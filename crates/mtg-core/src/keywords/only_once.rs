use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectState};
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::ability::{Ability, ActivationRestriction};
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::cost::Cost;
use mtg_ir::keyword::KeywordId;

impl Game {
    pub(crate) fn note_permanents_entered(&mut self, events: &[GameEvent]) {
        if !self.decks_name_power_up && !self.text_of_added_tokens.has_keyword(KeywordId::PowerUp) {
            return;
        }
        for event in events {
            if let GameEventKind::ZoneChange {
                object,
                to: ZoneId::Battlefield,
                ..
            } = &event.kind
                && let Some(group) = self.battlefield.find_mut(*object)
            {
                group.state.entered_this_turn = true;
            }
        }
    }

    pub(crate) fn reduce_power_up(
        &self,
        permanent: &Group,
        keyword: Option<KeywordId>,
        costs: &mut [Cost],
    ) {
        if keyword != Some(KeywordId::PowerUp) || !permanent.state.entered_this_turn {
            return;
        }
        let Some(own) = self.with_characteristics(permanent, |chars| chars.mana_cost.clone())
        else {
            return;
        };
        for cost in costs {
            if let Cost::Mana(mana) = cost {
                *mana = mana.reduce(&own);
            }
        }
    }

    pub(crate) fn note_only_once(
        &mut self,
        ability: &Ability,
        index: usize,
        source: &mut ObjectState,
        seat: usize,
    ) {
        let Ability::Activated {
            restrictions,
            keyword,
            ..
        } = ability
        else {
            return;
        };
        if restrictions.contains(&ActivationRestriction::OnlyOnce) {
            *source.only_once_used.entry(index).or_insert(0) += 1;
        }
        if *keyword == Some(KeywordId::Exhaust) {
            self.tally_mut(seat).exhaust_abilities += 1;
        }
    }

    pub(crate) fn emit_keyword_mana_ability(
        &mut self,
        seat: usize,
        ability: &Ability,
        source: GroupId,
        qty: &Qty,
    ) {
        if let Ability::Activated {
            keyword: Some(keyword @ (KeywordId::Exhaust | KeywordId::PowerUp)),
            ..
        } = ability
        {
            self.game_events.push(GameEvent {
                kind: GameEventKind::AbilityActivated {
                    source,
                    is_mana: true,
                    player: seat,
                    keyword: Some(*keyword),
                },
                qty: qty.clone(),
            });
        }
    }

    pub(crate) fn is_used_up(
        &self,
        seat: usize,
        group: &Group,
        index: usize,
        restrictions: &[ActivationRestriction],
        keyword: Option<KeywordId>,
    ) -> bool {
        let Some(used) = group.state.only_once_used.get(&index) else {
            return false;
        };
        restrictions.contains(&ActivationRestriction::OnlyOnce)
            && *used > keyword.map_or(0, |keyword| self.more_activations(seat, group, keyword))
    }

    fn more_activations(&self, seat: usize, group: &Group, keyword: KeywordId) -> u32 {
        let mut more = 0u32;
        for source in &self.battlefield.groups {
            let controller = self.effective_controller(source);
            if controller != seat {
                continue;
            }
            for (index, ability) in self.abilities_in_play(source).iter().enumerate() {
                let Ability::Static(change) = ability else {
                    continue;
                };
                let times = change.modifications.iter().find_map(|change| match change {
                    ContinuousModification::ActivateAgain {
                        keyword: only,
                        more,
                    } if *only == keyword => Some(more.unwrap_or(u32::MAX)),
                    _ => None,
                });
                let Some(times) = times else {
                    continue;
                };
                let holds = change
                    .condition
                    .as_ref()
                    .is_none_or(|condition| self.eval_condition(condition, controller));
                let copies = self.static_copies_on(group, &change.filter, source, controller);
                if holds && copies > 0 {
                    self.record_static_rule_hit_by_group(source.id, index);
                    more = more.saturating_add(times.saturating_mul(copies));
                }
            }
        }
        more
    }
}
