//! Heuristic bot implementation.

use crate::bot::{Bot, BotContext};
use mtg_core::catalog::CardCatalog;
use mtg_core::combat::AttackTarget;
use mtg_core::decision::{BlockAssignment, Decision, DecisionRequest};
use mtg_core::object::{GroupId, TargetChoice};
use mtg_core::qty::Qty;
use mtg_ir::card_type::CardType;
use std::collections::HashMap;
use std::sync::Arc;

/// Rule-based heuristic bot that follows basic Magic strategy:
/// - Keep hands with 2 to 5 lands (fewer after mulligans), bottom the most expensive cards
/// - Play a land each turn
/// - Cast the most expensive spell it can pay for, using auto pay
/// - Attack when no untapped blocker can kill the attacker without dying or when the attack is lethal
/// - In multiplayer, attack the opponent with the lowest life it can damage
/// - Block to trade evenly or better, or to avoid lethal damage
/// - Target the opponent's best creature with removal and the opponent with burn when lethal
/// - Answer every other request with the first sensible candidate
pub struct HeuristicBot {
    name: String,
    cmc_cache: HashMap<String, u32>,
}

impl HeuristicBot {
    pub fn new() -> Self {
        Self {
            name: "heuristic".to_string(),
            cmc_cache: HashMap::new(),
        }
    }

