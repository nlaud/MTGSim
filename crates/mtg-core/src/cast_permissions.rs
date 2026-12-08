//! Effects that prohibit casting a spell (rule 601.3) or let a player cast it as though it
//! had flash (rules 601.3b to 601.3d, 601.6a).

use crate::game::Game;
use mtg_ir::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::continuous::{CastScope, ContinuousModification};
use mtg_ir::cost::Cost;
use mtg_ir::mana::ManaCost;

impl Game {
    /// Whether `seat` is prohibited from casting a spell with the characteristics of `face`,
    /// and whether it may cast that spell as though it had flash. The static abilities of the
    /// permanents on the battlefield apply, and so does a spell's own "as though it had flash"
    /// text, which works from the hand.
    pub(crate) fn cast_permissions(
        &self,
        seat: usize,
        card_id: &str,
        face: &CardFace,
    ) -> (bool, bool) {
        self.cast_permissions_with_x(seat, card_id, face, 0)
    }

    /// Whether the spell being cast may not be cast with this X, because an effect prohibits
    /// spells of that mana value (rules 601.3a, 601.2e). Spells are only checked when X is known.
    pub(crate) fn cast_prohibited_with_x(&self, x: u32) -> bool {
        let Some(pending) = self.pending_cast.as_ref() else {
            return false;
        };
        if pending.activation.is_some() {
            return false;
        }
        let seat = pending.seat;
        let id = pending.spell_group_id;
        let group = if pending.is_flashback {
            self.players[seat].graveyard.find(id)
        } else {
            self.exile
                .find(id)
                .or_else(|| self.command.find(id))
                .or_else(|| self.players[seat].hand.find(id))
        };
        let Some(crate::object::ObjectKind::Card(card_id)) = group.map(|g| &g.state.kind) else {
            return false;
        };
        let Some(def) = self.catalog.get(card_id) else {
            return false;
        };
        let face = def
            .faces
            .get(pending.face_index.unwrap_or(0))
            .unwrap_or(&def.face);
        self.cast_permissions_with_x(seat, card_id, face, x).0
    }

    /// Whether an effect on the battlefield stops the abilities of `target` from being activated
    /// (rule 602.5). A mana ability is stopped only by an effect that does not except them.
    pub(crate) fn activation_prohibited(
        &self,
        target: &crate::object::Group,
        is_mana_ability: bool,
    ) -> bool {
        self.battlefield.groups.iter().any(|source| {
            let controller = self.effective_controller(source);
            self.abilities_in_play(source).iter().any(|ability| {
                let Ability::Static(sa) = ability else {
                    return false;
                };
                sa.modifications.iter().any(|m| {
                    matches!(
                        m,
                        ContinuousModification::CantActivateAbilities { except_mana, .. }
                            if !(is_mana_ability && *except_mana)
                    )
                }) && sa
                    .condition
                    .as_ref()
                    .is_none_or(|c| self.eval_condition(c, controller))
                    && self.matches_static_ability_filter(target, &sa.filter, source.id, controller)
            })
        })
    }

    /// Whether an effect that speaks of sources stops the abilities of a card that is not on the
    /// battlefield, such as one activated from a graveyard (rules 113.7 and 602.5).
    pub(crate) fn activation_prohibited_off_battlefield(
        &self,
        card: &crate::zone::ObjectSnapshot,
    ) -> bool {
        self.battlefield.groups.iter().any(|source| {
            let controller = self.effective_controller(source);
            self.abilities_in_play(source).iter().any(|ability| {
                let Ability::Static(sa) = ability else {
                    return false;
                };
                // No ability activated from another zone is a mana ability here, so
                // `except_mana` changes nothing.
                sa.modifications.iter().any(|m| {
                    matches!(
                        m,
                        ContinuousModification::CantActivateAbilities { any_zone: true, .. }
                    )
                }) && sa
                    .condition
                    .as_ref()
                    .is_none_or(|c| self.eval_condition(c, controller))
                    && self.snapshot_matches_filter(card, &sa.filter, source.id, controller)
            })
        })
    }

