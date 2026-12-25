use crate::decision::{Decision, DecisionError};
use crate::game::{DecisionOutcome, Game};
use crate::mana_payment::{ManaSource, Pip, SourceMana, pips_of, without_pip};
use crate::object::{Group, GroupId, ObjectState};
use crate::qty::Qty;
use mtg_ir::card_type::CardType;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::{ManaColor, ManaCost};

#[derive(Clone, Copy)]
struct TapsToPay {
    convoke: bool,
    improvise: bool,
}

impl Game {
    fn taps_to_pay(&self, seat: usize, spell: Option<&ObjectState>) -> TapsToPay {
        let has =
            |keyword| spell.is_some_and(|spell| self.spell_being_cast_has(seat, spell, keyword));
        TapsToPay {
            convoke: has(KeywordId::Convoke),
            improvise: has(KeywordId::Improvise),
        }
    }

    fn mana_paid_by_tapping(
        &self,
        seat: usize,
        taps: TapsToPay,
        group: &Group,
    ) -> Option<Vec<ManaColor>> {
        if group.state.tapped || self.effective_controller(group) != seat {
            return None;
        }
        self.with_characteristics(group, |c| {
            if taps.convoke && c.card_types.contains(&CardType::Creature) {
                Some(
                    c.colors
                        .iter()
                        .map(|color| ManaColor::from(*color))
                        .collect(),
                )
            } else {
                (taps.improvise && c.card_types.contains(&CardType::Artifact)).then(Vec::new)
            }
        })
    }

    pub(crate) fn add_convoke_sources(
        &self,
        seat: usize,
        spell: Option<&ObjectState>,
        sources: &mut Vec<ManaSource>,
    ) {
        let taps = self.taps_to_pay(seat, spell);
        if !taps.convoke && !taps.improvise {
            return;
        }
        for group in &self.battlefield.groups {
            let Some(colors) = self.mana_paid_by_tapping(seat, taps, group) else {
                continue;
            };
            if let Some(source) = sources.iter_mut().find(|source| source.group == group.id) {
                if source.adds_one_mana() {
                    source.allow_convoke(colors);
                }
                continue;
            }
            sources.push(ManaSource {
                group: group.id,
                qty: group.qty.clone(),
                mana: SourceMana::Choice {
                    amount: 1,
                    options: colors.clone(),
                },
                limits: Vec::new(),
                keep_untapped: true,
                snow: false,
                convoke: Some(colors),
            });
        }
    }

    pub(crate) fn convoke_options(
        &self,
        seat: usize,
        spell: Option<&ObjectState>,
        cost: &ManaCost,
    ) -> Vec<GroupId> {
        let taps = self.taps_to_pay(seat, spell);
        if !taps.convoke && !taps.improvise {
            return Vec::new();
        }
        let pips = pips_of(cost);
        self.battlefield
            .groups
            .iter()
            .filter(|group| {
                self.mana_paid_by_tapping(seat, taps, group)
                    .is_some_and(|colors| pips.iter().any(|pip| pip.payable_by_convoke(&colors)))
            })
            .map(|group| group.id)
            .collect()
    }

    pub(crate) fn cost_after_convoke_without_mana_sources(
        &self,
        seat: usize,
        spell: Option<&ObjectState>,
        cost: &ManaCost,
    ) -> Option<(GroupId, ManaCost)> {
        let mut sources = Vec::new();
        self.add_convoke_sources(seat, spell, &mut sources);
        let mut rest = cost.clone();
        let mut first = None;
        for source in sources {
            let makes_mana = self.battlefield.find(source.group).is_some_and(|group| {
                self.abilities_in_play(group).iter().any(|ability| {
                    matches!(
                        ability,
                        mtg_ir::Ability::Activated {
                            is_mana_ability: true,
                            ..
                        }
                    )
                })
            });
            let colors = source.convoke.unwrap_or_default();
            let copies = source.qty.to_usize().unwrap_or(usize::MAX);
            for _ in 0..copies.min(pips_of(&rest).len()) {
                let Some(pip) = pips_of(&rest)
                    .into_iter()
                    .find(|pip| pip.payable_by_convoke(&colors))
                    .filter(|_| !makes_mana)
                else {
                    break;
                };
                rest = without_pip(&rest, pip);
                first.get_or_insert(source.group);
            }
        }
        first.map(|creature| (creature, rest))
    }