    pub fn with_name(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            cmc_cache: HashMap::new(),
        }
    }

    fn decide_mulligan(&mut self, ctx: &mut BotContext<'_>, mulligan_count: u32) -> Decision {
        let seat = ctx.seat();
        let lands = count_lands_in_hand(ctx, seat);

        let keep = match mulligan_count {
            0 => (2..=5).contains(&lands),
            1 => (1..=5).contains(&lands),
            _ => (1..=6).contains(&lands),
        };

        if keep {
            Decision::Keep
        } else if ctx.candidate_decisions().contains(&Decision::Mulligan) {
            Decision::Mulligan
        } else {
            Decision::Keep
        }
    }

    fn decide_london_bottom(&mut self, ctx: &mut BotContext<'_>, count: usize) -> Decision {
        if count == 0 {
            return Decision::LondonMulliganBottom {
                card_ids: Vec::new(),
            };
        }
        let seat = ctx.seat();
        let hand_cards = get_hand_card_info(ctx, seat);

        // Sort by CMC descending (expensive spells first, lands last)
        let mut sorted = hand_cards;
        sorted.sort_by(|a, b| b.cmc.cmp(&a.cmc));

        let picked: Vec<GroupId> = sorted.iter().take(count).map(|c| c.group_id).collect();
        let dec = Decision::LondonMulliganBottom { card_ids: picked };
        if ctx.is_legal(&dec) {
            return dec;
        }

        // Fallback to highest CMC candidate
        let mut best_cand = first_choice(ctx.candidate_decisions());
        let mut max_cmc = 0;
        for c in ctx.candidate_decisions() {
            if let Decision::LondonMulliganBottom { card_ids } = c {
                let cmc_sum: u32 = card_ids
                    .iter()
                    .map(|gid| {
                        sorted
                            .iter()
                            .find(|info| info.group_id == *gid)
                            .map(|info| info.cmc)
                            .unwrap_or(0)
                    })
                    .sum();
                if cmc_sum >= max_cmc {
                    max_cmc = cmc_sum;
                    best_cand = c.clone();
                }
            }
        }
        best_cand
    }

    fn decide_discard(&mut self, ctx: &mut BotContext<'_>, count: usize) -> Decision {
        if count == 0 {
            return Decision::Discard {
                card_ids: Vec::new(),
            };
        }
        let seat = ctx.seat();
        let hand_cards = get_hand_card_info(ctx, seat);

        let mut sorted = hand_cards;
        sorted.sort_by(|a, b| b.cmc.cmp(&a.cmc));

        let picked: Vec<GroupId> = sorted.iter().take(count).map(|c| c.group_id).collect();
        let dec = Decision::Discard { card_ids: picked };
        if ctx.is_legal(&dec) {
            return dec;
        }
        first_choice(ctx.candidate_decisions())
    }

    fn decide_priority(&mut self, ctx: &mut BotContext<'_>) -> Decision {
        let candidates = ctx.candidate_decisions().to_vec();

        // 1. Play a land each turn
        if let Some(land) = candidates
            .iter()
            .find(|d| matches!(d, Decision::PlayLand { .. }))
        {
            return land.clone();
        }

        // 2. Cast the most expensive spell it can pay for, using auto pay
        let mut best_spell = None;
        let mut max_cmc = 0;

        let seat = ctx.seat();
        let view = ctx.view();

        for cand in &candidates {
            if let Decision::CastSpell { group_id } = cand {
                // Find CMC of this spell
                let cmc = find_card_cmc_by_group(
                    view,
                    seat,
                    ctx.catalog(),
                    *group_id,
                    &mut self.cmc_cache,
                );
                if cmc >= max_cmc || best_spell.is_none() {
                    max_cmc = cmc;
                    best_spell = Some(cand.clone());
                }
            }
        }

        if let Some(spell) = best_spell {
            return spell;
        }

        // 3. With nothing to cast, take the companion into the hand (rule 116.2g)
        if let Some(companion) = candidates
            .iter()
            .find(|d| matches!(d, Decision::TakeCompanion { .. }))
        {
            return companion.clone();
        }

        // 4. Otherwise pass priority
        if candidates.contains(&Decision::PassPriority) {
            return Decision::PassPriority;
        }

        first_choice(&candidates)
    }

    fn decide_attackers(
        &mut self,
        ctx: &mut BotContext<'_>,
        defenders: &[AttackTarget],
        legal_attackers: &[GroupId],
    ) -> Decision {
        if legal_attackers.is_empty() || defenders.is_empty() {
            return Decision::DeclareAttackers {
                attacks: Vec::new(),
            };
        }

        let seat = ctx.seat();
        let view = ctx.view();

        // Find opponent with lowest life it can damage
        let mut target_def = defenders[0];
        let mut min_life = i64::MAX;

        for def in defenders {
            if let AttackTarget::Player(p) = def
                && *p != seat
            {
                let life = view
                    .players
                    .get(*p)
                    .and_then(|pl| pl.life.to_i64())
                    .unwrap_or(20);
                if life < min_life {
                    min_life = life;
                    target_def = *def;
                }
            }
        }

        let target_seat = match target_def {
            AttackTarget::Player(p) => p,
            _ => 0,
        };

        // Gather my attackers' power and toughness
        let mut my_creatures = Vec::new();
        let mut total_power = 0i64;

        for &att_id in legal_attackers {
            if let Some(g) = view.battlefield.iter().find(|g| g.id == att_id) {
                let p = g.state.effective_power.unwrap_or(0);
                let t = g.state.effective_toughness.unwrap_or(1);
                my_creatures.push((att_id, p, t));
                total_power += p as i64;
            }
        }

        // Attack is lethal
        if total_power >= min_life {
            let all_attacks: Vec<(GroupId, Qty, AttackTarget)> = legal_attackers
                .iter()
                .map(|&id| (id, Qty::ONE, target_def))
                .collect();
            let dec = Decision::DeclareAttackers {
                attacks: all_attacks,
            };
            if ctx.is_legal(&dec) {
                return dec;
            }
        }

        // Gather target opponent's untapped blockers
        let blockers: Vec<(i32, i32)> = view
            .battlefield
            .iter()
            .filter(|g| {
                g.state.controller == target_seat
                    && !g.state.tapped
                    && g.state.card_types.contains(&CardType::Creature)
            })
            .map(|g| {
                (
                    g.state.effective_power.unwrap_or(0),
                    g.state.effective_toughness.unwrap_or(1),
                )
            })
            .collect();

        // Safe attackers: no untapped blocker can kill attacker without dying
        let mut safe_attacks = Vec::new();
        for (att_id, p_a, t_a) in my_creatures {
            if p_a <= 0 {
                continue;
            }
            let lethal_blocker_exists = blockers.iter().any(|&(p_b, t_b)| p_b >= t_a && p_a < t_b);
            if !lethal_blocker_exists {
                safe_attacks.push((att_id, Qty::ONE, target_def));
            }
        }

        if !safe_attacks.is_empty() {
            let dec = Decision::DeclareAttackers {
                attacks: safe_attacks,
            };
            if ctx.is_legal(&dec) {
                return dec;
            }
        }

        // Otherwise no attacks
        Decision::DeclareAttackers {
            attacks: Vec::new(),
        }
    }

    fn decide_blockers(
        &mut self,
        ctx: &mut BotContext<'_>,
        legal_blockers: &[GroupId],
        attackers: &[GroupId],
    ) -> Decision {
        if legal_blockers.is_empty() || attackers.is_empty() {
            return Decision::DeclareBlockers { blocks: Vec::new() };
        }

        let seat = ctx.seat();
        let view = ctx.view();
        let my_life = view
            .players
            .get(seat)
            .and_then(|pl| pl.life.to_i64())
            .unwrap_or(20);

        // Gather attacker stats
        let mut att_stats = Vec::new();
        let mut incoming_damage = 0i64;
        for &att_id in attackers {
            if let Some(g) = view.battlefield.iter().find(|g| g.id == att_id) {
                let p = g.state.effective_power.unwrap_or(0);
                let t = g.state.effective_toughness.unwrap_or(1);
                incoming_damage += p as i64;
                att_stats.push((att_id, p, t));
            }
        }

        // Sort attackers by power descending
        att_stats.sort_by(|a, b| b.1.cmp(&a.1));

        // Gather blocker stats
        let mut blk_stats = Vec::new();
        for &blk_id in legal_blockers {
            if let Some(g) = view.battlefield.iter().find(|g| g.id == blk_id) {
                let p = g.state.effective_power.unwrap_or(0);
                let t = g.state.effective_toughness.unwrap_or(1);
                blk_stats.push((blk_id, p, t));
            }
        }

        let is_lethal = incoming_damage >= my_life;

        let mut blocks = Vec::new();
        let mut used_blockers = Vec::new();

        for &(att_id, p_a, t_a) in &att_stats {
            // Find best trade:
            // 1. Blocker kills attacker and survives (Pb >= Ta && Pa < Tb)
            let best_blocker = blk_stats
                .iter()
                .filter(|(bid, _, _)| !used_blockers.contains(bid))
                .find(|(_, p_b, t_b)| *p_b >= t_a && p_a < *t_b);

            if let Some(&(bid, _, _)) = best_blocker {
                used_blockers.push(bid);
                blocks.push(BlockAssignment {
                    blocker: bid,
                    blockers: Qty::ONE,
                    attacker: att_id,
                    attackers: Qty::ONE,
                    with_block: None,
                });
                continue;
            }

            // 2. Even trade: blocker kills attacker and dies (Pb >= Ta && Pa >= Tb)
            let even_blocker = blk_stats
                .iter()
                .filter(|(bid, _, _)| !used_blockers.contains(bid))
                .find(|(_, p_b, _)| *p_b >= t_a);

            if let Some(&(bid, _, _)) = even_blocker {
                used_blockers.push(bid);
                blocks.push(BlockAssignment {
                    blocker: bid,
                    blockers: Qty::ONE,
                    attacker: att_id,
                    attackers: Qty::ONE,
                    with_block: None,
                });
                continue;
            }

            // 3. Chump block if lethal damage
            if is_lethal {
                let any_blocker = blk_stats
                    .iter()
                    .find(|(bid, _, _)| !used_blockers.contains(bid));
                if let Some(&(bid, _, _)) = any_blocker {
                    used_blockers.push(bid);
                    blocks.push(BlockAssignment {
                        blocker: bid,
                        blockers: Qty::ONE,
                        attacker: att_id,
                        attackers: Qty::ONE,
                        with_block: None,
                    });
                }
            }
        }

        if !blocks.is_empty() {
            let dec = Decision::DeclareBlockers { blocks };
            if ctx.is_legal(&dec) {
                return dec;
            }
        }

        Decision::DeclareBlockers { blocks: Vec::new() }
    }

    fn decide_targets(
        &mut self,
        ctx: &mut BotContext<'_>,
        legal_choices: &[Vec<TargetChoice>],
        _source_name: &str,
        text: &str,
    ) -> Decision {
        let seat = ctx.seat();
        let view = ctx.view();

        let is_burn = text.to_lowercase().contains("damage");
        let mut chosen_targets = Vec::new();

        for choices in legal_choices {
            // Check if lethal burn to opponent
            if is_burn {
                let opponent_choice = choices.iter().find(|c| {
                    if let TargetChoice::Player(p) = c
                        && p.0 != seat
                    {
                        let life = view
                            .players
                            .get(p.0)
                            .and_then(|pl| pl.life.to_i64())
                            .unwrap_or(20);
                        return life <= 3;
                    }
                    false
                });
                if let Some(opp) = opponent_choice {
                    chosen_targets.push(*opp);
                    continue;
                }
            }

            // Target opponent's best creature
            let mut best_target = None;
            let mut best_rating = -1;

            for c in choices {
                if let TargetChoice::Object(gid) = c
                    && let Some(g) = view.battlefield.iter().find(|g| g.id == *gid)
                    && g.state.controller != seat
                    && g.state.card_types.contains(&CardType::Creature)
                {
                    let rating = g.state.effective_power.unwrap_or(0) * 2
                        + g.state.effective_toughness.unwrap_or(1);
                    if rating > best_rating {
                        best_rating = rating;
                        best_target = Some(*c);
                    }
                }
            }

            if let Some(target) = best_target {
                chosen_targets.push(target);
            } else if let Some(first) = choices.first() {
                chosen_targets.push(*first);
            }
        }

        if chosen_targets.len() == legal_choices.len() {
            let dec = Decision::ChooseTargets {
                targets: chosen_targets,
            };
            if ctx.is_legal(&dec) {
                return dec;
            }
        }

        first_choice(ctx.candidate_decisions())
    }

    /// Announces the largest X that the seat can pay for with the mana it can make.
    fn decide_x(&mut self, ctx: &mut BotContext<'_>) -> Decision {
        let affordable = i64::from(ctx.max_affordable_x().unwrap_or(0));
        let mut best: Option<(i64, Decision)> = None;
        for cand in ctx.candidate_decisions() {
            if let Decision::ChooseX { x_value } = cand {
                let x = x_value.to_i64().unwrap_or(0);
                if x <= affordable && best.as_ref().is_none_or(|(b, _)| x > *b) {
                    best = Some((x, cand.clone()));
                }
            }
        }
        match best {
            Some((_, decision)) => decision,
            None => first_choice(ctx.candidate_decisions()),
        }
    }
}

