use crate::continuous::{ContinuousEffectRecord, EffectFilter, EffectId};
use crate::game::Game;
use crate::keyword_costs::mana_part;
use crate::object::{Group, GroupId, ObjectKind, ObjectState, TargetChoice};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::ability::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::cost::Cost;
use mtg_ir::effect::Affected;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;
use mtg_ir::obj_ref::{ObjProperty, ObjRef, Value};
use mtg_ir::replacement::ReplacementKind;
use mtg_ir::zone::ZoneKind;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct KeywordCast {
    pub keyword: KeywordId,
    pub cost: Vec<Cost>,
    #[serde(default)]
    pub sacrifice: Option<Filter>,
}

pub(crate) fn exiled_as_it_leaves_the_stack(spell: &ObjectState) -> bool {
    matches!(
        spell.cast_for,
        Some(
            KeywordId::Flashback
                | KeywordId::JumpStart
                | KeywordId::Aftermath
                | KeywordId::Harmonize
                | KeywordId::BeamMeUp
        )
    )
}

impl KeywordCast {
    pub(crate) fn mana(&self) -> ManaCost {
        mana_part(&self.cost)
    }
}

fn is_priced_at_own_mana_cost(cost: &Cost) -> bool {
    matches!(
        cost,
        Cost::ManaCostOf(ObjRef::Source)
            | Cost::GenericMana(Value::Property {
                of: ObjRef::Source,
                prop: ObjProperty::ManaValue,
            })
    )
}

