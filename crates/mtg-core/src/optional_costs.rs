use crate::ability_text::Asker;
use crate::alternative_casts::costs_of_card;
use crate::card_abilities::KeywordCast;
use crate::catalog::CardDef;
use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{DecisionOutcome, Game, PendingCast};
use crate::keyword_costs::{KeywordCostPayer, mana_part, queued_costs};
use crate::keywords::Source;
use crate::keywords::replicate::is_paid_for_each_instance;
use crate::object::{GroupId, ObjectState};
use crate::tap_costs::costs_paid_together;
use mtg_ir::ability::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;
use mtg_ir::trigger::Condition;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

const MOST_TIMES_OFFERED: u32 = 99;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct OptionalCost {
    pub keyword: KeywordId,
    pub cost: Vec<Cost>,
    pub mana: ManaCost,
    pub max: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct PaidCost {
    pub keyword: KeywordId,
    pub cost: Vec<Cost>,
    pub times: u32,
}

const fn is_kicker(keyword: KeywordId) -> bool {
    matches!(
        keyword,
        KeywordId::Kicker | KeywordId::Multikicker | KeywordId::StickerKicker
    )
}

pub(crate) fn times_kicked(paid: &[PaidCost], with: Option<&[Cost]>) -> u32 {
    paid.iter()
        .filter(|paid| is_kicker(paid.keyword) && with.is_none_or(|cost| cost == paid.cost))
        .map(|paid| paid.times)
        .sum()
}

impl ObjectState {
    pub fn times_kicked(&self) -> u32 {
        times_kicked(&self.optional_costs_paid, None)
    }

    pub(crate) fn was_bought_back(&self) -> bool {
        self.optional_costs_paid
            .iter()
            .any(|paid| paid.keyword == KeywordId::Buyback)
    }
}

impl PendingCast {
    pub(crate) fn times_kicked(&self) -> u32 {
        times_kicked(self.optional.as_deref().unwrap_or_default(), None)
    }

    pub(crate) fn was_cast_for(&self, keyword: KeywordId) -> bool {
        self.keyword_cast
            .as_ref()
            .is_some_and(|cast| cast.keyword == keyword)
            || self
                .optional
                .iter()
                .flatten()
                .any(|paid| paid.keyword == keyword)
    }

    pub(crate) fn was_entwined(&self) -> bool {
        self.was_cast_for(KeywordId::Entwine)
    }

    pub(crate) fn chosen_queued_costs(&self) -> Vec<Cost> {
        let alternative = self.keyword_cast.iter().flat_map(|cast| cast.cost.clone());
        let optional = self.optional.iter().flatten().flat_map(|paid| {
            std::iter::repeat_n(&paid.cost, paid.times as usize)
                .flatten()
                .cloned()
        });
        let spliced = self
            .spliced
            .iter()
            .flatten()
            .flat_map(|card| card.cost.clone());
        queued_costs(
            &alternative
                .chain(optional)
                .chain(spliced)
                .chain(self.escalated.iter().cloned())
                .collect::<Vec<_>>(),
        )
    }
}

fn every_cost(options: &[OptionalCost]) -> Vec<PaidCost> {
    options
        .iter()
        .filter(|option| option.max > 0)
        .map(|option| PaidCost {
            keyword: option.keyword,
            cost: option.cost.clone(),
            times: option.max,
        })
        .collect()
}

fn printed_options(face: &CardFace) -> Vec<(KeywordId, Vec<Cost>)> {
    face.abilities
        .iter()
        .filter_map(|ability| match ability {
            Ability::KeywordWith(ability)
                if matches!(
                    ability.kind,
                    KeywordId::Kicker
                        | KeywordId::Multikicker
                        | KeywordId::Buyback
                        | KeywordId::Entwine
                        | KeywordId::Offering
                ) =>
            {
                Some((ability.kind, ability.cost.clone()))
            }
            _ => None,
        })
        .collect()
}

fn sets_the_targets(keyword: KeywordId) -> bool {
    matches!(
        keyword,
        KeywordId::Overload
            | KeywordId::Awaken
            | KeywordId::Cleave
            | KeywordId::Bargain
            | KeywordId::Gift
            | KeywordId::Teamwork
    )
}

fn asks_for_the_cost(condition: &Condition) -> bool {
    match condition {
        Condition::WasCastFor(keyword) => sets_the_targets(*keyword),
        Condition::Not(inner) => asks_for_the_cost(inner),
        _ => false,
    }
}

fn paid_for(condition: &Condition, paid: &[PaidCost], cast_for: Option<KeywordId>) -> Option<bool> {
    match condition {
        Condition::WasCastFor(keyword) if sets_the_targets(*keyword) => {
            Some(cast_for == Some(*keyword) || paid.iter().any(|paid| paid.keyword == *keyword))
        }
        Condition::Not(inner) if asks_for_the_cost(inner) => {
            paid_for(inner, paid, cast_for).map(|paid| !paid)
        }
        Condition::WasKicked { with, times } => Some(times_kicked(paid, with.as_deref()) >= *times),
        _ => None,
    }
}

pub(crate) fn effects_as_cast(
    effects: &[Effect],
    paid: &[PaidCost],
    cast_for: Option<KeywordId>,
) -> Vec<Effect> {
    effects
        .iter()
        .flat_map(|effect| match effect {
            Effect::Conditional {
                condition,
                effects: inner,
            } if asks_for_the_cost(condition) || !effect.targets_for_modes(&[]).is_empty() => {
                match paid_for(condition, paid, cast_for) {
                    Some(true) => inner.clone(),
                    Some(false) => Vec::new(),
                    None => vec![effect.clone()],
                }
            }
            Effect::SelfReplacement {
                condition,
                replacement,
                replaced,
            } if replacement
                .iter()
                .flat_map(|instead| instead.targets_for_modes(&[]))
                .any(|spec| replaced.target_spec() != Some(spec)) =>
            {
                match paid_for(condition, paid, cast_for) {
                    Some(true) => replacement.clone(),
                    Some(false) => vec![(**replaced).clone()],
                    None => vec![effect.clone()],
                }
            }
            _ => vec![effect.clone()],
        })
        .collect()
}

fn asks_how_it_was_cast(face: &CardFace) -> bool {
    face.abilities.iter().any(|ability| {
        matches!(ability, Ability::KeywordWith(ability)
            if is_kicker(ability.kind) || sets_the_targets(ability.kind))
    })
}

fn face_as_cast(
    face: &CardFace,
    paid: &[PaidCost],
    cast_for: Option<KeywordId>,
    spliced: &[Effect],
) -> CardFace {
    let mut face = face.clone();
    for ability in &mut face.abilities {
        if let Ability::Spell(effects) = ability {
            *effects = effects_as_cast(effects, paid, cast_for);
            effects.extend_from_slice(spliced);
        }
    }
    face
}

pub(crate) fn def_as_cast<'a>(
    def: &'a CardDef,
    paid: &[PaidCost],
    cast_for: Option<KeywordId>,
    spliced: &[Effect],
) -> Cow<'a, CardDef> {
    if spliced.is_empty()
        && !std::iter::once(&def.face)
            .chain(&def.faces)
            .any(asks_how_it_was_cast)
    {
        return Cow::Borrowed(def);
    }
    let mut def = def.clone();
    def.face = face_as_cast(&def.face, paid, cast_for, spliced);
    for face in &mut def.faces {
        *face = face_as_cast(face, paid, cast_for, spliced);
    }
    Cow::Owned(def)
}

