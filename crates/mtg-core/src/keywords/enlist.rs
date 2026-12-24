use crate::decision::{Decision, DecisionError, DecisionRequest, PermanentPickPurpose};
use crate::events::{GameEvent, GameEventKind, TriggerContext};
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::triggers::PendingTrigger;
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{ObjProperty, ObjRef, Value};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Enlister {
    creature: GroupId,
    ability_index: usize,
    copies: Qty,
}

fn trigger() -> TriggeredAbility {
    super::event_trigger(
        EventPattern::KeywordDone {
            keyword: KeywordId::Enlist,
            filter: Filter::SelfRef,
            other: None,
        },
        vec![Effect::PumpByValue {
            affected: Affected::Ref(ObjRef::Source),
            power: Value::Property {
                of: ObjRef::Triggering,
                prop: ObjProperty::Power,
            },
            toughness: Value::Fixed(Qty::ZERO),
        }],
    )
}

impl Game {
    pub(crate) fn ask_enlist_attackers(&mut self) {
        let mut enlisters = Vec::new();
        for attack in &self.attacks {
            let Some(group) = self.battlefield.find(attack.attacker_group) else {
                continue;
            };
            self.with_characteristics(group, |c| {
                for (ability_index, entry) in c.abilities.iter().enumerate() {
                    if !super::is_keyword(&entry.ability, KeywordId::Enlist) {
                        continue;
                    }
                    for _ in 0..entry.copies.max(1) {
                        enlisters.push(Enlister {
                            creature: group.id,
                            ability_index,
                            copies: group.qty.clone(),
                        });
                    }
                }
            });
        }
        self.enlisters = enlisters;
        self.ask_next_enlister();
    }

    fn ask_next_enlister(&mut self) {
        while let Some(next) = self.enlisters.first() {
            let asker = next.creature;
            let known = self.battlefield.find(asker).is_some();
            let options = if known {
                self.creatures_to_enlist()
            } else {
                Vec::new()
            };
            if options.is_empty() {
                self.enlisters.remove(0);
                continue;
            }
            self.pending_request = Some(DecisionRequest::ChoosePermanent {
                seat: self.active_player,
                purpose: PermanentPickPurpose::Enlist { by: asker },
                options,
                cancellable: true,
                source_name: self.group_name(asker),
                text: String::new(),
            });
            return;
        }
    }

    fn creatures_to_enlist(&self) -> Vec<GroupId> {
        self.battlefield
            .groups
            .iter()
            .filter(|group| !self.attacks.iter().any(|a| a.attacker_group == group.id))
            .filter(|group| {
                self.with_characteristics(group, |c| {
                    c.controller == self.active_player && c.card_types.contains(&CardType::Creature)
                })
            })
            .filter(|group| self.can_pay_tap_cost(group))
            .map(|group| group.id)
            .collect()
    }

    pub(crate) fn answer_enlist(&mut self, enlisted: GroupId) -> Result<(), DecisionError> {
        let Some(asked) = self.enlisters.first().cloned() else {
            return Err(DecisionError::InvalidDecision(
                "No creature is enlisting".into(),
            ));
        };
        let enlister = self
            .split_and_pin_one(ZoneId::Battlefield, asked.creature)
            .ok_or(DecisionError::ObjectNotFound(asked.creature.0))?;
        self.pending_request = None;
        self.decision_log
            .push(Decision::ChoosePermanent { choice: enlisted });
        self.enlisters.remove(0);
        if enlister != asked.creature {
            let later: Vec<Enlister> = self
                .enlisters
                .iter_mut()
                .filter(|other| other.creature == asked.creature)
                .map(|other| {
                    other.copies = &other.copies - &Qty::ONE;
                    Enlister {
                        creature: enlister,
                        copies: Qty::ONE,
                        ..other.clone()
                    }
                })
                .collect();
            self.enlisters.splice(0..0, later);
            let rest = Enlister {
                copies: &asked.copies - &Qty::ONE,
                ..asked.clone()
            };
            if rest.copies.is_positive() {
                self.enlisters.push(rest);
            }
        }
        if let Some(tapped) =
            self.modify_battlefield_state(enlisted, &Qty::ONE, |state| state.tapped = true)
        {
            self.emit_becomes_tapped(tapped, Qty::ONE);
            self.enlisted(enlister, asked.ability_index, tapped);
        }
        self.ask_next_enlister();
        Ok(())
    }

    fn enlisted(&mut self, enlister: GroupId, ability_index: usize, tapped: GroupId) {
        let source_snapshot = self.snapshot_object(enlister, ZoneId::Battlefield);
        let source_card_id =
            source_snapshot
                .as_ref()
                .and_then(|snapshot| match &snapshot.state.kind {
                    crate::object::ObjectKind::Card(id) => Some(id.clone()),
                    _ => None,
                });
        self.pending_triggers.push(PendingTrigger {
            source_group_id: enlister,
            source_card_id,
            source_snapshot: source_snapshot.map(Box::new),
            ability_index,
            ability: trigger(),
            controller: self.active_player,
            trigger_context: TriggerContext {
                triggering_object: self
                    .snapshot_object(tapped, ZoneId::Battlefield)
                    .map(Box::new),
                ..Default::default()
            },
            qty: Qty::ONE,
            ordered: false,
            x_value: None,
            granter: None,
            copy_link: None,
        });
        self.game_events.push(GameEvent {
            kind: GameEventKind::KeywordDone {
                keyword: KeywordId::Enlist,
                object: enlister,
                other: Some(tapped),
            },
            qty: Qty::ONE,
        });
    }

    pub(super) fn decline_to_enlist(&mut self) -> bool {
        if self.enlisters.is_empty() {
            return false;
        }
        self.enlisters.remove(0);
        self.pending_request = None;
        self.decision_log.push(Decision::CancelCast);
        self.ask_next_enlister();
        true
    }
}

pub(super) fn enlists(trigger_of: &Ability) -> bool {
    matches!(trigger_of, Ability::Triggered(found) if *found == trigger())
}
