//! State-Based Actions (Rule 704) and cleanup.

use crate::continuous::ComputedCharacteristics;
use crate::decision::{Decision, DecisionError};
use crate::decision::{DecisionRequest, GameOver};
use crate::events::{GameEvent, GameEventKind};
use crate::game::*;
use crate::game::{Game, LogEvent};
use crate::keywords::is_indestructible;
use crate::object::{GroupId, ObjectKind, PlayerId};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::turn::Step;
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::Trigger;
use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::obj_ref::CounterKind;
use mtg_ir::trigger::EventPattern;

fn has_subtype(chars: &ComputedCharacteristics, subtype: &str) -> bool {
    chars
        .subtypes
        .iter()
        .any(|s| s.eq_ignore_ascii_case(subtype))
}

impl Game {
    /// The legendary permanents that break the legend rule (rule 704.5j): for each player and
    /// name, the piles of legendary permanents with that name the player controls, when they
    /// hold two or more objects.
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

    /// The players who may protect a battle its `controller` controls: the opponents of a
    /// Siege's controller, and only the controller for a battle with no battle type
    /// (rules 310.9a and 310.12a), in turn order after the controller.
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

    /// State-based actions check loop (rule 704).
    pub fn check_state_based_actions(&mut self) -> Option<GameOver> {
        // A permanent that is still choosing what it copies is not a 0/0 yet (rule 614.12).
        if self.pending_enter_copy.is_some() {
            return None;
        }
        // What happened before this check triggers abilities now, while the permanents that
        // saw it are still there (rule 603.2), not after the checks have removed them.
        self.collect_triggers();
        let player_count = self.players.len();

        loop {
            let mut changed = false;
            self.track_control_changes();
            if self.check_game_end_actions() {
                changed = true;
            }
            if self.settle_new_land_creatures() {
                changed = true;
            }
            if self.sync_static_copy_effects() {
                changed = true;
            }
            if self.sync_prepare_copies() {
                changed = true;
            }

            // Rule 704.5a: Life <= 0; Rule 704.5b: Drew from empty library
            // Rule 704.6c: a player dealt enough combat damage by one commander loses.
            let commander_losers = self.commander_damage_losers();
            let mut newly_lost = Vec::new();
            for player in &mut self.players {
                let commander_loss = commander_losers.contains(&player.seat);
                if !player.lost
                    && (player.life <= Qty::ZERO || player.drew_from_empty || commander_loss)
                {
                    player.lost = true;
                    changed = true;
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
            // Rule 800.4a: a player who loses leaves the game with everything they own, but only
            // when the game goes on. When it ends (rule 104.2a), the table stays as it was.
            let still_playing = self.players.iter().filter(|p| !p.lost).count();
            if still_playing >= 2 {
                for seat in newly_lost {
                    self.player_leaves_game(seat);
                }

                // Rule 800.4c: If a permanent on the battlefield is controlled by a player who has left, it is exiled.
                let mut exiled_leftover = Vec::new();
                for group in &self.battlefield.groups {
                    let ctrl = self.effective_controller(group);
                    if self.players[ctrl].lost {
                        exiled_leftover.push(group.id);
                    }
                }
                for gid in exiled_leftover {
                    if let Some(pos) = self.battlefield.groups.iter().position(|g| g.id == gid) {
                        let g = self.battlefield.groups.remove(pos);
                        let mut state = g.state;
                        self.reveal_if_face_down(&state);
                        state.become_new_object();
                        self.exile.insert(state, g.qty, false, gid);
                        changed = true;
                    }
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
            // An emblem is a token-like object that stays in the command zone (rule 114.4).
            self.command.groups.retain(|g| match &g.state.kind {
                ObjectKind::Token(def) => def.name == "Emblem",
                _ => true,
            });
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

            // Rules 122.4 and 704.5r: a permanent that can't have more than N counters of a kind loses
            // the extra ones.
            let mut trims: Vec<(GroupId, CounterKind, i64)> = Vec::new();
            for group in &self.battlefield.groups {
                self.with_characteristics(group, |chars| {
                    for ab in &chars.abilities {
                        let mtg_ir::Ability::Static(st) = ab else {
                            continue;
                        };
                        for m in &st.modifications {
                            if let mtg_ir::ContinuousModification::CounterLimit { counter, max } = m
                            {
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
            for (gid, counter, max) in trims {
                if let Some(g) = self.battlefield.find_mut(gid) {
                    g.state.counters.insert(counter, Qty::Small(max));
                    changed = true;
                }
            }

            // Rule 704.5f & 704.5g & 704.5h: Creature death from toughness <= 0, lethal damage, or deathtouch damage
            let mut dead_groups = Vec::new();
            for group in &self.battlefield.groups {
                let creature = self.with_characteristics(group, |chars| {
                    chars.card_types.contains(&CardType::Creature).then(|| {
                        (
                            chars.toughness.unwrap_or(0),
                            is_indestructible(&chars.keywords),
                        )
                    })
                });
                if let Some((eff_toughness, indestructible)) = creature {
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
                    .with_characteristics(group, |c| c.card_types.contains(&CardType::Planeswalker))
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

            // Rule 309.6: a dungeon whose marker is on its bottommost room is removed.
            if self.remove_finished_dungeons() {
                changed = true;
            }

            // Rule 303.4f: an Aura that entered without being cast is attached as it enters.
            if self.settle_unattached_aura() {
                if self.pending_request.is_some() {
                    return None;
                }
                changed = true;
            }

            // Rules 508.4 and 508.7: creatures put onto the battlefield attacking, and
            // attackers that reselect, choose what they attack.
            if self.settle_combat_entries() {
                if self.pending_request.is_some() {
                    return None;
                }
                changed = true;
            }

            self.settle_library_top_identity();

            // Rule 401.4: the owner arranges cards put into a library together.
            if self.settle_library_order() {
                return None;
            }
            // Rule 704.5k: the world rule. Only the world permanent that has been one for the
            // shortest time stays, and a tie sends them all. Group ids grow as permanents enter.
            let worlds: Vec<_> = self
                .battlefield
                .groups
                .iter()
                .filter(|g| {
                    self.with_characteristics(g, |c| c.supertypes.contains(&SuperType::World))
                })
                .collect();
            let world_count: i64 = worlds
                .iter()
                .map(|g| g.qty.to_i64().unwrap_or(1).max(1))
                .sum();
            if world_count > 1 {
                let newest = worlds.iter().map(|g| g.id).max();
                let keeps = newest.filter(|id| {
                    worlds
                        .iter()
                        .any(|g| g.id == *id && g.qty.to_i64() == Some(1))
                });
                for g in &worlds {
                    if Some(g.id) != keeps {
                        dead_groups.push((g.id, g.qty.clone(), g.state.clone()));
                    }
                }
            }

            // Rule 704.5u: creatures get a sector designation while a permanent with space
            // sculptor is on the battlefield.
            if !changed {
                if let Some(request) = self.sector_request() {
                    self.pending_request = Some(request);
                    return None;
                }
            }

            // Rule 704.5aa: a player who controls a permanent with start your engines! and has
            // no speed gets speed 1.
            {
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
                for (seat, has) in engines.into_iter().enumerate() {
                    if has && self.players[seat].speed.is_none() && !self.players[seat].lost {
                        self.players[seat].speed = Some(1);
                        changed = true;
                    }
                }
            }

            // Rule 704.5z: when a permanent has more than one Role from the same controller,
            // all but the newest go to the graveyard. Group ids grow as permanents enter.
            {
                let mut roles: Vec<(crate::object::GroupId, crate::object::GroupId, usize)> =
                    Vec::new();
                for g in &self.battlefield.groups {
                    let Some(host) = g.state.attached_to else {
                        continue;
                    };
                    if self.with_characteristics(g, |c| has_subtype(c, "Role")) {
                        roles.push((g.id, host, self.effective_controller(g)));
                    }
                }
                for (id, host, ctrl) in &roles {
                    let newer = roles
                        .iter()
                        .any(|(o, h, c)| h == host && c == ctrl && o > id);
                    if newer && let Some(g) = self.battlefield.find(*id) {
                        dead_groups.push((g.id, g.qty.clone(), g.state.clone()));
                    }
                }
            }

            // Rule 704.5m: Aura not attached or attached to illegal object goes to graveyard
            for group in &self.battlefield.groups {
                let enchant_filter = self.enchant_filter_of(&group.state);
                let is_aura = enchant_filter.is_some()
                    || self.with_characteristics(group, |c| has_subtype(c, "Aura"));
                if is_aura {
                    let dies = match group.state.attached_to {
                        None => true,
                        Some(target_gid) => match self.battlefield.find(target_gid) {
                            None => true,
                            Some(target_group) => enchant_filter.as_ref().is_some_and(|filter| {
                                !self.matches_filter_static(
                                    target_group,
                                    filter,
                                    self.effective_controller(group),
                                )
                            }),
                        },
                    };
                    if dies {
                        dead_groups.push((group.id, group.qty.clone(), group.state.clone()));
                    }
                }
            }

            // Rules 704.5n and 301.5c: Equipment on an illegal permanent becomes unattached. Who
            // controls the creature does not matter once it is attached (rules 301.5b, 301.5d).
            let mut unattach_equip = Vec::new();
            for group in &self.battlefield.groups {
                let (is_equipment, is_fortification, is_creature) =
                    self.with_characteristics(group, |c| {
                        (
                            has_subtype(c, "Equipment"),
                            has_subtype(c, "Fortification"),
                            c.card_types.contains(&CardType::Creature),
                        )
                    });
                if is_equipment || is_fortification {
                    if let Some(target_gid) = group.state.attached_to {
                        // Rule 301.5c: an Equipment that is also a creature cannot stay attached.
                        let unattach = match self.battlefield.find(target_gid) {
                            None => true,
                            Some(_) if is_equipment && is_creature => true,
                            Some(target_group) => {
                                let wanted = if is_fortification {
                                    CardType::Land
                                } else {
                                    CardType::Creature
                                };
                                !self.with_characteristics(target_group, |c| {
                                    c.card_types.contains(&wanted)
                                })
                            }
                        };
                        if unattach {
                            unattach_equip.push((group.id, group.qty.clone()));
                        }
                    }
                }
            }
            // Rule 704.5p: a battle or creature is never attached to anything, and a permanent
            // that is neither an Aura, Equipment nor Fortification does not stay attached either.
            for group in &self.battlefield.groups {
                if group.state.attached_to.is_none()
                    || unattach_equip.iter().any(|(id, _)| *id == group.id)
                {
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
                // Rule 310.10: a battle can never be attached, even if it is also an Aura or
                // Equipment.
                if is_battle || (!is_aura && (is_creature || !is_equipment)) {
                    unattach_equip.push((group.id, group.qty.clone()));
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

            // Rules 704.5v and 704.5w: a battle with 0 defense is put into its owner's
            // graveyard. A Siege first announces its defeat and waits while an ability it is
            // the source of has triggered and not yet left the stack.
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
                    dead_groups.push((group.id, group.qty.clone(), group.state.clone()));
                    self.game_events.push(GameEvent {
                        kind: GameEventKind::BattleDefeated { battle: group.id },
                        qty: group.qty.clone(),
                    });
                } else if !group.state.defeated {
                    announce.push((group.id, group.qty.clone()));
                } else {
                    let busy = self.stack.runs.iter().any(|item| {
                        matches!(&item.state.kind, ObjectKind::Ability(a) if a.source_group_id == group.id)
                    }) || self
                        .pending_triggers
                        .iter()
                        .any(|pt| pt.source_group_id == group.id)
                        || self.game_events.iter().any(|ev| {
                            matches!(&ev.kind, GameEventKind::BattleDefeated { battle } if *battle == group.id)
                        });
                    if !busy {
                        dead_groups.push((group.id, group.qty.clone(), group.state.clone()));
                    }
                }
            }
            for (gid, qty) in announce {
                if let Some(new_gid) =
                    self.modify_battlefield_state(gid, &qty, |s| s.defeated = true)
                {
                    self.game_events.push(GameEvent {
                        kind: GameEventKind::BattleDefeated { battle: new_gid },
                        qty,
                    });
                    changed = true;
                }
            }

            // Rules 310.11, 704.5x and 704.5y: a battle that is not being attacked and has no
            // protector, or whose protector cannot be its protector, gets a new one. With no
            // player to choose, it is put into its owner's graveyard.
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
                let attacked = self.battlefield.groups.iter().any(|a| {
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
            for (gid, controller, candidates) in reprotect {
                match candidates[..] {
                    [] => {
                        if let Some(g) = self.battlefield.find(gid) {
                            dead_groups.push((g.id, g.qty.clone(), g.state.clone()));
                        }
                        changed = true;
                    }
                    [only] => {
                        self.set_protector(gid, only);
                        changed = true;
                    }
                    _ => {
                        self.ask_protector(gid, controller, &candidates);
                        return None;
                    }
                }
            }

            // Rule 714.4: Saga sacrificed after last chapter resolves
            for group in &self.battlefield.groups {
                if self.with_characteristics(group, |c| has_subtype(c, "Saga"))
                    && let Some(def) = self.get_card_def(&group.state.kind)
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

            // Rule 704.8: everything that leaves together is remembered as it was before any
            // of them left.
            for (gid, _, state) in &dead_groups {
                self.record_battlefield_lki(*gid, state.clone());
            }
            for (gid, qty, state) in dead_groups {
                changed = true;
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

            // Rule 903.9a: a commander in a graveyard or exile may go to the command zone.
            if !changed && let Some(request) = self.commander_zone_request() {
                self.pending_request = Some(request);
                return None;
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

    /// Captures what any static copy effect copies when it first applies to a permanent
    /// (rule 707.2c). Returns whether any permanent fixed its values now.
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
        // Effects that last until end of combat end with the combat phase (rule 500.5a).
        use mtg_ir::continuous::{ContinuousModification, EffectDuration};
        let expired: Vec<(crate::continuous::EffectId, bool)> = self
            .continuous_effects
            .iter()
            .filter(|e| e.duration == EffectDuration::UntilEndOfCombat)
            .map(|e| {
                (
                    e.id,
                    matches!(e.modification, ContinuousModification::ChangeController(_)),
                )
            })
            .collect();
        self.continuous_effects
            .retain(|e| e.duration != EffectDuration::UntilEndOfCombat);
        self.replacement_effects
            .retain(|e| e.duration != EffectDuration::UntilEndOfCombat);
        if !expired.is_empty() {
            for g in &mut self.battlefield.groups {
                if g.state
                    .applied_effects
                    .iter()
                    .any(|id| expired.iter().any(|(e, control)| e == id && *control))
                {
                    g.state.summoning_sick = true;
                }
                g.state
                    .applied_effects
                    .retain(|id| !expired.iter().any(|(e, _)| e == id));
            }
            self.bump_characteristics_generation();
        }
        for g in &mut self.battlefield.groups {
            g.state.attacking = None;
            g.state.last_defender = None;
            g.state.had_to_attack = false;
            g.state.blocking = None;
        }
        self.attacks.clear();
        self.combat_defenders_by_attacker.clear();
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
        // A permanent that holds exiled cards stays one object (rule 610.3).
        for g in &self.exile.groups {
            if let Some(holder) = g.state.held_by {
                attached_targets.insert(holder);
            }
        }
        // So does a permanent that a shield chose as its source of damage (rule 609.7a).
        for g in &self.battlefield.groups {
            if self.shield_watches(g.id) {
                attached_targets.insert(g.id);
            }
        }
        let granters = self.lasting_granters();
        for g in &mut self.battlefield.groups {
            if !attached_targets.contains(&g.id) && !granters.contains(&g.id) {
                g.pinned = false;
            }
        }
        self.battlefield.merge_equal_unpinned();
    }

    /// Handles a player leaving the game (rules 800.4a-m).
    pub(crate) fn player_leaves_game(&mut self, seat: usize) {
        let owner = PlayerId(seat);

        // Abilities that watch for a player losing look back at the game as it was before that
        // player's objects left (rules 603.9, 603.10f).
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::LosesGame { player: seat },
            qty: Qty::ONE,
        });
        self.collect_triggers();
        // Rule 726.4: the monarch passes on as the player leaves.
        self.monarch_leaves_game(seat);
        // Rule 727.4: the initiative passes on as the player leaves.
        self.initiative_leaves_game(seat);

        // Rule 800.4a, Step 1: All objects owned by that player leave the game.
        self.remove_player_objects(seat);

        // Rule 800.4a, Step 2: Continuous effects that give that player control of any objects or players end.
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

        // Rule 800.4a, Step 3: Objects on the stack that the player controlled and that are not cards cease to exist.
        self.stack.runs.retain(|r| {
            let ctrl = match &r.state.kind {
                ObjectKind::Ability(a) => a.controller.0,
                _ => r.state.controller.0,
            };
            ctrl != seat || matches!(r.state.kind, ObjectKind::Card(_))
        });

        // Rule 800.4a, Step 4 & Rule 800.4c: Objects still controlled by that player (or whose default controller left) are exiled.
        let stack_to_exile: Vec<GroupId> = self
            .stack
            .runs
            .iter()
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
            if let Some(pos) = self.stack.runs.iter().position(|r| r.id == gid) {
                let r = self.stack.runs.remove(pos);
                let mut state = r.state;
                state.become_new_object();
                self.exile.insert(state, r.qty, false, gid);
            }
        }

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
                self.exile.insert(state, g.qty, false, gid);
            }
        }
        self.bump_characteristics_generation();

        // Rule 800.4e: Combat cleanup. Attackers attacking seat or permanents controlled/protected by seat are removed from combat.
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
                    }
                    crate::combat::AttackTarget::Planeswalker(pw)
                    | crate::combat::AttackTarget::Battle(pw) => {
                        if !alive_pw_or_battle.contains(&pw) {
                            g.state.attacking = None;
                        }
                    }
                    _ => {}
                }
            }
        }

        // Rule 800.4d, 800.4f-h: Pending decisions, casts, triggers, and choices.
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

        // A choice of modes owed by the player who left is made by another player: the next
        // opponent of the controller, or the controller when none is left (rule 800.4g).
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
                    self.counter_stack_object(sp);
                    self.pending_request = None;
                }
                DecisionRequest::PayUnless { seat: s, .. } if *s == seat => {
                    if let Some(mut res) = self.pending_resolution.take() {
                        if let Some(effect) = res.context.pending_unless.take()
                            && !res.context.unless_if_paid
                        {
                            self.execute_effect(&effect, res.controller, &mut res.context);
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
        self.drop_command_zone_questions(seat);
        self.pending_arrangements.retain(|a| a.chooser != seat);
        self.pending_sticker_keepers.retain(|k| k.owner != seat);
        if let Some(ref pr) = self.pending_replacement {
            if pr.seat == seat {
                self.pending_replacement = None;
            }
        }
        if let Some((_, ref req)) = self.pending_activation {
            if req.seat() == Some(seat) {
                self.pending_activation = None;
                self.activation_sacrifice = None;
                self.activation_crew = None;
                self.activation_discard = None;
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

        // If pending request was DeclareAttackers, remove targets belonging to the leaving player
        if let Some(DecisionRequest::DeclareAttackers {
            seat: att_seat,
            legal_attackers,
            mut defenders,
            mut attack_costs,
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
            });
        }

        // Rule 800.4j: Priority passes to next alive player if active player or priority player left
        if self.active_player == seat || self.priority_player == Some(seat) {
            self.priority_player = Some(self.next_alive(seat));
        }

        // Rule 800.4j: No declare attackers step occurs during a combat phase with no active player.
        if self.active_player == seat
            && matches!(self.step, Step::BeginningOfCombat | Step::DeclareAttackers)
        {
            self.declared_attackers_this_step = true;
            self.step = Step::EndOfCombat;
        }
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
        self.log_events.push(LogEvent::PlayerLoss {
            seat,
            reason: "Conceded".to_string(),
        });
        self.decision_log.push(Decision::Concede { seat });

        self.player_leaves_game(seat);

        // Check victory condition
        let alive: Vec<usize> = self
            .players
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.lost)
            .map(|(i, _)| i)
            .collect();

        if alive.len() == 1 && self.players.len() > 1 {
            let winner = alive[0];
            let go = GameOver {
                winner: Some(winner),
                reason: format!("Seat {} won: all other players lost.", winner + 1),
            };
            self.stage = GameStage::Over(go.clone());
            self.pending_request = Some(DecisionRequest::GameOver(go));
        } else if alive.is_empty() {
            let go = GameOver {
                winner: None,
                reason: "Game drawn: all players lost simultaneously.".to_string(),
            };
            self.stage = GameStage::Over(go.clone());
            self.pending_request = Some(DecisionRequest::GameOver(go));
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