impl Game {
    fn optional_costs_of(
        &self,
        seat: usize,
        card: GroupId,
        face: &CardFace,
    ) -> Vec<(KeywordId, Vec<Cost>)> {
        let mut options = printed_options(face);
        if let Some(card_id) = self.spell_card_id(seat, card) {
            for ability in self.all_keyword_abilities_of_spell(seat, &card_id, face) {
                let cost = match ability.kind {
                    KeywordId::Replicate
                    | KeywordId::Squad
                    | KeywordId::Offspring
                    | KeywordId::StickerKicker => costs_of_card(&ability.cost, face),
                    KeywordId::Conspire => Some(crate::keywords::conspire::cost(face)),
                    KeywordId::Casualty => {
                        Some(crate::keywords::casualty::cost(ability.value.as_ref()))
                    }
                    KeywordId::Bargain => Some(crate::keywords::bargain::cost()),
                    KeywordId::Gift => Some(ability.cost.clone()),
                    KeywordId::Teamwork => {
                        Some(crate::keywords::teamwork::cost(ability.value.as_ref()))
                    }
                    _ => None,
                };
                options.extend(cost.map(|cost| (ability.kind, cost)));
            }
        }
        options
    }

    pub(crate) fn optional_mana(&self, pending: &PendingCast) -> ManaCost {
        let mut mana = mana_part(&pending.escalated);
        for paid in pending.optional.iter().flatten() {
            let once = self.keyword_mana(pending.seat, paid.keyword, mana_part(&paid.cost));
            for _ in 0..paid.times {
                mana = mana.add(&once);
            }
        }
        for card in pending.spliced.iter().flatten() {
            mana = mana.add(&self.keyword_mana(
                pending.seat,
                KeywordId::Splice,
                mana_part(&card.cost),
            ));
        }
        mana
    }

