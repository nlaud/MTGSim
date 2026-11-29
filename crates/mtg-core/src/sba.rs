//! State-Based Actions (Rule 704) and cleanup.

use crate::decision::GameOver;
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent};
use crate::keywords::is_indestructible;
use crate::object::{GroupId, ObjectKind, PlayerId};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::Trigger;
use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::obj_ref::CounterKind;
use mtg_ir::trigger::EventPattern;

impl Game {
    /// The legendary permanents that break the legend rule (rule 704.5j): for each player and
    /// name, the piles of legendary permanents with that name the player controls, when they
    /// hold two or more objects.
    fn legend_conflicts(&self) -> Vec<(usize, String, Vec<crate::object::GroupId>)> {
        let mut by_name: std::collections::BTreeMap<
            (usize, String),
            Vec<(crate::object::GroupId, Qty)>,
        > = std::collections::BTreeMap::new();
        for g in &self.battlefield.groups {
            let chars = self.compute_characteristics(g);
            if chars.supertypes.contains(&SuperType::Legendary) {
                by_name
                    .entry((chars.controller, chars.name))
                    .or_default()
                    .push((g.id, g.qty.clone()));
            }
        }
        by_name
            .into_iter()
            .filter(|(_, piles)| piles.iter().fold(Qty::ZERO, |sum, (_, q)| sum + q) > Qty::ONE)
            .map(|((seat, name), piles)| (seat, name, piles.into_iter().map(|(g, _)| g).collect()))
            .collect()
    }

