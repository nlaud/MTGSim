use crate::continuous::ComputedCharacteristics;
use crate::decision::{Decision, DecisionError};
use crate::decision::{DecisionRequest, GameOver};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent};
use crate::keywords::is_indestructible;
use crate::object::{Group, GroupId, ObjectKind, ObjectState, PlayerId};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::turn::Step;
use crate::zone::ZoneId;
use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::obj_ref::CounterKind;
use std::collections::BTreeMap;

/// A permanent that a state-based action puts into its owner's graveyard.
struct Doomed {
    gid: GroupId,
    qty: Qty,
    state: ObjectState,
}

impl Doomed {
    fn of(group: &Group) -> Self {
        Doomed {
            gid: group.id,
            qty: group.qty.clone(),
            state: group.state.clone(),
        }
    }
}

struct ProtectorQuestion {
    battle: GroupId,
    controller: usize,
    candidates: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SbaOutcome {
    Unchanged,
    Changed,
    /// A player has to make a choice before the state-based actions go on.
    Asked,
}

fn has_subtype(chars: &ComputedCharacteristics, subtype: &str) -> bool {
    chars
        .subtypes
        .iter()
        .any(|s| s.eq_ignore_ascii_case(subtype))
}

impl Game {
    fn legend_conflicts(&self) -> Vec<(usize, String, Vec<crate::object::GroupId>)> {
        type LegendPiles = (String, Vec<(crate::object::GroupId, Qty)>);
        let mut by_name: std::collections::BTreeMap<(usize, String), LegendPiles> =
            std::collections::BTreeMap::new();
        for g in &self.battlefield.groups {
            let legend = self.with_characteristics(g, |c| {
                c.supertypes
                    .contains(&SuperType::Legendary)
                    .then(|| c.name_key().map(|key| (c.controller, key, c.name.clone())))
                    .flatten()
            });
            if let Some((controller, key, name)) = legend {
                by_name
                    .entry((controller, key))
                    .or_insert_with(|| (name, Vec::new()))
                    .1
                    .push((g.id, g.qty.clone()));
            }
        }
        by_name
            .into_iter()
            .filter(|(_, (_, piles))| {
                piles.iter().fold(Qty::ZERO, |sum, (_, q)| sum + q) > Qty::ONE
            })
            .map(|((seat, _), (name, piles))| {
                (seat, name, piles.into_iter().map(|(g, _)| g).collect())
            })
            .collect()
    }

    pub(crate) fn apply_legend_rule(
        &mut self,
        options: &[crate::object::GroupId],
        keep: crate::object::GroupId,
    ) {
        let moves = options
            .iter()
            .filter_map(|&gid| {
                let group = self.battlefield.find(gid)?;
                let qty = if gid == keep {
                    &group.qty - &Qty::ONE
                } else {
                    group.qty.clone()
                };
                (!qty.is_zero()).then_some((gid, qty))
            })
            .collect();
        self.put_away_legends(moves);
    }