    /// The costs of an activated ability of `target` once the effects that make activated
    /// abilities cost more or less apply (rules 602.1e, 602.4, 606.5, and 606.6). The change is
    /// worked out when the ability is activated, so what is already on the stack stays as it was.
    /// A reduction takes generic mana off the mana cost, and an increase adds generic mana to it.
    /// Multiple loyalty counter costs are combined into a single loyalty counter cost.
    pub(crate) fn activation_costs(
        &self,
        target: &crate::object::Group,
        costs: &[mtg_ir::cost::Cost],
        is_mana_ability: bool,
    ) -> Vec<mtg_ir::cost::Cost> {
        let mut more = 0u32;
        let mut less = 0u32;
        let mut floor_one = false;
        let mut loyalty_delta = 0i64;
        let is_loyalty = costs
            .iter()
            .any(|c| matches!(c, mtg_ir::cost::Cost::Loyalty(_)));
        for source in &self.battlefield.groups {
            let controller = self.effective_controller(source);
            for ability in &self.abilities_in_play(source) {
                let Ability::Static(sa) = ability else {
                    continue;
                };
                for m in &sa.modifications {
                    match m {
                        ContinuousModification::ActivationCostChange {
                            generic,
                            increase,
                            floor_one: floor,
                            except_mana,
                        } => {
                            if (is_mana_ability && *except_mana)
                                || !sa
                                    .condition
                                    .as_ref()
                                    .is_none_or(|c| self.eval_condition(c, controller))
                            {
                                continue;
                            }
                            let copies =
                                self.static_copies_on(target, &sa.filter, source, controller);
                            if copies == 0 {
                                continue;
                            }
                            if *increase {
                                more = more.saturating_add(generic.saturating_mul(copies));
                            } else {
                                less = less.saturating_add(generic.saturating_mul(copies));
                                floor_one |= *floor;
                            }
                        }
                        ContinuousModification::LoyaltyCostChange { delta } if is_loyalty => {
                            if sa
                                .condition
                                .as_ref()
                                .is_none_or(|c| self.eval_condition(c, controller))
                            {
                                let copies =
                                    self.static_copies_on(target, &sa.filter, source, controller);
                                loyalty_delta += delta * i64::from(copies);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        // An effect that an ability made applies to the permanents it was locked in on.
        for rec in &self.continuous_effects {
            if !target.state.applied_effects.contains(&rec.id) {
                continue;
            }
            match &rec.modification {
                ContinuousModification::ActivationCostChange {
                    generic,
                    increase,
                    floor_one: floor,
                    except_mana,
                } if !(is_mana_ability && *except_mana) => {
                    if *increase {
                        more += generic;
                    } else {
                        less += generic;
                        floor_one |= *floor;
                    }
                }
                ContinuousModification::LoyaltyCostChange { delta } if is_loyalty => {
                    loyalty_delta += delta;
                }
                _ => {}
            }
        }
        let mut out = costs.to_vec();
        if is_loyalty {
            let sum: i64 = out
                .iter()
                .filter_map(|c| match c {
                    mtg_ir::cost::Cost::Loyalty(d) => Some(*d),
                    _ => None,
                })
                .sum::<i64>()
                + loyalty_delta;
            out.retain(|c| !matches!(c, mtg_ir::cost::Cost::Loyalty(_)));
            // Combine all loyalty counter costs into one cost (rule 606.5).
            let insert_pos = costs
                .iter()
                .position(|c| matches!(c, mtg_ir::cost::Cost::Loyalty(_)))
                .unwrap_or(0)
                .min(out.len());
            out.insert(insert_pos, mtg_ir::cost::Cost::Loyalty(sum));
        }
        if more == 0 && less == 0 {
            return out;
        }
        let existing = out
            .iter()
            .position(|c| matches!(c, mtg_ir::cost::Cost::Mana(_)));
        match existing {
            Some(i) => {
                let mtg_ir::cost::Cost::Mana(mc) = &out[i] else {
                    return out;
                };
                let mut total = mc.clone();
                total.generic += more;
                let mut cut = less.min(total.generic);
                if floor_one {
                    // The mana in the cost never drops below one mana.
                    cut = cut.min(total.mana_value().saturating_sub(1));
                }
                total.generic -= cut;
                out[i] = mtg_ir::cost::Cost::Mana(total);
            }
            None if more > 0 => {
                out.push(mtg_ir::cost::Cost::Mana(mtg_ir::mana::ManaCost {
                    generic: more,
                    ..mtg_ir::mana::ManaCost::default()
                }));
            }
            None => {}
        }
        out
    }

    /// Whether an effect lets `seat` cast a spell with the characteristics of `face` from among
    /// the face-down cards it exiled (rule 601.3f). The card must also be one the seat can look
    /// at, which the caller checks.
    pub(crate) fn may_cast_from_face_down_exile(
        &self,
        seat: usize,
        card_id: &str,
        face: &CardFace,
    ) -> bool {
        let colors = face.colors();
        self.battlefield.groups.iter().any(|group| {
            let controller = self.effective_controller(group);
            controller == seat
                && self.abilities_in_play(group).iter().any(|ability| {
                    let Ability::Static(sa) = ability else {
                        return false;
                    };
                    sa.modifications
                        .contains(&ContinuousModification::CastFromFaceDownExile)
                        && sa
                            .condition
                            .as_ref()
                            .is_none_or(|c| self.eval_condition(c, controller))
                        && self.spell_matches(
                            card_id,
                            &sa.filter,
                            face,
                            &colors,
                            true,
                            0,
                            group.state.chosen.as_ref(),
                        )
                })
        })
    }

    /// The spells a face-down exiled card could become that an effect lets `seat` cast: each
    /// of its faces and, with morph or disguise, the face-down creature. The qualities asked
    /// for are those of the resulting spell (rule 406.3b).
    pub(crate) fn face_down_exile_spells(
        &self,
        seat: usize,
        def: &crate::catalog::CardDef,
    ) -> Vec<(CardFace, ManaCost)> {
        let faces: Vec<&CardFace> = if def.faces.is_empty() {
            vec![&def.face]
        } else {
            def.faces.iter().collect()
        };
        let mut spells: Vec<(CardFace, ManaCost)> = faces
            .iter()
            .filter(|face| !face.is_land())
            .filter_map(|face| Some(((*face).clone(), face.mana_cost.clone()?)))
            .collect();
        let has_face_down = faces.first().is_some_and(|face| {
            face.alternative_costs
                .iter()
                .any(|c| matches!(c, Cost::Morph(_) | Cost::Megamorph(_) | Cost::Disguise(_)))
        });
        if has_face_down {
            spells.push((
                crate::facedown::face_down_card_face(),
                crate::facedown::face_down_cast_cost(),
            ));
        }
        spells.retain(|(face, _)| self.may_cast_from_face_down_exile(seat, &def.card_id, face));
        spells
    }

    /// The abilities a spell gains when `seat` casts a card with `face` from its graveyard under
    /// a static ability, or `None` when no such ability lets it (rule 611.3d).
    pub(crate) fn graveyard_cast_gains(
        &self,
        seat: usize,
        card_id: &str,
        face: &CardFace,
    ) -> Option<Vec<(crate::object::GroupId, Vec<Ability>)>> {
        let colors = face.colors();
        let mut found = Vec::new();
        for group in &self.battlefield.groups {
            let controller = self.effective_controller(group);
            if controller != seat {
                continue;
            }
            for ability in &self.abilities_in_play(group) {
                let Ability::Static(sa) = ability else {
                    continue;
                };
                if sa
                    .condition
                    .as_ref()
                    .is_some_and(|c| !self.eval_condition(c, controller))
                    || !self.spell_matches(
                        card_id,
                        &sa.filter,
                        face,
                        &colors,
                        true,
                        0,
                        group.state.chosen.as_ref(),
                    )
                {
                    continue;
                }
                for m in &sa.modifications {
                    if let ContinuousModification::CastFromGraveyard { gains } = m {
                        found.push((group.id, gains.clone()));
                    }
                }
            }
        }
        if found.is_empty() { None } else { Some(found) }
    }

    /// Whether an effect lets `seat` play a land card with `face` from its graveyard (rule 400.7i).
    pub(crate) fn may_play_land_from_graveyard(
        &self,
        seat: usize,
        card_id: &str,
        face: &CardFace,
    ) -> bool {
        if !face.is_land() {
            return false;
        }
        let colors = face.colors();
        self.battlefield.groups.iter().any(|group| {
            let controller = self.effective_controller(group);
            controller == seat
                && self.abilities_in_play(group).iter().any(|ability| {
                    let Ability::Static(sa) = ability else {
                        return false;
                    };
                    sa.condition
                        .as_ref()
                        .is_none_or(|c| self.eval_condition(c, controller))
                        && filter_allows_land(&sa.filter)
                        && self.spell_matches(
                            card_id,
                            &sa.filter,
                            face,
                            &colors,
                            true,
                            0,
                            group.state.chosen.as_ref(),
                        )
                        && sa
                            .modifications
                            .iter()
                            .any(|m| matches!(m, ContinuousModification::CastFromGraveyard { .. }))
                })
        })
    }

    /// Creates the delayed triggered abilities that the cast permissions of `seat` set up when it
    /// casts a spell from among face-down exiled cards (rule 603.7g). The source of each is the
    /// object with the static ability, and its controller is that object's controller now.
    pub(crate) fn create_delayed_triggers_for_face_down_cast(&mut self, seat: usize) {
        let mut created = Vec::new();
        for group in &self.battlefield.groups {
            let controller = self.effective_controller(group);
            if controller != seat {
                continue;
            }
            for ability in self.abilities_in_play(group) {
                let Ability::Static(sa) = ability else {
                    continue;
                };
                if !sa
                    .modifications
                    .contains(&ContinuousModification::CastFromFaceDownExile)
                {
                    continue;
                }
                for modification in &sa.modifications {
                    if let ContinuousModification::DelayedWhenCastFromFaceDownExile(delayed) =
                        modification
                    {
                        created.push((group.id, controller, (**delayed).clone()));
                    }
                }
            }
        }
        for (source, controller, ability) in created {
            let id = self.gen_group_id().0;
            self.delayed_triggers.push(crate::triggers::DelayedTrigger {
                id,
                source,
                controller,
                ability,
                one_shot: true,
                until_end_of_turn: true,
                object: None,
                x_value: None,
                granter: None,
            });
        }
    }

    /// Whether a static ability lets the seat spend mana as though it were mana of any type to
    /// cast this spell (rule 609.4b).
    pub(crate) fn spends_mana_as_any_type(
        &self,
        seat: usize,
        card_id: &str,
        face: &CardFace,
        x: u32,
    ) -> bool {
        let colors = face.colors();
        self.battlefield.groups.iter().any(|group| {
            let controller = self.effective_controller(group);
            controller == seat
                && self.abilities_in_play(group).iter().any(|ability| {
                    let Ability::Static(sa) = ability else {
                        return false;
                    };
                    sa.modifications
                        .contains(&ContinuousModification::SpendManaAsAnyType)
                        && sa
                            .condition
                            .as_ref()
                            .is_none_or(|c| self.eval_condition(c, controller))
                        && self.spell_matches(
                            card_id,
                            &sa.filter,
                            face,
                            &colors,
                            true,
                            x,
                            group.state.chosen.as_ref(),
                        )
                })
        })
    }

    /// Like `cast_permissions`, with the X chosen for the spell, which counts in its mana value
    /// (rule 601.3a: a choice made while casting can change whether the spell is prohibited).
    pub(crate) fn cast_permissions_with_x(
        &self,
        seat: usize,
        card_id: &str,
        face: &CardFace,
        x: u32,
    ) -> (bool, bool) {
        let mut prohibited = false;
        let mut flash = false;
        let colors = face.colors();
        for group in &self.battlefield.groups {
            let controller = self.effective_controller(group);
            for ability in self.abilities_in_play(group) {
                let Ability::Static(sa) = ability else {
                    continue;
                };
                if !sa.modifications.iter().any(|m| {
                    matches!(
                        m,
                        ContinuousModification::CantCastSpells(_)
                            | ContinuousModification::CastAsThoughFlash
                    )
                }) {
                    continue;
                }
                if let Some(cond) = &sa.condition
                    && !self.eval_condition(cond, controller)
                {
                    continue;
                }
                if !self.spell_matches(
                    card_id,
                    &sa.filter,
                    face,
                    &colors,
                    controller == seat,
                    x,
                    group.state.chosen.as_ref(),
                ) {
                    continue;
                }
                for m in &sa.modifications {
                    match m {
                        ContinuousModification::CantCastSpells(scope) => {
                            prohibited |= match scope {
                                CastScope::Players => true,
                                CastScope::Controller => controller == seat,
                                CastScope::Opponents => controller != seat,
                            };
                        }
                        ContinuousModification::CastAsThoughFlash => flash |= controller == seat,
                        _ => {}
                    }
                }
            }
        }
        for ability in &face.abilities {
            let Ability::Static(sa) = ability else {
                continue;
            };
            for m in &sa.modifications {
                if let ContinuousModification::CastOnlyDuring(timing) = m {
                    let ok = match timing {
                        mtg_ir::continuous::CastTiming::YourTurn => self.active_player == seat,
                        mtg_ir::continuous::CastTiming::OpponentsTurn => self.active_player != seat,
                        mtg_ir::continuous::CastTiming::Combat => {
                            self.step.phase() == crate::turn::Phase::Combat
                        }
                    };
                    prohibited |= !ok;
                }
            }
            if sa.filter == mtg_ir::Filter::SelfRef
                && sa
                    .modifications
                    .contains(&ContinuousModification::CastAsThoughFlash)
                && sa
                    .condition
                    .as_ref()
                    .is_none_or(|c| self.eval_condition(c, seat))
            {
                flash = true;
            }
        }
        (prohibited, flash)
    }
}

/// Whether `filter` explicitly names lands, so an effect with `CastFromGraveyard` lets its
/// controller play lands from the graveyard (rule 400.7i) rather than only casting spells.
fn filter_allows_land(filter: &mtg_ir::Filter) -> bool {
    use mtg_ir::Filter;
    match filter {
        Filter::HasType(mtg_ir::card_type::CardType::Land) => true,
        Filter::And(parts) | Filter::Or(parts) => parts.iter().any(filter_allows_land),
        _ => false,
    }
}

impl Game {
    /// Whether the spell with these characteristics matches a filter about spells. A comparison of
    /// mana values counts X as the value chosen for it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spell_matches(
        &self,
        card_id: &str,
        filter: &mtg_ir::Filter,
        face: &CardFace,
        colors: &[mtg_ir::mana::Color],
        caster_controls: bool,
        x: u32,
        source_chosen: Option<&mtg_ir::ChosenValue>,
    ) -> bool {
        use mtg_ir::Filter;
        use mtg_ir::obj_ref::{ObjProperty, Value};
        match filter {
            Filter::ChosenName => source_chosen
                .and_then(mtg_ir::ChosenValue::name_key)
                .is_some_and(|wanted| {
                    // A face-down spell has no name (rule 708.2a).
                    if face.name.is_empty() {
                        return false;
                    }
                    let shared = self
                        .catalog
                        .peek(card_id)
                        .and_then(|d| d.interchangeable_key.as_deref());
                    shared.unwrap_or(&face.name).to_lowercase() == wanted
                }),
            Filter::ChosenColor => matches!(
                source_chosen,
                Some(mtg_ir::ChosenValue::Color { color }) if colors.contains(color)
            ),
            Filter::ChosenType => {
                source_chosen.is_some_and(|c| c.is_type_of(&face.card_types, &face.subtypes))
            }
            Filter::PropertyCompare {
                prop: ObjProperty::ManaValue,
                cmp,
                value,
            } => {
                let Value::Fixed(q) = value.as_ref() else {
                    return true;
                };
                let mv = face
                    .mana_cost
                    .as_ref()
                    .map_or(0, |c| c.mana_value_with_x(x));
                q.to_i64().is_none_or(|n| cmp.compare_i64(i64::from(mv), n))
            }
            Filter::And(parts) => parts.iter().all(|f| {
                self.spell_matches(card_id, f, face, colors, caster_controls, x, source_chosen)
            }),
            Filter::Or(parts) => parts.iter().any(|f| {
                self.spell_matches(card_id, f, face, colors, caster_controls, x, source_chosen)
            }),
            Filter::Not(inner) => !self.spell_matches(
                card_id,
                inner,
                face,
                colors,
                caster_controls,
                x,
                source_chosen,
            ),
            other => other.matches_static(
                &face.card_types,
                &face.supertypes,
                &face.subtypes,
                colors,
                false,
                caster_controls,
            ),
        }
    }
}