    pub(crate) fn next_convoke_decision(&self) -> Option<Decision> {
        let pending = self.pending_cast.as_ref()?;
        if !self.can_afford_pending(pending, &pending.cost) {
            return None;
        }
        let spell = self.pending_cast_spell_state(pending);
        self.cost_after_convoke_without_mana_sources(pending.seat, spell.as_ref(), &pending.cost)
            .map(|(group_id, _)| Decision::ConvokeWith { group_id })
    }

    fn convokes_the_pending_spell(&self, permanent: GroupId) -> bool {
        let Some(pending) = self.pending_cast.as_ref() else {
            return false;
        };
        let spell = self.pending_cast_spell_state(pending);
        let convoke = self.taps_to_pay(pending.seat, spell.as_ref()).convoke;
        self.battlefield.find(permanent).is_some_and(|group| {
            convoke
                && self.with_characteristics(group, |c| c.card_types.contains(&CardType::Creature))
        })
    }

    pub(crate) fn tap_for_convoke(&mut self, creature: GroupId) {
        if !self.convokes_the_pending_spell(creature) {
            let tapped = self.modify_battlefield_state(creature, &Qty::ONE, |state| {
                state.tapped = true;
            });
            self.emit_becomes_tapped(tapped.unwrap_or(creature), Qty::ONE);
            return;
        }
        let mark = self
            .pending_cast
            .as_ref()
            .and_then(|pending| pending.convoke_mark)
            .unwrap_or_else(|| self.gen_group_id());
        if let Some(pending) = self.pending_cast.as_mut() {
            pending.convoke_mark = Some(mark);
        }
        let tapped = self.modify_battlefield_state(creature, &Qty::ONE, |state| {
            state.tapped = true;
            state.convoked.insert(mark);
        });
        self.emit_becomes_tapped(tapped.unwrap_or(creature), Qty::ONE);
    }

    pub(crate) fn apply_convoke_with(
        &mut self,
        creature: GroupId,
    ) -> Result<DecisionOutcome, DecisionError> {
        let wrong = |why: &str| DecisionError::InvalidDecision(why.to_string());
        let pending = self
            .pending_cast
            .clone()
            .ok_or_else(|| wrong("No pending cast"))?;
        let seat = pending.seat;
        let spell = self.pending_cast_spell_state(&pending);
        if !self
            .convoke_options(seat, spell.as_ref(), &pending.cost)
            .contains(&creature)
        {
            return Err(wrong("That creature cannot pay for this spell"));
        }
        let colors = self
            .battlefield
            .find(creature)
            .and_then(|group| {
                self.mana_paid_by_tapping(seat, self.taps_to_pay(seat, spell.as_ref()), group)
            })
            .unwrap_or_default();
        let mut choices: Vec<Pip> = pips_of(&pending.cost)
            .into_iter()
            .filter(|pip| pip.payable_by_convoke(&colors))
            .collect();
        choices.dedup();
        let before = self.clone();
        self.tap_for_convoke(creature);
        let rest = choices
            .into_iter()
            .map(|pip| without_pip(&pending.cost, pip))
            .find(|rest| self.can_afford_pending(&pending, rest));
        let Some(rest) = rest else {
            *self = before;
            return Err(wrong("The rest of the cost could not be paid"));
        };
        if let Some(pending) = self.pending_cast.as_mut() {
            pending.cost = rest;
        }
        let outcome = self.continue_payment()?;
        self.decision_log
            .push(Decision::ConvokeWith { group_id: creature });
        Ok(outcome)
    }

    pub(crate) fn convoked_the_source(&self, group: &Group, source: Option<GroupId>) -> bool {
        self.cast_mark_of(source)
            .is_some_and(|mark| group.state.convoked.contains(&mark))
    }
}