impl Game {
    pub(crate) fn abilities_in_zone(&self, group: &Group, zone: ZoneId) -> Vec<Cow<'_, Ability>> {
        let ObjectKind::Card(card_id) = &group.state.kind else {
            return Vec::new();
        };
        let mut abilities: Vec<Cow<Ability>> = self
            .catalog
            .peek(card_id)
            .map(|def| {
                let printed = &def.active_face(&group.state).abilities;
                printed.iter().map(Cow::Borrowed).collect()
            })
            .unwrap_or_default();
        self.add_abilities_granted_in_zone(group, zone, &mut abilities);
        for ability in &mut abilities {
            if let Ability::Activated { costs, .. } = ability.as_ref()
                && costs.iter().any(is_priced_at_own_mana_cost)
                && let Ability::Activated { costs, .. } = ability.to_mut()
            {
                self.price_at_own_mana_cost(group, costs);
            }
        }
        abilities
    }

    fn price_at_own_mana_cost(&self, group: &Group, costs: &mut [Cost]) {
        for cost in costs {
            if *cost == Cost::ManaCostOf(ObjRef::Source)
                && let Some(mana) = self
                    .get_card_def(&group.state.kind)
                    .and_then(|def| def.face.mana_cost.clone())
            {
                *cost = Cost::Mana(mana);
            }
            if let Cost::GenericMana(Value::Property {
                of: ObjRef::Source,
                prop: ObjProperty::ManaValue,
            }) = cost
            {
                *cost = Cost::Mana(ManaCost {
                    generic: self.graveyard_card_mana_value(group.id),
                    ..ManaCost::default()
                });
            }
        }
    }

    fn add_abilities_granted_in_zone<'a>(
        &'a self,
        group: &Group,
        zone: ZoneId,
        granted: &mut Vec<Cow<'a, Ability>>,
    ) {
        for record in &self.continuous_effects {
            if group.state.applied_effects.contains(&record.id)
                && let ContinuousModification::AddAbility(ability) = &record.modification
            {
                granted.push(Cow::Borrowed(ability));
            }
        }
        if zone.kind() == ZoneKind::Battlefield || !self.effect_may_give_cards_abilities() {
            return;
        }
        for source in &self.battlefield.groups {
            let controller = self.effective_controller(source);
            for (index, ability) in self.abilities_in_play(source).iter().enumerate() {
                let Ability::Static(grant) = ability else {
                    continue;
                };
                let given: Vec<&Vec<Ability>> = grant
                    .modifications
                    .iter()
                    .filter_map(|modification| match modification {
                        ContinuousModification::CardsHave {
                            zone: only,
                            of_each_player,
                            abilities,
                        } if only.is_none_or(|only| only == zone.kind())
                            && (*of_each_player || group.state.owner.0 == controller) =>
                        {
                            Some(abilities)
                        }
                        _ => None,
                    })
                    .collect();
                if given.is_empty()
                    || grant
                        .condition
                        .as_ref()
                        .is_some_and(|condition| !self.eval_condition(condition, controller))
                    || !self.state_matches_filter(
                        &group.state,
                        &grant.filter,
                        Some(source.id),
                        controller,
                    )
                {
                    continue;
                }
                self.record_static_rule_hit_by_group(source.id, index);
                granted.extend(given.into_iter().flatten().cloned().map(Cow::Owned));
            }
        }
    }

    pub(crate) fn keyword_casts(
        &self,
        group: &Group,
        zone: ZoneId,
        keyword: KeywordId,
    ) -> Vec<KeywordCast> {
        let Some(def) = self.get_card_def(&group.state.kind) else {
            return Vec::new();
        };
        self.keyword_casts_of_face(group, &def.face, zone, keyword)
    }

    /// The ways to cast a card with a keyword as the face `face`, whose mana cost is "its mana
    /// cost" (rule 709.4).
    pub(crate) fn keyword_casts_of_face(
        &self,
        group: &Group,
        face: &CardFace,
        zone: ZoneId,
        keyword: KeywordId,
    ) -> Vec<KeywordCast> {
        if !self.may_have_keyword(keyword) {
            return Vec::new();
        }
        let mut casts: Vec<KeywordCast> = Vec::new();
        for ability in self.abilities_in_zone(group, zone) {
            let Ability::KeywordWith(ability) = ability.as_ref() else {
                continue;
            };
            if ability.kind != keyword {
                continue;
            }
            let cost: Option<Vec<Cost>> = ability
                .cost
                .iter()
                .map(|cost| match cost {
                    Cost::ManaCostOf(ObjRef::Source) => face.mana_cost.clone().map(Cost::Mana),
                    cost => Some(cost.clone()),
                })
                .collect();
            if let Some(cost) = cost {
                let cast = KeywordCast {
                    keyword,
                    cost,
                    sacrifice: None,
                };
                if !casts.contains(&cast) {
                    casts.push(cast);
                }
            }
        }
        casts
    }

    pub(crate) fn graveyard_keyword_casts(
        &self,
        seat: usize,
        card: &Group,
        face: &CardFace,
    ) -> Vec<KeywordCast> {
        let flashback = if face.is_instant() || face.is_sorcery() {
            self.keyword_casts_of_face(card, face, ZoneId::Graveyard(seat), KeywordId::Flashback)
        } else {
            Vec::new()
        };
        flashback
            .into_iter()
            .chain(self.retrace_cast(seat, card, face))
            .chain(self.bestow_from_graveyard(card, face))
            .chain(self.jump_start_cast(seat, card, face))
            .chain(self.aftermath_cast(face))
            .chain(self.escape_casts(seat, card, face))
            .chain(self.blitz_from_graveyard(card))
            .chain(self.disturb_casts(seat, card))
            .chain(self.harmonize_casts(seat, card))
            .chain(self.mayhem_casts(seat, card, face))
            .chain(self.beam_me_up_casts(seat, card, face))
            .chain(self.warp_casts(seat, card, ZoneId::Graveyard(seat)))
            .chain(self.sneak_from_graveyard(seat, card))
            .collect()
    }

    pub(crate) fn exile_spell_cast_from_graveyard(&self, event: &mut PendingEvent) {
        let PendingEvent::ZoneChange {
            object, from, to, ..
        } = event
        else {
            return;
        };
        let leaves_the_stack = *from == ZoneId::Stack
            && self
                .stack
                .find(*object)
                .is_some_and(|spell| exiled_as_it_leaves_the_stack(&spell.state));
        if leaves_the_stack
            || matches!(to, ZoneId::Graveyard(_))
                && *from != ZoneId::Battlefield
                && self
                    .snapshot_object(*object, *from)
                    .is_some_and(|moved| self.is_exiled_instead_of_buried(&moved.state))
        {
            *to = ZoneId::Exile;
        }
    }

    pub(crate) fn is_exiled_instead_of_buried(&self, state: &ObjectState) -> bool {
        self.get_card_def(&state.kind).is_some_and(|def| {
            def.seen_face(state).abilities.iter().any(|ability| {
                matches!(ability, Ability::Static(ability)
                if ability.replacement.as_ref().is_some_and(|replacement| {
                    replacement.is_self
                        && matches!(
                            replacement.kind,
                            ReplacementKind::ZoneChange {
                                from: None,
                                to: ZoneKind::Graveyard,
                                replacement_to: ZoneKind::Exile,
                                ..
                            }
                        )
                }))
            })
        })
    }

    /// Puts a card that has left `from` into its owner's graveyard, or into exile when an effect
    /// says that cards go there instead (rules 614.1a, 614.6). Gives the zone and the object.
    pub(crate) fn bury_card(
        &mut self,
        state: ObjectState,
        qty: Qty,
        from: ZoneId,
    ) -> (ZoneId, GroupId) {
        let owner = state.owner.0;
        let gid = self.gen_group_id();
        let exiled = self.is_exiled_instead_of_buried(&state)
            || crate::replacement::cards_are_exiled_instead_of_buried(self)
                && matches!(state.kind, ObjectKind::Card(_))
                && !state.is_copy;
        let (to, landed) = if exiled {
            let landed = self
                .exile
                .insert(state, qty.clone(), crate::PilePin::Unpinned, gid);
            (ZoneId::Exile, landed)
        } else {
            self.note_graveyard_entry(owner, &state, &qty);
            let landed =
                self.players[owner]
                    .graveyard
                    .push_top(Group::new(gid, qty.clone(), state));
            (ZoneId::Graveyard(owner), landed)
        };
        if from != ZoneId::Stack {
            self.game_events.push(crate::events::GameEvent {
                kind: crate::events::GameEventKind::ZoneChange {
                    object: landed,
                    from,
                    to,
                },
                qty,
            });
        }
        (to, landed)
    }

    pub(crate) fn grant_to_cards(
        &mut self,
        cards: &Affected,
        abilities: &[Ability],
        controller: usize,
        context: &ResolutionContext,
    ) {
        let (chosen, whole_pile): (Vec<GroupId>, bool) = match cards {
            Affected::Filtered(filter) => (
                self.players[controller]
                    .graveyard
                    .iter_top_to_bottom()
                    .filter(|group| {
                        self.state_matches_filter(&group.state, filter, None, controller)
                    })
                    .map(|group| group.id)
                    .collect(),
                true,
            ),
            _ => (
                context
                    .current_targets
                    .iter()
                    .filter_map(|target| match target {
                        TargetChoice::Object(card) => Some(*card),
                        TargetChoice::Player(_) | TargetChoice::Skipped => None,
                    })
                    .collect(),
                false,
            ),
        };
        let timestamp = self.gen_timestamp();
        for ability in abilities {
            let id = self.gen_effect_id();
            self.continuous_effects.push(ContinuousEffectRecord {
                id,
                timestamp,
                source: context.source,
                controller,
                duration: EffectDuration::UntilEndOfTurn,
                modification: ContinuousModification::AddAbility(Box::new(ability.clone())),
                filter: EffectFilter::AppliedObjects,
                condition: None,
            });
            for card in &chosen {
                self.grant_to_card(*card, whole_pile, id);
            }
        }
    }

    fn grant_to_card(&mut self, card: GroupId, whole_pile: bool, effect: EffectId) {
        for seat in 0..self.players.len() {
            let split = self.gen_group_id();
            let graveyard = &mut self.players[seat].graveyard;
            if !whole_pile {
                graveyard.split_first_and_modify(card, split, |state| {
                    state.applied_effects.push(effect);
                });
            } else if let Some(group) = graveyard.find_mut(card) {
                group.state.applied_effects.push(effect);
            }
        }
    }
}