impl Default for HeuristicBot {
    fn default() -> Self {
        Self::new()
    }
}

impl Bot for HeuristicBot {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn decide(&mut self, ctx: &mut BotContext<'_>) -> Decision {
        let candidates = ctx.candidate_decisions().to_vec();
        if candidates.is_empty() {
            return Decision::PassPriority;
        }
        if candidates.len() == 1 {
            return candidates[0].clone();
        }

        let req = ctx.request().clone();
        match req {
            DecisionRequest::Mulligan { mulligan_count, .. } => {
                self.decide_mulligan(ctx, mulligan_count)
            }
            DecisionRequest::LondonMulliganBottom { count, .. } => {
                self.decide_london_bottom(ctx, count)
            }
            DecisionRequest::Priority { .. } => self.decide_priority(ctx),
            DecisionRequest::PayMana { can_auto_pay, .. } => {
                if can_auto_pay
                    && let Some(auto) = candidates
                        .iter()
                        .find(|d| matches!(d, Decision::PayMana { auto: true }))
                {
                    return auto.clone();
                }
                first_choice(&candidates)
            }
            DecisionRequest::DeclareAttackers {
                defenders,
                legal_attackers,
                ..
            } => self.decide_attackers(ctx, &defenders, &legal_attackers),
            DecisionRequest::DeclareBlockers {
                legal_blockers,
                attackers,
                ..
            } => self.decide_blockers(ctx, &legal_blockers, &attackers),
            DecisionRequest::ChooseTargets {
                legal_choices,
                source_name,
                text,
                ..
            } => self.decide_targets(ctx, &legal_choices, &source_name, &text),
            DecisionRequest::ChooseX { .. } => self.decide_x(ctx),
            DecisionRequest::DiscardToHandSize { count, .. } => self.decide_discard(ctx, count),
            _ => first_choice(&candidates),
        }
    }
}