    pub(crate) fn keyword_mana(
        &self,
        seat: usize,
        keyword: KeywordId,
        mut mana: ManaCost,
    ) -> ManaCost {
        let mut less = 0;
        for source in &self.battlefield.groups {
            let controller = self.effective_controller(source);
            for (index, ability) in self.abilities_in_play(source).iter().enumerate() {
                let Ability::Static(change) = ability else {
                    continue;
                };
                for modification in &change.modifications {
                    if let ContinuousModification::KeywordCostChange {
                        keyword: only,
                        generic,
                        increase,
                        payer,
                    } = modification
                        && *only == keyword
                        && self.matches_player_filter(payer, controller, seat)
                    {
                        let amount = generic.saturating_mul(source.copies() as u32);
                        if *increase {
                            mana.generic += amount;
                        } else {
                            less += amount;
                        }
                        self.record_static_rule_hit_by_group(source.id, index);
                    }
                }
            }
        }
        mana.generic = mana.generic.saturating_sub(less);
        mana
    }

    pub(crate) fn can_pay_queued_costs(
        &self,
        seat: usize,
        card: GroupId,
        costs: &[Cost],
        mana: &ManaCost,
    ) -> bool {
        costs_paid_together(queued_costs(costs)).iter().all(|cost| {
            self.can_pay_keyword_cost(
                cost,
                &KeywordCostPayer {
                    seat,
                    source: Some(card),
                    asking: card,
                    spends_source: false,
                    other_mana: mana.clone(),
                    cancellable: true,
                    asker: &Asker::default(),
                },
            )
        })
    }

    pub(crate) fn can_pay_keyword_cast(
        &self,
        seat: usize,
        card: GroupId,
        cast: &KeywordCast,
    ) -> bool {
        self.can_pay_queued_costs(
            seat,
            card,
            &cast.cost,
            &self.keyword_mana(seat, cast.keyword, cast.mana()),
        )
    }

    pub(crate) fn spell_targets_choosable(
        &self,
        seat: usize,
        card: GroupId,
        face: &CardFace,
        cast_for: Option<KeywordId>,
    ) -> bool {
        self.targets_choosable_when_paid(seat, card, face, &[], cast_for)
            || self
                .optional_costs_of(seat, card, face)
                .into_iter()
                .any(|(keyword, cost)| {
                    let mana = self.compute_spell_cost(
                        seat,
                        &face
                            .mana_cost
                            .clone()
                            .unwrap_or_default()
                            .add(&mana_part(&cost)),
                        None,
                        0,
                        None,
                    );
                    self.can_afford(seat, &mana)
                        && self.can_pay_queued_costs(seat, card, &cost, &mana)
                        && self.targets_choosable_when_paid(
                            seat,
                            card,
                            face,
                            &[PaidCost {
                                keyword,
                                cost,
                                times: 1,
                            }],
                            cast_for,
                        )
                })
    }

    fn targets_choosable_when_paid(
        &self,
        seat: usize,
        card: GroupId,
        face: &CardFace,
        paid: &[PaidCost],
        cast_for: Option<KeywordId>,
    ) -> bool {
        let face = face_as_cast(face, paid, cast_for, &[]);
        self.targets_choosable(
            seat,
            Some(Source::spell(card, &face)),
            &face.targets_for_modes(&[]),
        )
    }