    /// Puts every permanent of `options` into its owner's graveyard except one object of the
    /// pile `keep` (rule 704.5j). This is not destruction, so indestructible does not stop it.
    pub(crate) fn apply_legend_rule(
        &mut self,
        options: &[crate::object::GroupId],
        keep: crate::object::GroupId,
    ) {
        for &gid in options {
            let Some(group) = self.battlefield.find(gid) else {
                continue;
            };
            let qty = if gid == keep {
                &group.qty - &Qty::ONE
            } else {
                group.qty.clone()
            };
            if qty.is_zero() {
                continue;
            }
            let state = group.state.clone();
            self.record_battlefield_lki(gid, state.clone());
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                object: gid,
                from: ZoneId::Battlefield,
                to: ZoneId::Graveyard(state.owner.0),
                qty,
            });
            // A replacement choice stops here; the next check asks about the rest again.
            if self.pending_request.is_some() {
                return;
            }
        }
    }

    /// A permanent that comes under another player's control, or returns to its controller,
    /// has not been under that control since the turn began (rule 302.6). This covers every
    /// way control changes, including an Aura that grants control.
    fn track_control_changes(&mut self) {
        let shifts: Vec<(crate::object::GroupId, bool)> = self
            .battlefield
            .groups
            .iter()
            .filter_map(|g| {
                let shifted = self.effective_controller(g) != g.state.controller.0;
                (shifted != g.state.control_shifted).then_some((g.id, shifted))
            })
            .collect();
        if shifts.is_empty() {
            return;
        }
        for (gid, shifted) in shifts {
            if let Some(g) = self.battlefield.groups.iter_mut().find(|g| g.id == gid) {
                g.state.control_shifted = shifted;
                g.state.summoning_sick = true;
            }
        }
        self.bump_characteristics_generation();
    }

    /// State-based actions check loop (rule 704).
    pub fn check_state_based_actions(&mut self) -> Option<GameOver> {
        // A permanent that is still choosing what it copies is not a 0/0 yet (rule 614.12).
        if self.pending_enter_copy.is_some() {
            return None;
        }
        let player_count = self.players.len();

        loop {
            let mut changed = false;
            self.track_control_changes();
            if self.settle_new_land_creatures() {
                changed = true;
            }

            // Rule 704.5a: Life <= 0; Rule 704.5b: Drew from empty library
            let mut newly_lost = Vec::new();
            for player in &mut self.players {
                if !player.lost && (player.life <= Qty::ZERO || player.drew_from_empty) {
                    player.lost = true;
                    changed = true;
                    let seat = player.seat;
                    let reason = if player.drew_from_empty {
                        "Drew from empty library".to_string()
                    } else {
                        "Life total reached 0 or less".to_string()
                    };
                    self.log_events.push(LogEvent::PlayerLoss { seat, reason });
                    newly_lost.push(seat);
                }
            }
            // Rule 800.4a: a player who loses leaves the game with everything they own, but only
            // when the game goes on. When it ends (rule 104.2a), the table stays as it was.
            let still_playing = self.players.iter().filter(|p| !p.lost).count();
            if still_playing >= 2 {
                for seat in newly_lost {
                    self.player_leaves_game(seat);
                }
            }

            // Rule 704.5d: Tokens in zones other than battlefield cease to exist
            for player in &mut self.players {
                player
                    .hand
                    .groups
                    .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));
                player
                    .library
                    .runs
                    .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));
                player
                    .graveyard
                    .runs
                    .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));
            }
            self.exile
                .groups
                .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));
            self.command
                .groups
                .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));
            self.stack
                .runs
                .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));

            // Rule 704.5q: +1/+1 and -1/-1 counter cancelation
            for group in &mut self.battlefield.groups {
                let p1 = group
                    .state
                    .counters
                    .get(&CounterKind::P1P1)
                    .cloned()
                    .unwrap_or(Qty::ZERO);
                let m1 = group
                    .state
                    .counters
                    .get(&CounterKind::M1M1)
                    .cloned()
                    .unwrap_or(Qty::ZERO);
                if p1.is_positive() && m1.is_positive() {
                    let cancel = p1.clone().min(m1.clone());
                    group
                        .state
                        .counters
                        .insert(CounterKind::P1P1, &p1 - &cancel);
                    group
                        .state
                        .counters
                        .insert(CounterKind::M1M1, &m1 - &cancel);
                    changed = true;
                }
            }

            // Rule 704.5f & 704.5g & 704.5h: Creature death from toughness <= 0, lethal damage, or deathtouch damage
            let mut dead_groups = Vec::new();
            for group in &self.battlefield.groups {
                let chars = self.compute_characteristics(group);
                if chars.card_types.contains(&CardType::Creature) {
                    let eff_toughness = chars.toughness.unwrap_or(0);
                    let indestructible = is_indestructible(&chars.keywords);

                    let dies_zero_toughness = eff_toughness <= 0;
                    let dies_damage = !indestructible
                        && (group.state.marked_damage >= eff_toughness
                            || group.state.deathtouch_damage);

                    if dies_zero_toughness || dies_damage {
                        dead_groups.push((group.id, group.qty.clone(), group.state.clone()));
                    }
                }
            }

            // Rule 506.4: a permanent that is no longer a creature is removed from combat.
            if self.remove_non_creatures_from_combat() {
                changed = true;
            }

            // Rule 704.5i: Planeswalker with loyalty 0 is put into its owner's graveyard
            for group in &self.battlefield.groups {
                if self
                    .compute_characteristics(group)
                    .card_types
                    .contains(&CardType::Planeswalker)
                {
                    let loyalty = group
                        .state
                        .counters
                        .get(&CounterKind::Loyalty)
                        .cloned()
                        .unwrap_or(Qty::ZERO);
                    if loyalty.is_zero() {
                        dead_groups.push((group.id, group.qty.clone(), group.state.clone()));
                    }
                }
            }

            // Rule 704.5m: Aura not attached or attached to illegal object goes to graveyard
            for group in &self.battlefield.groups {
                let is_aura = self
                    .compute_characteristics(group)
                    .subtypes
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case("Aura"))
                    || self
                        .get_card_def(&group.state.kind)
                        .is_some_and(|d| d.active_face(&group.state).enchant_filter.is_some());
                if is_aura {
                    let dies = match group.state.attached_to {
                        None => true,
                        Some(target_gid) => match self.battlefield.find(target_gid) {
                            None => true,
                            Some(target_group) => {
                                if let Some(def) = self.get_card_def(&group.state.kind) {
                                    if let Some(ref filter) =
                                        def.active_face(&group.state).enchant_filter
                                    {
                                        !self.matches_filter_static(
                                            target_group,
                                            filter,
                                            self.effective_controller(group),
                                        )
                                    } else {
                                        false
                                    }
                                } else {
                                    false
                                }
                            }
                        },
                    };
                    if dies {
                        dead_groups.push((group.id, group.qty.clone(), group.state.clone()));
                    }
                }
            }

            // Rule 704.5n & Rule 301.5c: Equipment attached to illegal permanent or controller changed becomes unattached
            let mut unattach_equip = Vec::new();
            for group in &self.battlefield.groups {
                let is_equipment = self
                    .compute_characteristics(group)
                    .subtypes
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case("Equipment"));
                if is_equipment {
                    if let Some(target_gid) = group.state.attached_to {
                        let unattach = match self.battlefield.find(target_gid) {
                            None => true,
                            Some(target_group) => {
                                let chars = self.compute_characteristics(target_group);
                                let eq_chars = self.compute_characteristics(group);
                                !chars.card_types.contains(&CardType::Creature)
                                    || chars.controller != eq_chars.controller
                            }
                        };
                        if unattach {
                            unattach_equip.push((group.id, group.qty.clone()));
                        }
                    }
                }
            }
            for (eq_id, qty) in unattach_equip {
                self.modify_battlefield_state(eq_id, &qty, |s| s.attached_to = None);
                self.bump_characteristics_generation();
                self.game_events.push(GameEvent {
                    kind: GameEventKind::Unattached { attachment: eq_id },
                    qty,
                });
                changed = true;
            }

            // Rule 704.5v: Battle with 0 defense counters is put into its owner's graveyard
            for group in &self.battlefield.groups {
                if self
                    .compute_characteristics(group)
                    .card_types
                    .contains(&CardType::Battle)
                {
                    let defense = group
                        .state
                        .counters
                        .get(&CounterKind::Defense)
                        .cloned()
                        .unwrap_or(Qty::ZERO);
                    if defense.is_zero() {
                        dead_groups.push((group.id, group.qty.clone(), group.state.clone()));
                        self.game_events.push(GameEvent {
                            kind: GameEventKind::BattleDefeated { battle: group.id },
                            qty: group.qty.clone(),
                        });
                    }
                }
            }

            // Rule 714.4: Saga sacrificed after last chapter resolves
            for group in &self.battlefield.groups {
                if let Some(def) = self.get_card_def(&group.state.kind)
                    && self
                        .compute_characteristics(group)
                        .subtypes
                        .iter()
                        .any(|s| s.eq_ignore_ascii_case("Saga"))
                {
                    let lore = group
                        .state
                        .counters
                        .get(&CounterKind::Lore)
                        .cloned()
                        .unwrap_or(Qty::ZERO);
                    let max_chapter = def
                        .active_face(&group.state)
                        .abilities
                        .iter()
                        .filter_map(|ab| match ab {
                            Ability::Triggered(t) => match &t.trigger {
                                Trigger::Event {
                                    event: EventPattern::SagaChapter { chapter, .. },
                                    ..
                                } => *chapter,
                                _ => None,
                            },
                            _ => None,
                        })
                        .max()
                        .unwrap_or(0);
                    if max_chapter > 0 && lore >= Qty::Small(max_chapter as i64) {
                        let has_stack = self.stack.runs.iter().any(|item| {
                            if let ObjectKind::Ability(a) = &item.state.kind {
                                a.source_group_id == group.id
                            } else {
                                false
                            }
                        });
                        let has_pending = self
                            .pending_triggers
                            .iter()
                            .any(|pt| pt.source_group_id == group.id);
                        // The chapter event of the last lore counter may not have become a
                        // trigger yet (rule 714.4: the saga stays until that ability is gone).
                        let has_event = self.game_events.iter().any(|ev| {
                            matches!(
                                &ev.kind,
                                GameEventKind::SagaChapter { saga, .. } if *saga == group.id
                            )
                        });
                        if !has_stack && !has_pending && !has_event {
                            dead_groups.push((group.id, group.qty.clone(), group.state.clone()));
                        }
                    }
                }
            }

            for (gid, qty, state) in dead_groups {
                changed = true;
                self.record_battlefield_lki(gid, state.clone());
                let owner = state.owner.0;
                self.apply_and_execute_event(PendingEvent::ZoneChange {
                    object: gid,
                    from: ZoneId::Battlefield,
                    to: ZoneId::Graveyard(owner),
                    qty,
                });
                if self.pending_request.is_some() {
                    return None;
                }
            }

            // Rule 704.5j: the legend rule. A pile of identical copies keeps one without a
            // question; copies in different piles ask their controller which one stays.
            if !changed {
                for (seat, name, options) in self.legend_conflicts() {
                    if let [only] = options[..] {
                        self.apply_legend_rule(&options, only);
                        changed = true;
                    } else {
                        self.pending_request =
                            Some(crate::decision::DecisionRequest::ChooseLegend {
                                seat,
                                name,
                                options,
                            });
                        return None;
                    }
                    if self.pending_request.is_some() {
                        return None;
                    }
                }
            }

            if !changed {
                break;
            }
        }

        // Check victory / loss condition
        let alive: Vec<usize> = self
            .players
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.lost)
            .map(|(i, _)| i)
            .collect();

        if alive.len() == 1 && player_count > 1 {
            let winner = alive[0];
            Some(GameOver {
                winner: Some(winner),
                reason: format!("Seat {} won: all other players lost.", winner + 1),
            })
        } else if alive.is_empty() {
            Some(GameOver {
                winner: None,
                reason: "Game drawn: all players lost simultaneously.".to_string(),
            })
        } else {
            None
        }
    }

    /// A land that arrived this turn and is a creature now has not been under its controller's
    /// control since the turn began, so it is summoning sick (rule 302.6). The lands that
    /// arrived this turn split off their pile as sick ones. Returns whether any did.
    fn settle_new_land_creatures(&mut self) -> bool {
        if self.lands_arrived_this_turn.is_empty() {
            return false;
        }
        let candidates: Vec<(crate::object::GroupId, String, usize, Qty)> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| !g.state.summoning_sick)
            .filter_map(|g| match &g.state.kind {
                ObjectKind::Card(id) => Some((
                    g.id,
                    id.clone(),
                    self.effective_controller(g),
                    g.qty.clone(),
                )),
                _ => None,
            })
            .filter(|(gid, ..)| {
                self.battlefield.find(*gid).is_some_and(|g| {
                    self.compute_characteristics(g)
                        .card_types
                        .contains(&CardType::Creature)
                })
            })
            .collect();
        let mut changed = false;
        for (gid, card_id, seat, qty) in candidates {
            let Some(entry) = self
                .lands_arrived_this_turn
                .iter_mut()
                .find(|(id, s, n)| *id == card_id && *s == seat && n.is_positive())
            else {
                continue;
            };
            let take = entry.2.clone().min(qty);
            entry.2 = &entry.2 - &take;
            self.modify_battlefield_state(gid, &take, |s| s.summoning_sick = true);
            changed = true;
        }
        changed
    }

    /// Takes every attacking or blocking permanent that is not a creature out of combat, using
    /// the types it has now (rules 506.4 and 613.1d). Returns whether any was removed.
    fn remove_non_creatures_from_combat(&mut self) -> bool {
        let leaving: Vec<crate::object::GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| g.state.attacking.is_some() || g.state.blocking.is_some())
            .filter(|g| {
                !self
                    .compute_characteristics(g)
                    .card_types
                    .contains(&CardType::Creature)
            })
            .map(|g| g.id)
            .collect();
        if leaving.is_empty() {
            return false;
        }
        for gid in &leaving {
            self.attacks.retain(|a| a.attacker_group != *gid);
            self.blocks.retain(|b| b.blocker_group != *gid);
            self.blocked_attackers.remove(gid);
            if let Some(g) = self.battlefield.groups.iter_mut().find(|g| g.id == *gid) {
                g.state.attacking = None;
                g.state.blocking = None;
            }
        }
        self.bump_characteristics_generation();
        true
    }

    /// Rule 511.3: as the combat phase ends, creatures stop attacking and blocking, and the
    /// combat damage of this combat is history.
    pub(crate) fn end_combat(&mut self) {
        for g in &mut self.battlefield.groups {
            g.state.attacking = None;
            g.state.blocking = None;
        }
        self.attacks.clear();
        self.blocks.clear();
        self.blocked_attackers.clear();
        self.combat_damage_events.clear();
        self.release_pins();
    }

    /// Pins keep a group's id while a spell on the stack or a combat refers to it. Once
    /// nothing does, the pins go, and identical groups merge into piles again.
    pub(crate) fn release_pins(&mut self) {
        if !self.stack.runs.is_empty() || !self.attacks.is_empty() || !self.blocks.is_empty() {
            return;
        }
        let mut attached_targets = std::collections::HashSet::new();
        for g in &self.battlefield.groups {
            if let Some(target) = g.state.attached_to {
                attached_targets.insert(target);
            }
        }
        for g in &mut self.battlefield.groups {
            if !attached_targets.contains(&g.id) {
                g.pinned = false;
            }
        }
        self.battlefield.merge_equal_unpinned();
    }

    /// Handles a player leaving the game (rule 800.4).
    pub(crate) fn player_leaves_game(&mut self, seat: usize) {
        self.remove_player_objects(seat);
        // Rule 800.4e: combat damage to a player who left is not assigned; attackers attacking
        // them are removed from combat.
        let owner = PlayerId(seat);
        let removed_attacks: Vec<GroupId> = self
            .attacks
            .iter()
            .filter(|a| {
                if a.defender_seat == seat {
                    return true;
                }
                if let Some(g) = self.battlefield.find(a.attacker_group) {
                    g.state.owner == owner || self.effective_controller(g) == seat
                } else {
                    true
                }
            })
            .map(|a| a.attacker_group)
            .collect();
        self.attacks
            .retain(|a| !removed_attacks.contains(&a.attacker_group));

        let removed_blocks: Vec<GroupId> = self
            .blocks
            .iter()
            .filter(|b| {
                if let Some(g) = self.battlefield.find(b.blocker_group) {
                    g.state.owner == owner || self.effective_controller(g) == seat
                } else {
                    true
                }
            })
            .map(|b| b.blocker_group)
            .collect();
        self.blocks
            .retain(|b| !removed_blocks.contains(&b.blocker_group));
    }

    /// Removes every object that a player owns, when that player leaves the game (rule 800.4a).
    pub(crate) fn remove_player_objects(&mut self, seat: usize) {
        let player = &mut self.players[seat];
        player.hand.groups.clear();
        player.library.runs.clear();
        player.graveyard.runs.clear();
        let owner = PlayerId(seat);
        self.battlefield.groups.retain(|g| g.state.owner != owner);
        self.exile.groups.retain(|g| g.state.owner != owner);
        self.command.groups.retain(|g| g.state.owner != owner);
        self.stack.runs.retain(|g| g.state.owner != owner);
    }
}