    fn put_away_legends(&mut self, moves: Vec<(crate::object::GroupId, Qty)>) {
        let mut moves = moves.into_iter();
        while let Some((gid, qty)) = moves.next() {
            let Some(group) = self.battlefield.find(gid) else {
                continue;
            };
            let qty = qty.min(group.qty.clone());
            let state = group.state.clone();
            self.record_battlefield_lki(gid, state.clone());
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                under: None,
                object: gid,
                from: ZoneId::Battlefield,
                to: ZoneId::Graveyard(state.owner.0),
                qty,
            });
            if self.pending_request.is_some() {
                self.legend_moves_left = moves.collect();
                return;
            }
        }
    }

    fn track_control_changes(&mut self) {
        self.show_hidden_cards_to_new_controllers();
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
                g.state.applied_effects.retain(|id| {
                    !self.continuous_effects.iter().any(|record| {
                        record.id == *id
                            && record.duration
                                == mtg_ir::continuous::EffectDuration::UntilControlLost
                    })
                });
            }
        }
        self.bump_characteristics_generation();
    }

    pub(crate) fn protector_candidates(&self, controller: usize, siege: bool) -> Vec<usize> {
        let n = self.players.len();
        if !siege {
            return if self.players[controller].lost {
                Vec::new()
            } else {
                vec![controller]
            };
        }
        (1..n)
            .map(|i| (controller + i) % n)
            .filter(|&s| !self.players[s].lost)
            .collect()
    }

    pub fn check_state_based_actions(&mut self) -> Option<GameOver> {
        if self.copy_choice_holds_entering_permanent() {
            return None;
        }
        self.keep_day_and_night();
        self.check_citys_blessing();
        self.check_enduring_story();
        self.collect_triggers();
        self.release_pins();
        loop {
            match self.state_based_actions_pass() {
                SbaOutcome::Asked => return None,
                SbaOutcome::Changed => {}
                SbaOutcome::Unchanged => break,
            }
        }
        self.release_held_replacements();
        self.release_pins();
        self.game_result()
    }

    /// While a permanent waits to learn what it enters as a copy of, it is not on the
    /// battlefield yet, so no state-based action looks at the game (rule 707.4).
    pub(crate) fn copy_choice_holds_entering_permanent(&self) -> bool {
        self.pending_enter_copy.is_some()
    }

    /// Performs every state-based action that applies, all at once (rule 704.3).
    fn state_based_actions_pass(&mut self) -> SbaOutcome {
        let mut changed = false;
        self.track_control_changes();
        changed |= self.check_ring_bearer_control();
        changed |= !self.lose_poisoned_and_beaten_players().is_empty();
        changed |= self.settle_new_land_creatures();
        changed |= self.sync_static_copy_effects();
        changed |= self.sync_prepare_copies();
        changed |= self.lose_players_out_of_life_or_cards();
        if self.game_result().is_some() {
            return SbaOutcome::Unchanged;
        }
        self.remove_tokens_outside_the_battlefield();
        changed |= self.cancel_plus_and_minus_counters();
        changed |= self.trim_counters_over_their_limit();
        let (mut dying, regenerated, umbra_wearers) = self.creatures_with_lethal_damage();
        for creature in umbra_wearers {
            changed |= self.save_with_umbra_armor(creature);
        }
        if self.ask_which_umbra() {
            return SbaOutcome::Asked;
        }
        for (gid, qty) in regenerated {
            changed |= self.regenerate_group(gid, &qty);
        }
        changed |= self.remove_changed_permanents_from_combat();
        dying.extend(self.planeswalkers_without_loyalty());
        changed |= self.remove_finished_dungeons();
        if self.settle_unattached_aura() {
            if self.pending_request.is_some() {
                return SbaOutcome::Asked;
            }
            changed = true;
        }
        match self.settle_combat_entries() {
            crate::combat_entry::CombatEntrySettling::Asked => return SbaOutcome::Asked,
            crate::combat_entry::CombatEntrySettling::Changed => changed = true,
            crate::combat_entry::CombatEntrySettling::Unchanged => {}
        }
        self.settle_library_top_identity();
        if let Some(request) = self.take_library_order_request() {
            self.pending_request = Some(request);
            return SbaOutcome::Asked;
        }
        dying.extend(self.extra_world_permanents());
        if !changed && let Some(request) = self.sector_request() {
            self.pending_request = Some(request);
            return SbaOutcome::Asked;
        }
        changed |= self.start_engines();
        dying.extend(self.older_roles());
        for aura in self.illegal_auras() {
            if self
                .battlefield
                .find(aura.gid)
                .is_some_and(|group| group.state.bestowed)
            {
                self.end_bestow(aura.gid, &aura.qty);
                changed = true;
            } else {
                dying.push(aura);
            }
        }
        changed |= self.unattach_illegal_attachments();
        changed |= self.defeat_battles(&mut dying);
        let (protected, protector_question) = self.reassign_protectors(&mut dying);
        changed |= protected;
        dying.extend(self.finished_sagas());
        match self.put_into_graveyards(dying) {
            SbaOutcome::Asked => return SbaOutcome::Asked,
            SbaOutcome::Changed => changed = true,
            SbaOutcome::Unchanged => {}
        }
        if changed {
            return SbaOutcome::Changed;
        }
        if let Some(question) = protector_question {
            self.ask_protector(question.battle, question.controller, &question.candidates);
            return SbaOutcome::Asked;
        }
        if self.ask_command_zone_for_moved_commander() {
            return SbaOutcome::Asked;
        }
        self.apply_legend_rule_to_conflicts()
    }

    /// The game ends when one player is left, or in a draw when no player is (rule 104.2a and
    /// 104.4a).
    pub(crate) fn game_result(&self) -> Option<GameOver> {
        let alive: Vec<usize> = self
            .players
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.lost)
            .map(|(i, _)| i)
            .collect();
        match alive[..] {
            [winner] if self.players.len() > 1 => Some(GameOver {
                winner: Some(winner),
                reason: format!("Seat {} won: all other players lost.", winner + 1),
            }),
            [] => Some(GameOver {
                winner: None,
                reason: "Game drawn: all players lost simultaneously.".to_string(),
            }),
            _ => None,
        }
    }

    /// A player with 0 or less life, who drew from an empty library or who was dealt 21 combat
    /// damage by one commander loses the game (rules 704.5a, 704.5b and 704.6c).
    fn lose_players_out_of_life_or_cards(&mut self) -> bool {
        let commander_losers = self.commander_damage_losers();
        let mut newly_lost = Vec::new();
        for player in &mut self.players {
            let commander_loss = commander_losers.contains(&player.seat);
            if !player.lost
                && (player.life <= Qty::ZERO || player.drew_from_empty || commander_loss)
            {
                player.lost = true;
                let seat = player.seat;
                let reason = if player.drew_from_empty {
                    "Drew from empty library".to_string()
                } else if player.life > Qty::ZERO && commander_loss {
                    "Dealt too much combat damage by one commander".to_string()
                } else {
                    "Life total reached 0 or less".to_string()
                };
                self.log_events.push(LogEvent::PlayerLoss { seat, reason });
                newly_lost.push(seat);
            }
        }
        let changed = !newly_lost.is_empty();
        let still_playing = self.players.iter().filter(|p| !p.lost).count();
        if still_playing < 2 {
            return changed;
        }
        for seat in newly_lost {
            self.player_leaves_game(seat);
        }
        changed | self.exile_permanents_of_players_who_left()
    }

    /// Exiles what is still controlled by a player who left the game (rule 800.4a).
    pub(crate) fn exile_permanents_of_players_who_left(&mut self) -> bool {
        let leftover: Vec<GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|group| self.players[self.effective_controller(group)].lost)
            .map(|group| group.id)
            .collect();
        let mut changed = false;
        for gid in leftover {
            if let Some(pos) = self.battlefield.groups.iter().position(|g| g.id == gid) {
                let g = self.battlefield.groups.remove(pos);
                let mut state = g.state;
                self.reveal_if_face_down(&state);
                state.become_new_object();
                self.exile
                    .insert(state, g.qty, crate::PilePin::Unpinned, gid);
                changed = true;
            }
        }
        changed
    }

    /// A token in a zone other than the battlefield ceases to exist. An emblem is no token
    /// and stays in the command zone (rules 704.5d and 114.1).
    fn remove_tokens_outside_the_battlefield(&mut self) {
        let is_token = |kind: &ObjectKind| matches!(kind, ObjectKind::Token(_));
        for player in &mut self.players {
            player.hand.groups.retain(|g| !is_token(&g.state.kind));
            player.library.retain(|g| !is_token(&g.state.kind));
            player.graveyard.retain(|g| !is_token(&g.state.kind));
        }
        self.exile.groups.retain(|g| !is_token(&g.state.kind));
        self.command.groups.retain(|g| match &g.state.kind {
            ObjectKind::Token(def) => def.is_emblem,
            _ => true,
        });
        self.stack.retain(|g| !is_token(&g.state.kind));
    }

    /// +1/+1 and -1/-1 counters on one permanent cancel out in pairs (rule 704.5q).
    fn cancel_plus_and_minus_counters(&mut self) -> bool {
        let mut changed = false;
        for group in &mut self.battlefield.groups {
            let count = |kind| {
                group
                    .state
                    .counters
                    .get(&kind)
                    .cloned()
                    .unwrap_or(Qty::ZERO)
            };
            let (p1, m1) = (count(CounterKind::P1P1), count(CounterKind::M1M1));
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
        changed
    }

    /// A permanent with more counters of a kind than an ability allows loses the extra ones
    /// (rule 704.5r).
    fn trim_counters_over_their_limit(&mut self) -> bool {
        let mut trims: Vec<(GroupId, CounterKind, i64)> = Vec::new();
        for group in &self.battlefield.groups {
            self.with_characteristics(group, |chars| {
                for ab in chars.iter_abilities() {
                    let mtg_ir::Ability::Static(st) = ab else {
                        continue;
                    };
                    for m in &st.modifications {
                        if let mtg_ir::ContinuousModification::CounterLimit { counter, max } = m {
                            let have = group
                                .state
                                .counters
                                .get(counter)
                                .and_then(|q| q.to_i64())
                                .unwrap_or(0);
                            if have > i64::from(*max) {
                                trims.push((group.id, *counter, i64::from(*max)));
                            }
                        }
                    }
                }
            });
        }
        let mut changed = false;
        for (gid, counter, max) in trims {
            if let Some(g) = self.battlefield.find_mut(gid) {
                g.state.counters.insert(counter, Qty::Small(max));
                changed = true;
            }
        }
        changed
    }

    /// A creature with toughness 0 or less, or with lethal or deathtouch damage that is not
    /// indestructible, dies (rules 704.5f, 704.5g and 704.5h).
    fn creatures_with_lethal_damage(&self) -> (Vec<Doomed>, Vec<(GroupId, Qty)>, Vec<GroupId>) {
        let mut dying = Vec::new();
        let mut regen = Vec::new();
        let mut umbra_wearers = Vec::new();
        for group in &self.battlefield.groups {
            let creature = self.with_characteristics(group, |chars| {
                chars.card_types.contains(&CardType::Creature).then(|| {
                    (
                        chars.toughness.unwrap_or(0),
                        is_indestructible(&chars.keywords),
                        !chars.cant_be_regenerated
                            && (group.state.regeneration_shields > 0 || chars.static_regenerate),
                    )
                })
            });
            if let Some((toughness, indestructible, can_regen)) = creature {
                let lethal = !indestructible
                    && (group.state.marked_damage >= toughness || group.state.deathtouch_damage);
                if toughness <= 0 {
                    dying.push(Doomed::of(group));
                } else if lethal {
                    if can_regen {
                        regen.push((group.id, group.qty.clone()));
                    } else if self.has_umbra_armor(group.id) {
                        umbra_wearers.push(group.id);
                    } else {
                        dying.push(Doomed::of(group));
                    }
                }
            }
        }
        (dying, regen, umbra_wearers)
    }

    /// A planeswalker with no loyalty goes to the graveyard (rule 704.5i).
    fn planeswalkers_without_loyalty(&self) -> Vec<Doomed> {
        self.battlefield
            .groups
            .iter()
            .filter(|group| {
                self.with_characteristics(group, |c| c.card_types.contains(&CardType::Planeswalker))
                    && group
                        .state
                        .counters
                        .get(&CounterKind::Loyalty)
                        .is_none_or(|loyalty| loyalty.is_zero())
            })
            .map(Doomed::of)
            .collect()
    }

    /// With two or more world permanents, all but the newest go to the graveyard, and all of
    /// them when the newest are a tie (rule 704.5k).
    fn extra_world_permanents(&self) -> Vec<Doomed> {
        let worlds: Vec<&Group> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| self.with_characteristics(g, |c| c.supertypes.contains(&SuperType::World)))
            .collect();
        let world_count: i64 = worlds
            .iter()
            .map(|g| g.qty.to_i64().unwrap_or(1).max(1))
            .sum();
        if world_count <= 1 {
            return Vec::new();
        }
        let newest = worlds.iter().map(|g| g.timestamps.object.0).max();
        let newest: Vec<&&Group> = worlds
            .iter()
            .filter(|g| Some(g.timestamps.object.0) == newest)
            .collect();
        let keeps = match newest[..] {
            [only] if only.qty.to_i64() == Some(1) => Some(only.id),
            _ => None,
        };
        worlds
            .into_iter()
            .filter(|g| Some(g.id) != keeps)
            .map(Doomed::of)
            .collect()
    }

    /// A player who controls a permanent with "Start your engines!" and has no speed gets
    /// speed 1 (rule 702.179c).
    fn start_engines(&mut self) -> bool {
        if !self.may_have_keyword(mtg_ir::keyword::KeywordId::StartYourEngines) {
            return false;
        }
        let mut engines = vec![false; self.players.len()];
        for g in &self.battlefield.groups {
            if self.with_characteristics(g, |c| {
                c.keywords
                    .contains(&mtg_ir::keyword::KeywordId::StartYourEngines)
            }) {
                let c = self.effective_controller(g);
                if c < engines.len() {
                    engines[c] = true;
                }
            }
        }
        let mut changed = false;
        for (seat, has) in engines.into_iter().enumerate() {
            if has && self.players[seat].speed.is_none() && !self.players[seat].lost {
                self.players[seat].speed = Some(1);
                changed = true;
            }
        }
        if changed {
            self.bump_characteristics_generation();
        }
        changed
    }

    /// Of the Roles one player controls on one permanent, all but the newest go to the
    /// graveyard (rule 704.5z).
    fn older_roles(&self) -> Vec<Doomed> {
        let roles: Vec<(&Group, GroupId, usize)> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| self.with_characteristics(g, |c| has_subtype(c, "Role")))
            .filter_map(|g| Some((g, g.state.attached_to?, self.effective_controller(g))))
            .collect();
        let age = |role: &Group| (role.timestamps.object, role.id);
        roles
            .iter()
            .filter_map(|(role, host, controller)| {
                let newest = roles.iter().all(|(other, other_host, other_controller)| {
                    other_host != host || other_controller != controller || age(other) <= age(role)
                });
                let mut older = Doomed::of(role);
                if newest {
                    older.qty = &older.qty - &Qty::ONE;
                }
                (!older.qty.is_zero()).then_some(older)
            })
            .collect()
    }

    /// An Aura attached to nothing, to an object that is gone or to an object it cannot
    /// enchant goes to the graveyard (rule 704.5m).
    fn illegal_auras(&self) -> Vec<Doomed> {
        let mut dying = Vec::new();
        for group in &self.battlefield.groups {
            let enchant_filter = self.enchant_filter_of(group);
            let enchants_players = self.enchants_players(group);
            let is_aura = enchant_filter.is_some()
                || enchants_players
                || self.with_characteristics(group, |c| has_subtype(c, "Aura"));
            if !is_aura {
                continue;
            }
            let dies = if let Some(seat) = group.state.attached_to_player {
                !self.can_enchant_player(group, seat)
            } else {
                match group
                    .state
                    .attached_to
                    .and_then(|id| self.battlefield.find(id))
                {
                    None => true,
                    Some(host) => {
                        enchants_players
                            || enchant_filter.as_ref().is_some_and(|filter| {
                                !self.matches_filter_static(
                                    host,
                                    filter,
                                    self.effective_controller(group),
                                )
                            })
                            || self.protection_detaches(host, group)
                    }
                }
            };
            if dies {
                dying.push(Doomed::of(group));
            }
        }
        dying
    }

    /// Equipment and Fortifications attached illegally become unattached, and so does any
    /// other permanent that is not an Aura, Equipment or Fortification (rules 704.5n and
    /// 704.5p).
    fn unattach_illegal_attachments(&mut self) -> bool {
        let mut unattach = Vec::new();
        for group in &self.battlefield.groups {
            let (is_equipment, is_fortification, is_creature) =
                self.with_characteristics(group, |c| {
                    (
                        has_subtype(c, "Equipment"),
                        has_subtype(c, "Fortification"),
                        c.card_types.contains(&CardType::Creature),
                    )
                });
            if !(is_equipment || is_fortification) {
                continue;
            }
            let Some(target_gid) = group.state.attached_to else {
                continue;
            };
            let illegal = match self.battlefield.find(target_gid) {
                None => true,
                Some(_) if is_equipment && is_creature => true,
                Some(target_group) => {
                    let wanted = if is_fortification {
                        CardType::Land
                    } else {
                        CardType::Creature
                    };
                    !self.with_characteristics(target_group, |c| c.card_types.contains(&wanted))
                        || self.protection_detaches(target_group, group)
                }
            };
            if illegal {
                unattach.push((group.id, group.qty.clone()));
            }
        }
        for group in &self.battlefield.groups {
            if group.state.attached_to.is_none() || unattach.iter().any(|(id, _)| *id == group.id) {
                continue;
            }
            let chars = self.compute_characteristics(group);
            let is_aura = chars
                .subtypes
                .iter()
                .any(|s| s.eq_ignore_ascii_case("Aura"));
            let is_equipment = chars.subtypes.iter().any(|s| {
                s.eq_ignore_ascii_case("Equipment") || s.eq_ignore_ascii_case("Fortification")
            });
            let is_battle = chars.card_types.contains(&CardType::Battle);
            let is_creature = chars.card_types.contains(&CardType::Creature);
            if is_battle || (!is_aura && (is_creature || !is_equipment)) {
                unattach.push((group.id, group.qty.clone()));
            }
        }
        let changed = !unattach.is_empty();
        for (id, qty) in unattach {
            self.set_attachment(id, &qty, None);
        }
        changed
    }

    /// A battle with no defense counters is defeated. A Siege is announced first and waits
    /// for its triggered abilities to leave the stack (rule 704.5v).
    fn defeat_battles(&mut self, dying: &mut Vec<Doomed>) -> bool {
        let mut announce = Vec::new();
        for group in &self.battlefield.groups {
            let (battle, siege) = self.with_characteristics(group, |c| {
                (
                    c.card_types.contains(&CardType::Battle),
                    has_subtype(c, "Siege"),
                )
            });
            if !battle {
                continue;
            }
            let defense = group
                .state
                .counters
                .get(&CounterKind::Defense)
                .cloned()
                .unwrap_or(Qty::ZERO);
            if !defense.is_zero() {
                continue;
            }
            if !siege {
                dying.push(Doomed::of(group));
                self.game_events.push(GameEvent {
                    kind: GameEventKind::BattleDefeated { battle: group.id },
                    qty: group.qty.clone(),
                });
            } else if !group.state.defeated {
                announce.push((group.id, group.qty.clone()));
            } else if !self.has_abilities_in_flight(group.id) {
                dying.push(Doomed::of(group));
            }
        }
        let mut changed = false;
        for (gid, qty) in announce {
            if let Some(new_gid) = self.modify_battlefield_state(gid, &qty, |s| s.defeated = true) {
                self.game_events.push(GameEvent {
                    kind: GameEventKind::BattleDefeated { battle: new_gid },
                    qty,
                });
                changed = true;
            }
        }
        changed
    }

    fn has_abilities_in_flight(&self, battle: GroupId) -> bool {
        self.stack.iter_top_to_bottom().any(|item| {
            matches!(&item.state.kind, ObjectKind::Ability(a) if a.source_group_id == battle)
        }) || self
            .pending_triggers
            .iter()
            .any(|pt| pt.source_group_id == battle)
            || self.game_events.iter().any(|ev| {
                matches!(&ev.kind, GameEventKind::BattleDefeated { battle: b } if *b == battle)
            })
    }

    /// A battle that is not attacked and has no legal protector gets a new one, or goes to the
    /// graveyard when no player can protect it (rule 704.5w).
    /// Returns whether a battle got its only possible protector or none, and the first battle
    /// whose controller has to choose one.
    fn reassign_protectors(
        &mut self,
        dying: &mut Vec<Doomed>,
    ) -> (bool, Option<ProtectorQuestion>) {
        let mut reprotect: Vec<(GroupId, usize, Vec<usize>)> = Vec::new();
        for group in &self.battlefield.groups {
            let (battle, siege) = self.with_characteristics(group, |c| {
                (
                    c.card_types.contains(&CardType::Battle),
                    has_subtype(c, "Siege"),
                )
            });
            if !battle {
                continue;
            }
            let attacked =
                self.battlefield.groups.iter().any(|a| {
                    a.state.attacking == Some(crate::combat::AttackTarget::Battle(group.id))
                });
            if attacked {
                continue;
            }
            let controller = self.effective_controller(group);
            let candidates = self.protector_candidates(controller, siege);
            match group.state.protector {
                Some(p) if candidates.contains(&p) => {}
                _ => reprotect.push((group.id, controller, candidates)),
            }
        }
        let mut changed = false;
        let mut question = None;
        for (gid, controller, candidates) in reprotect {
            match candidates[..] {
                [] => {
                    if let Some(g) = self.battlefield.find(gid) {
                        dying.push(Doomed::of(g));
                    }
                    changed = true;
                }
                [only] => {
                    self.set_protector(gid, only);
                    changed = true;
                }
                _ => {
                    question.get_or_insert(ProtectorQuestion {
                        battle: gid,
                        controller,
                        candidates,
                    });
                }
            }
        }
        (changed, question)
    }

    /// A Saga with as many lore counters as its last chapter number goes to the graveyard once
    /// no chapter ability of it waits to trigger or resolve (rule 714.4). In a pile, each waiting
    /// ability keeps one Saga.
    fn finished_sagas(&self) -> Vec<Doomed> {
        let mut dying = Vec::new();
        for group in &self.battlefield.groups {
            if !self.with_characteristics(group, |c| has_subtype(c, "Saga")) {
                continue;
            }
            let lore = group
                .state
                .counters
                .get(&CounterKind::Lore)
                .cloned()
                .unwrap_or(Qty::ZERO);
            let max_chapter = self.final_chapter(group.id);
            if max_chapter == 0 || lore < Qty::Small(max_chapter as i64) {
                continue;
            }
            let mut waiting: BTreeMap<Option<usize>, Qty> = BTreeMap::new();
            for item in self.stack.iter_top_to_bottom() {
                if let ObjectKind::Ability(ability) = &item.state.kind
                    && ability.source_group_id == group.id
                {
                    *waiting.entry(ability.ability_index).or_insert(Qty::ZERO) += item.qty.clone();
                }
            }
            let kept = waiting.into_values().max().unwrap_or(Qty::ZERO);
            let has_pending = self
                .pending_triggers
                .iter()
                .any(|pt| pt.source_group_id == group.id);
            let has_event = self.game_events.iter().any(|ev| {
                matches!(
                    &ev.kind,
                    GameEventKind::SagaChapter { saga, .. } if *saga == group.id
                )
            });
            if kept < group.qty && !has_pending && !has_event {
                dying.push(Doomed {
                    qty: &group.qty - &kept,
                    ..Doomed::of(group)
                });
            }
        }
        dying
    }

    /// Puts the permanents that state-based actions destroy into their owners' graveyards.
    fn put_into_graveyards(&mut self, dying: Vec<Doomed>) -> SbaOutcome {
        for doomed in &dying {
            self.record_battlefield_lki(doomed.gid, doomed.state.clone());
        }
        let ids: Vec<_> = dying.iter().map(|doomed| doomed.gid).collect();
        self.hold_replacements_of(&ids);
        let mut outcome = SbaOutcome::Unchanged;
        for doomed in dying {
            outcome = SbaOutcome::Changed;
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                under: None,
                object: doomed.gid,
                from: ZoneId::Battlefield,
                to: ZoneId::Graveyard(doomed.state.owner.0),
                qty: doomed.qty,
            });
            if self.pending_request.is_some() {
                return SbaOutcome::Asked;
            }
        }
        self.release_held_replacements();
        outcome
    }

    /// A player with two or more legendary permanents with the same name keeps one of them
    /// (rule 704.5j).
    fn apply_legend_rule_to_conflicts(&mut self) -> SbaOutcome {
        let mut outcome = SbaOutcome::Unchanged;
        let left = std::mem::take(&mut self.legend_moves_left);
        if !left.is_empty() {
            self.put_away_legends(left);
            outcome = SbaOutcome::Changed;
            if self.pending_request.is_some() {
                return SbaOutcome::Asked;
            }
        }
        for (seat, name, options) in self.legend_conflicts() {
            let [only] = options[..] else {
                self.pending_request = Some(DecisionRequest::ChooseLegend {
                    seat,
                    name,
                    options,
                });
                return SbaOutcome::Asked;
            };
            self.apply_legend_rule(&options, only);
            outcome = SbaOutcome::Changed;
            if self.pending_request.is_some() {
                return SbaOutcome::Asked;
            }
        }
        outcome
    }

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
            let Some(entry) = self.lands_arrived_this_turn.iter_mut().find(|a| {
                a.card_id == card_id && a.seat == seat && a.not_yet_creatures.is_positive()
            }) else {
                continue;
            };
            let take = entry.not_yet_creatures.clone().min(qty);
            entry.not_yet_creatures = &entry.not_yet_creatures - &take;
            self.modify_battlefield_state(gid, &take, |s| s.summoning_sick = true);
            changed = true;
        }
        changed
    }

    pub(crate) fn sync_static_copy_effects(&mut self) -> bool {
        let mut updates = Vec::new();
        for g in &self.battlefield.groups {
            let Some(mtg_ir::ChosenValue::Object { id }) = g.state.chosen else {
                continue;
            };
            let chosen = crate::object::GroupId(id);
            if g.state.chosen_copy.is_none()
                && self
                    .battlefield
                    .groups
                    .iter()
                    .any(|target| self.static_copy_applies(g, target))
                && let Some(values) = self.copiable_values_of(chosen)
            {
                let art = self.art_source_of_object(chosen);
                updates.push((g.id, Box::new(crate::copy::FixedCopy { values, art })));
            }
        }
        if updates.is_empty() {
            return false;
        }
        for (gid, copy) in updates {
            if let Some(g) = self.battlefield.find_mut(gid) {
                g.state.chosen_copy = Some(copy);
            }
        }
        self.bump_characteristics_generation();
        true
    }

    fn is_on_another_side_than_in_combat(&self, combatant: GroupId, controller: usize) -> bool {
        let attacks_for_another = controller != self.active_player
            && self
                .attacks
                .iter()
                .any(|attack| attack.attacker_group == combatant);
        attacks_for_another
            || self
                .blocks
                .iter()
                .filter(|block| block.blocker_group == combatant)
                .filter_map(|block| {
                    self.attacks
                        .iter()
                        .find(|attack| attack.attacker_group == block.attacker_group)
                })
                .any(|attack| attack.defender_seat != controller)
    }

    fn remove_changed_permanents_from_combat(&mut self) -> bool {
        let leaving: Vec<crate::object::GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| g.state.attacking.is_some() || g.state.blocking.is_some())
            .filter(|g| {
                let chars = self.compute_characteristics(g);
                !chars.card_types.contains(&CardType::Creature)
                    || self.is_on_another_side_than_in_combat(g.id, chars.controller)
            })
            .map(|g| g.id)
            .collect();
        if leaving.is_empty() {
            return false;
        }
        for gid in &leaving {
            self.remove_group_from_combat(*gid);
        }
        self.bump_characteristics_generation();
        true
    }

    pub(crate) fn remove_group_from_combat(&mut self, gid: GroupId) {
        self.attacks.retain(|a| a.attacker_group != gid);
        self.blocks.retain(|b| b.blocker_group != gid);
        self.blocked_attackers.remove(&gid);
        if let Some(g) = self.battlefield.groups.iter_mut().find(|g| g.id == gid) {
            g.state.attacking = None;
            g.state.unblocked = false;
            g.state.band = None;
            g.state.blocking = None;
        }
    }

    pub(crate) fn end_combat(&mut self) {
        use mtg_ir::continuous::EffectDuration;
        let expired: Vec<_> = self
            .continuous_effects
            .iter()
            .filter(|e| e.duration == EffectDuration::UntilEndOfCombat)
            .cloned()
            .collect();
        self.end_effects(&expired);
        self.replacement_effects
            .retain(|e| e.duration != EffectDuration::UntilEndOfCombat);
        for g in &mut self.battlefield.groups {
            g.state.attacking = None;
            g.state.unblocked = false;
            g.state.band = None;
            g.state.last_defender = None;
            g.state.had_to_attack = false;
            g.state.blocking = None;
        }
        self.bump_characteristics_generation();
        self.end_lasting_mana();
        self.attacks.clear();
        self.combat_defenders_by_attacker.clear();
        self.players_attacked_this_combat.clear();
        self.blocks.clear();
        self.blocked_attackers.clear();
        self.combat_damage_events.clear();
        self.release_pins();
    }

    pub(crate) fn release_pins(&mut self) {
        if !self.stack.is_empty()
            || !self.attacks.is_empty()
            || !self.blocks.is_empty()
            || !self.game_events.is_empty()
            || !self.pending_triggers.is_empty()
        {
            return;
        }
        let held = self.held_groups();
        for g in &mut self.battlefield.groups {
            if !held.contains(&g.id) {
                g.pinned = false;
            }
        }
        self.battlefield.merge_equal_unpinned();
    }

    /// Removes a player who lost or conceded from the game (rule 800.4a).
    pub(crate) fn player_leaves_game(&mut self, seat: usize) {
        self.announce_player_left(seat);
        self.remove_objects_owned_by(seat);
        self.end_control_effects_of(seat);
        self.exile_stack_objects_of(seat);
        self.exile_permanents_controlled_by(seat);
        self.remove_from_combat_for(seat);
        self.drop_triggers_of(seat);
        self.drop_choices_of(seat);
        self.drop_defender(seat);
        self.pass_turn_parts_of(seat);
    }

    /// The game learns the player lost, and the monarch and the initiative pass on.
    fn announce_player_left(&mut self, seat: usize) {
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::LosesGame { player: seat },
            qty: Qty::ONE,
        });
        self.collect_triggers();
        self.monarch_leaves_game(seat);
        self.initiative_leaves_game(seat);
    }

    /// The objects the player owns leave the game (rule 800.4a).
    fn remove_objects_owned_by(&mut self, seat: usize) {
        let owner = PlayerId(seat);
        self.reveal_face_down_objects(Some(owner));
        self.remove_player_objects(seat);
        self.release_held_exiles();
    }

    /// Effects that give the player control of objects end (rule 800.4a).
    fn end_control_effects_of(&mut self, seat: usize) {
        let control_effects_to_remove: Vec<crate::continuous::EffectId> = self
            .continuous_effects
            .iter()
            .filter(|e| {
                matches!(
                    e.modification,
                    mtg_ir::continuous::ContinuousModification::ChangeController(p)
                    if p == seat
                )
            })
            .map(|e| e.id)
            .collect();
        self.continuous_effects
            .retain(|e| !control_effects_to_remove.contains(&e.id));
        if !control_effects_to_remove.is_empty() {
            self.bump_characteristics_generation();
        }
    }

    /// Abilities the player controls leave the stack, and spells the player controls are exiled
    /// (rule 800.4a).
    fn exile_stack_objects_of(&mut self, seat: usize) {
        self.stack.retain(|r| {
            let ctrl = match &r.state.kind {
                ObjectKind::Ability(a) => a.controller.0,
                _ => r.state.controller.0,
            };
            ctrl != seat || matches!(r.state.kind, ObjectKind::Card(_))
        });

        let stack_to_exile: Vec<GroupId> = self
            .stack
            .iter_top_to_bottom()
            .filter(|r| {
                let ctrl = match &r.state.kind {
                    ObjectKind::Ability(a) => a.controller.0,
                    _ => r.state.controller.0,
                };
                ctrl == seat
            })
            .map(|r| r.id)
            .collect();
        for gid in stack_to_exile {
            if let Some(r) = self.stack.remove_group(gid) {
                let mut state = r.state;
                self.reveal_if_face_down(&state);
                state.become_new_object();
                self.exile
                    .insert(state, r.qty, crate::PilePin::Unpinned, gid);
            }
        }
    }

    /// Permanents the player still controls are exiled (rule 800.4a).
    fn exile_permanents_controlled_by(&mut self, seat: usize) {
        let bf_to_exile: Vec<GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| {
                let ctrl = self.effective_controller(g);
                ctrl == seat || self.players[ctrl].lost
            })
            .map(|g| g.id)
            .collect();
        for gid in bf_to_exile {
            if let Some(pos) = self.battlefield.groups.iter().position(|g| g.id == gid) {
                let g = self.battlefield.groups.remove(pos);
                let mut state = g.state;
                self.reveal_if_face_down(&state);
                state.become_new_object();
                self.exile
                    .insert(state, g.qty, crate::PilePin::Unpinned, gid);
            }
        }
        self.bump_characteristics_generation();
    }

    /// Creatures of the player and creatures attacking the player or what the player protects leave
    /// combat.
    fn remove_from_combat_for(&mut self, seat: usize) {
        let owner = PlayerId(seat);
        let mut attackers_removed = Vec::new();
        for a in &self.attacks {
            if a.defender_seat == seat {
                attackers_removed.push(a.attacker_group);
            } else if let Some(g) = self.battlefield.find(a.attacker_group) {
                if g.state.owner == owner || self.effective_controller(g) == seat {
                    attackers_removed.push(a.attacker_group);
                }
            } else {
                attackers_removed.push(a.attacker_group);
            }
        }
        self.attacks
            .retain(|a| !attackers_removed.contains(&a.attacker_group));
        for gid in &attackers_removed {
            self.blocked_attackers.remove(gid);
            if let Some(g) = self.battlefield.groups.iter_mut().find(|g| g.id == *gid) {
                g.state.attacking = None;
                g.state.unblocked = false;
                g.state.band = None;
            }
        }

        let mut blockers_removed = Vec::new();
        for b in &self.blocks {
            if let Some(g) = self.battlefield.find(b.blocker_group) {
                if g.state.owner == owner || self.effective_controller(g) == seat {
                    blockers_removed.push(b.blocker_group);
                }
            } else {
                blockers_removed.push(b.blocker_group);
            }
        }
        self.blocks
            .retain(|b| !blockers_removed.contains(&b.blocker_group));

        let alive_pw_or_battle: std::collections::HashSet<GroupId> =
            self.battlefield.groups.iter().map(|g| g.id).collect();
        for g in &mut self.battlefield.groups {
            if let Some(target) = g.state.attacking {
                match target {
                    crate::combat::AttackTarget::Player(s) if s == seat => {
                        g.state.attacking = None;
                        g.state.unblocked = false;
                        g.state.band = None;
                    }
                    crate::combat::AttackTarget::Planeswalker(pw)
                    | crate::combat::AttackTarget::Battle(pw) => {
                        if !alive_pw_or_battle.contains(&pw) {
                            g.state.attacking = None;
                            g.state.unblocked = false;
                            g.state.band = None;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Triggered abilities the player controls never go on the stack (rule 800.4a).
    fn drop_triggers_of(&mut self, seat: usize) {
        self.pending_triggers.retain(|pt| pt.controller != seat);
        self.delayed_triggers.retain(|dt| dt.controller != seat);
        let granted_to_remove: Vec<GroupId> = self
            .granted_triggers
            .iter()
            .filter(|gt| {
                self.battlefield
                    .find(gt.target)
                    .is_none_or(|g| self.effective_controller(g) == seat)
            })
            .map(|gt| gt.target)
            .collect();
        self.granted_triggers
            .retain(|gt| !granted_to_remove.contains(&gt.target));
    }

    /// Choices the player was making end, and effects waiting for them go on without them.
    fn drop_choices_of(&mut self, seat: usize) {
        if matches!(
            self.pending_request,
            Some(DecisionRequest::ChooseModes { seat: s, .. }) if s == seat
        ) && self
            .pending_modal_trigger
            .as_ref()
            .is_some_and(|pt| pt.controller != seat)
            && let Some(pt) = self.pending_modal_trigger.take()
        {
            self.pending_request = None;
            self.begin_modal_trigger(pt);
        }

        if let Some(ref req) = self.pending_request {
            match req {
                DecisionRequest::PayWard { seat: s, spell, .. } if *s == seat => {
                    let sp = *spell;
                    self.counter_stack_object(sp, &Qty::ONE);
                    self.pending_request = None;
                }
                DecisionRequest::PayUnless { seat: s, .. } if *s == seat => {
                    if let Some(mut res) = self.pending_resolution.take() {
                        if matches!(
                            res.context.pending,
                            Some(crate::resolution::PendingResolutionChoice::Unless(_))
                        ) && let Some(crate::resolution::PendingResolutionChoice::Unless(unless)) =
                            res.context.pending.take()
                            && !unless.if_paid
                        {
                            self.run_effects(&unless.effects, res.controller, &mut res.context);
                        }
                        self.pending_resolution = Some(res);
                        self.continue_resolution();
                        self.release_pins();
                    }
                    self.pending_request = None;
                }
                _ if req.seat() == Some(seat) => {
                    self.pending_request = None;
                }
                _ => {}
            }
        }

        if let Some(ref cast) = self.pending_cast {
            if cast.seat == seat {
                self.pending_cast = None;
                self.cast_checkpoint = None;
            }
        }
        if let Some(ref pr) = self.pending_resolution {
            if pr.controller == seat {
                self.pending_resolution = None;
                self.release_pins();
            }
        }
        if self
            .pending_modal_trigger
            .as_ref()
            .is_some_and(|pt| pt.controller == seat)
        {
            self.pending_modal_trigger = None;
        }
        if let Some(ref pt) = self.pending_trigger {
            if pt.controller == seat {
                self.pending_trigger = None;
            }
        }
        self.drop_waiting_draws(seat);
        self.drop_command_zone_questions(seat);
        self.pending_arrangements.retain(|a| a.chooser != seat);
        self.pending_sticker_keepers.retain(|k| k.owner != seat);
        self.drop_replacement_choices(seat);
        self.color_questions
            .retain(|q| q.request.as_ref().and_then(DecisionRequest::seat) != Some(seat));
        if let Some((_, ref req)) = self.pending_activation {
            if req.seat() == Some(seat) {
                self.pending_activation = None;
                self.clear_activation_answers();
            }
        }
        if let Some(ref pec) = self.pending_enter_copy {
            if pec.event.affected_player(self) == seat {
                self.pending_enter_copy = None;
                self.pending_protector = None;
            }
        }
        let waiting = std::mem::take(&mut self.turn_up_choices);
        self.turn_up_choices = waiting
            .into_iter()
            .filter(|(gid, _)| {
                self.battlefield
                    .find(*gid)
                    .is_some_and(|g| self.effective_controller(g) != seat)
            })
            .collect();
    }

    /// The player and what the player controls or protects can no longer be attacked.
    fn drop_defender(&mut self, seat: usize) {
        if let Some(DecisionRequest::DeclareAttackers {
            seat: att_seat,
            legal_attackers,
            mut defenders,
            mut attack_costs,
            band_rules,
        }) = self.pending_request.clone()
        {
            defenders.retain(|d| match d {
                crate::combat::AttackTarget::Player(s) => *s != seat,
                crate::combat::AttackTarget::Planeswalker(gid) => self
                    .battlefield
                    .find(*gid)
                    .is_some_and(|g| self.effective_controller(g) != seat),
                crate::combat::AttackTarget::Battle(gid) => self
                    .battlefield
                    .find(*gid)
                    .and_then(|g| g.state.protector)
                    .is_some_and(|p| p != seat),
            });
            attack_costs.retain(|(d, _)| defenders.contains(d));
            self.pending_request = Some(DecisionRequest::DeclareAttackers {
                seat: att_seat,
                legal_attackers,
                defenders,
                attack_costs,
                band_rules,
            });
        }
    }

    /// Priority passes on, and a combat the player was declaring ends.
    fn pass_turn_parts_of(&mut self, seat: usize) {
        if self.active_player == seat || self.priority_player == Some(seat) {
            self.priority_player = Some(self.next_alive(seat));
        }

        if self.active_player == seat
            && matches!(self.step, Step::BeginningOfCombat | Step::DeclareAttackers)
        {
            self.declared_attackers_this_step = true;
            self.step = Step::EndOfCombat;
        }
    }

    pub(crate) fn remove_player_objects(&mut self, seat: usize) {
        let player = &mut self.players[seat];
        player.hand.groups.clear();
        player.library.clear();
        player.graveyard.clear();
        let owner = PlayerId(seat);
        self.battlefield.groups.retain(|g| g.state.owner != owner);
        self.phased_out.retain(|p| p.group.state.owner != owner);
        self.exile.groups.retain(|g| g.state.owner != owner);
        self.command.groups.retain(|g| g.state.owner != owner);
        self.stack.retain(|g| g.state.owner != owner);
        self.outside_game.groups.retain(|g| g.state.owner != owner);
    }
}

impl Game {
    pub(crate) fn apply_concede(&mut self, seat: usize) -> Result<(), DecisionError> {
        if seat >= self.players.len() || self.players[seat].lost {
            return Err(DecisionError::InvalidDecision(
                "Player has already lost or seat is invalid".to_string(),
            ));
        }
        self.players[seat].lost = true;
        self.eliminations.observe_players(&self.players);
        self.log_events.push(LogEvent::PlayerLoss {
            seat,
            reason: "Conceded".to_string(),
        });
        self.decision_log.push(Decision::Concede { seat });

        self.player_leaves_game(seat);
        if let Some(game_over) = self.game_result() {
            self.end_game(game_over);
        }
        Ok(())
    }

    pub(crate) fn apply_choose_legend(
        &mut self,
        keep: crate::object::GroupId,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseLegend { options, .. }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing a legendary permanent to keep".to_string(),
            ));
        };
        if !options.contains(&keep) {
            return Err(DecisionError::InvalidDecision(
                "That permanent is not one of the choices".to_string(),
            ));
        }
        self.pending_request = None;
        self.apply_legend_rule(&options, keep);
        self.decision_log.push(Decision::ChooseLegend { keep });
        Ok(())
    }
}