    fn can_choose_optional(
        &self,
        pending: &PendingCast,
        face: &CardFace,
        optional: Vec<PaidCost>,
    ) -> bool {
        if face.modal_modes().is_none()
            && !self.targets_choosable_when_paid(
                pending.seat,
                pending.spell_group_id,
                face,
                &optional,
                pending.keyword_cast.as_ref().map(|cast| cast.keyword),
            )
        {
            return false;
        }
        let form = PendingCast {
            optional: Some(optional),
            ..pending.clone()
        };
        if form.was_entwined()
            && face.modal_modes().is_some_and(|modes| {
                let source = Source::spell(pending.spell_group_id, face);
                self.legal_mode_indices(pending.seat, modes, Some(source))
                    .len()
                    < modes.modes.len()
            })
        {
            return false;
        }
        if form.makes_an_offering() {
            return !self.affordable_offerings(&form, face).is_empty();
        }
        if !self.pending_cast_has_timing(&form, face) {
            return false;
        }
        let Some(cost) = self.pending_spell_cost(&form, 0) else {
            return false;
        };
        self.can_afford_pending(&form, &cost)
            && self.can_pay_queued_costs(
                form.seat,
                form.spell_group_id,
                &form.chosen_queued_costs(),
                &cost,
            )
    }

    pub(crate) fn optional_costs_request(
        &self,
        pending: &PendingCast,
        face: &CardFace,
        asker: Asker,
        cancellable: bool,
    ) -> Option<DecisionRequest> {
        if pending.optional.is_some() || pending.face_down || pending.mutate {
            return None;
        }
        let options: Vec<OptionalCost> = self
            .optional_costs_of(pending.seat, pending.spell_group_id, face)
            .into_iter()
            .map(|(keyword, cost)| {
                let limit = if matches!(
                    keyword,
                    KeywordId::Multikicker | KeywordId::Replicate | KeywordId::Squad
                ) {
                    MOST_TIMES_OFFERED
                } else {
                    1
                };
                let max = (1..=limit)
                    .take_while(|times| {
                        let paid = PaidCost {
                            keyword,
                            cost: cost.clone(),
                            times: *times,
                        };
                        self.can_choose_optional(pending, face, vec![paid])
                    })
                    .last()
                    .unwrap_or(0);
                OptionalCost {
                    keyword,
                    mana: self.keyword_mana(pending.seat, keyword, mana_part(&cost)),
                    cost,
                    max,
                }
            })
            .collect();
        options
            .iter()
            .any(|option| option.max > 0)
            .then(|| DecisionRequest::ChooseOptionalCosts {
                one_only: !self.can_choose_optional(pending, face, every_cost(&options)),
                seat: pending.seat,
                spell_group_id: pending.spell_group_id,
                mana: self.pending_spell_cost(pending, 0).unwrap_or_default(),
                may_decline: self.can_choose_optional(pending, face, Vec::new()),
                options,
                cancellable,
                source_name: asker.source_name,
                text: asker.text,
            })
    }

    pub(crate) fn apply_choose_optional_costs(
        &mut self,
        times: Vec<u32>,
    ) -> Result<DecisionOutcome, DecisionError> {
        let wrong = |why: &str| Err(DecisionError::InvalidDecision(why.to_string()));
        let Some(DecisionRequest::ChooseOptionalCosts { seat, options, .. }) =
            self.pending_request.clone()
        else {
            return wrong("Not choosing additional costs");
        };
        if times.len() != options.len()
            || times
                .iter()
                .zip(&options)
                .any(|(times, option)| *times > option.max)
        {
            return wrong("That additional cost cannot be paid");
        }
        let chosen: Vec<PaidCost> = options
            .into_iter()
            .zip(&times)
            .filter(|(option, times)| **times > 0 || is_paid_for_each_instance(option.keyword))
            .map(|(option, times)| PaidCost {
                keyword: option.keyword,
                cost: option.cost,
                times: *times,
            })
            .collect();
        let Some(pending) = self.pending_cast.clone() else {
            return wrong("No pending cast");
        };
        let (card_id, _) =
            self.find_cast_spell_info(seat, pending.spell_group_id, pending.from_graveyard)?;
        let choosable = self.catalog.peek(&card_id).is_some_and(|def| {
            self.can_choose_optional(
                &pending,
                Self::cast_active_face(def, &pending),
                chosen.clone(),
            )
        });
        if !choosable {
            return wrong("Those additional costs cannot be paid together");
        }
        self.pending_cast = Some(PendingCast {
            gift_to: self.only_opponent_to_gift(seat, &chosen),
            optional: Some(chosen),
            ..pending
        });
        let outcome = self.advance_cast(seat)?;
        self.decision_log
            .push(Decision::ChooseOptionalCosts { times });
        Ok(outcome)
    }
}