/// The first candidate that does not cancel the cast: cancelling undoes the cast and gets the
/// bot the same choice again.
fn first_choice(candidates: &[Decision]) -> Decision {
    candidates
        .iter()
        .find(|d| !matches!(d, Decision::CancelCast))
        .or(candidates.first())
        .cloned()
        .unwrap_or(Decision::PassPriority)
}

struct CardInfo {
    group_id: GroupId,
    cmc: u32,
}

fn count_lands_in_hand(ctx: &mut BotContext<'_>, seat: usize) -> usize {
    let view = ctx.view();
    let groups = match view.players.get(seat).and_then(|p| p.hand.as_ref()) {
        Some(g) => g.clone(),
        None => return 0,
    };
    let catalog = ctx.catalog();
    let mut total = 0;
    for g in groups {
        let is_land = if let Some(mtg_core::object::ObjectKind::Card(cid)) = &g.state.kind {
            catalog
                .get(cid)
                .map(|def| def.card_types.contains(&CardType::Land))
                .unwrap_or(false)
        } else {
            false
        };
        if is_land {
            total += g.qty.to_usize().unwrap_or(1);
        }
    }
    total
}

fn get_hand_card_info(ctx: &mut BotContext<'_>, seat: usize) -> Vec<CardInfo> {
    let view = ctx.view();
    let mut infos = Vec::new();
    let groups = match view.players.get(seat).and_then(|p| p.hand.as_ref()) {
        Some(g) => g.clone(),
        None => return infos,
    };

    let catalog = ctx.catalog();
    for g in groups {
        let (is_land, cmc) = if let Some(mtg_core::object::ObjectKind::Card(cid)) = &g.state.kind {
            if let Some(def) = catalog.get(cid) {
                let is_land = def.card_types.contains(&CardType::Land);
                let cmc = def
                    .faces
                    .first()
                    .and_then(|f| {
                        f.mana_cost
                            .as_ref()
                            .map(|m: &mtg_ir::mana::ManaCost| m.cmc())
                    })
                    .unwrap_or(0);
                (is_land, cmc)
            } else {
                (false, 0)
            }
        } else {
            (false, 0)
        };

        let card_cmc = if is_land { 0 } else { cmc };
        let qty = g.qty.to_usize().unwrap_or(1);
        for _ in 0..qty {
            infos.push(CardInfo {
                group_id: g.id,
                cmc: card_cmc,
            });
        }
    }
    infos
}

