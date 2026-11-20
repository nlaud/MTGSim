use crate::decision::PriorityAction;
use crate::game::Game;
use crate::object::ObjectKind;
use crate::turn::Step;
use mtg_ir::Ability;
use mtg_ir::cost::Cost;
use mtg_ir::obj_ref::Value;

impl Game {
    pub fn legal_priority_actions(&self, seat: usize) -> Vec<PriorityAction> {
        let mut actions = Vec::new();

        let main_phase = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain);
        let is_active = seat == self.active_player;
        let stack_empty = self.stack.runs.is_empty();

        // 1. Play Land (rule 305.1)
        if main_phase && is_active && stack_empty && self.lands_played_this_turn < 1 {
            for group in &self.players[seat].hand.groups {
                if let ObjectKind::Card(ref card_id) = group.state.kind
                    && self.catalog.get(card_id).is_some_and(|d| d.is_land())
                {
                    actions.push(PriorityAction::PlayLand { group_id: group.id });
                }
            }
        }

        // 2. Cast Spell (rule 601.2)
        for group in &self.players[seat].hand.groups {
            if let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.get(card_id)
            {
                if def.is_land() {
                    continue;
                }
                let Some(ref cost) = def.face.mana_cost else {
                    // Rule 118.6: A card without a mana cost cannot be cast.
                    continue;
                };
                if !self.can_afford(seat, cost) {
                    continue;
                }
                // Timing check
                let is_instant_speed = def.is_instant() || def.has_flash();
                let timing_ok = is_instant_speed || (main_phase && is_active && stack_empty);
                if !timing_ok {
                    continue;
                }

                // Target check: each target must have >= 1 legal choice
                let targets = def.face.spell_targets();
                let mut targets_ok = true;
                for spec in targets {
                    if self.get_legal_target_choices(seat, &spec.filter).is_empty() {
                        targets_ok = false;
                        break;
                    }
                }
                if !targets_ok {
                    continue;
                }

                // Additional costs check
                let mut add_costs_ok = true;
                for cost in &def.face.additional_costs {
                    if let Cost::Sacrifice { filter, .. } = cost {
                        let has_sac = self.battlefield.groups.iter().any(|g| {
                            g.state.controller.0 == seat
                                && self.matches_filter_static(g, filter, seat)
                        });
                        if !has_sac {
                            add_costs_ok = false;
                            break;
                        }
                    }
                }
                if !add_costs_ok {
                    continue;
                }

                actions.push(PriorityAction::CastSpell { group_id: group.id });
            }
        }

        // 3. Activate mana ability (rule 605)
        actions.extend(self.mana_ability_actions(seat));

        actions
    }

    /// The mana abilities the player can activate now (rule 605), also while paying a cost.
    pub fn mana_ability_actions(&self, seat: usize) -> Vec<PriorityAction> {
        let mut actions = Vec::new();
        for group in &self.battlefield.groups {
            if group.state.controller.0 == seat
                && let Some(def) = self.get_card_def(&group.state.kind)
            {
                for (idx, ab) in def.face.abilities.iter().enumerate() {
                    if let Ability::Activated {
                        costs,
                        is_mana_ability: true,
                        ..
                    } = ab
                    {
                        let mut can_pay = true;
                        for cost in costs {
                            match cost {
                                Cost::Tap => {
                                    if !self.can_pay_tap_cost(group) {
                                        can_pay = false;
                                        break;
                                    }
                                }
                                Cost::SacrificeSelf => {}
                                Cost::Sacrifice { filter, .. } => {
                                    let has_match = self.battlefield.groups.iter().any(|g| {
                                        g.state.controller.0 == seat
                                            && self.matches_filter_static(g, filter, seat)
                                    });
                                    if !has_match {
                                        can_pay = false;
                                        break;
                                    }
                                }
                                Cost::PayLife(val) => {
                                    if let Value::Fixed(q) = val
                                        && self.players[seat].life < *q
                                    {
                                        can_pay = false;
                                        break;
                                    }
                                }
                                Cost::Mana(mc) => {
                                    if !self.players[seat].mana_pool.can_pay(mc) {
                                        can_pay = false;
                                        break;
                                    }
                                }
                            }
                        }

                        if can_pay {
                            actions.push(PriorityAction::ActivateAbility {
                                group_id: group.id,
                                ability_index: idx,
                                qty: group.qty.clone(),
                            });
                        }
                    }
                }
            }
        }

        actions
    }
}