fn find_card_cmc_by_group(
    view: &mtg_core::view::SeatView,
    seat: usize,
    catalog: &Arc<dyn CardCatalog>,
    group_id: GroupId,
    cache: &mut HashMap<String, u32>,
) -> u32 {
    // A spell is cast from the hand, or from outside it: the command zone, a graveyard or exile.
    let kind = view
        .players
        .get(seat)
        .and_then(|p| p.hand.as_ref())
        .and_then(|groups| groups.iter().find(|g| g.id == group_id))
        .or_else(|| view.command.iter().find(|g| g.id == group_id))
        .or_else(|| {
            view.players
                .get(seat)
                .and_then(|p| p.graveyard.iter().find(|g| g.id == group_id))
        })
        .or_else(|| view.exile.iter().find(|g| g.id == group_id))
        .and_then(|g| g.state.kind.clone());

    if let Some(mtg_core::object::ObjectKind::Card(cid)) = kind {
        if let Some(&cmc) = cache.get(&cid) {
            return cmc;
        }
        let cmc = catalog
            .get(&cid)
            .and_then(|def| {
                def.faces.first().and_then(|f| {
                    f.mana_cost
                        .as_ref()
                        .map(|m: &mtg_ir::mana::ManaCost| m.cmc())
                })
            })
            .unwrap_or(0);
        cache.insert(cid, cmc);
        cmc
    } else {
        0
    }
}
