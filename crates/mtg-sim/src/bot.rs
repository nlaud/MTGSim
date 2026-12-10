//! Bot trait, context, and legal decision generation.

use mtg_core::catalog::CardCatalog;
use mtg_core::decision::{
    BlockAssignment, Decision, DecisionRequest, PriorityAction, SpecialActionKind,
};
use mtg_core::game::Game;
use mtg_core::invariants::generate_legal_decision;
use mtg_core::object::GroupId;
use mtg_core::qty::Qty;
use mtg_core::rng::Rng;
use mtg_core::view::SeatView;
use std::cell::OnceCell;
use std::sync::Arc;

pub use crate::bots::heuristic::HeuristicBot;
pub use crate::bots::search::SearchBot;

/// A bot that plays Magic: The Gathering seats.
pub trait Bot: Send {
    fn name(&self) -> String;
    fn decide(&mut self, ctx: &mut BotContext<'_>) -> Decision;
}

/// Context provided to a bot when asked for a decision.
///
/// With [`BotContext::lazy`] the seat view and the candidate decisions are computed on first
/// use, so a bot that does not read them does not pay for them.
pub struct BotContext<'a> {
    seat: usize,
    view: Option<&'a SeatView>,
    lazy_view: OnceCell<SeatView>,
    request: &'a DecisionRequest,
    rng: &'a mut Rng,
    candidates: Option<&'a [Decision]>,
    lazy_candidates: OnceCell<Vec<Decision>>,
    game: &'a Game,
    excluded_casts: Vec<GroupId>,
}

impl<'a> BotContext<'a> {
    /// A context with a ready seat view and candidate list.
    pub fn new(
        seat: usize,
        view: &'a SeatView,
        request: &'a DecisionRequest,
        rng: &'a mut Rng,
        candidates: &'a [Decision],
        game: &'a Game,
    ) -> Self {
        Self {
            seat,
            view: Some(view),
            lazy_view: OnceCell::new(),
            request,
            rng,
            candidates: Some(candidates),
            lazy_candidates: OnceCell::new(),
            game,
            excluded_casts: Vec::new(),
        }
    }

    /// A context that builds the seat view and the candidates only when a bot asks for them.
    pub fn lazy(
        seat: usize,
        request: &'a DecisionRequest,
        rng: &'a mut Rng,
        game: &'a Game,
    ) -> Self {
        Self {
            seat,
            view: None,
            lazy_view: OnceCell::new(),
            request,
            rng,
            candidates: None,
            lazy_candidates: OnceCell::new(),
            game,
            excluded_casts: Vec::new(),
        }
    }

    /// Removes casting these groups from the candidates the context computes itself.
    pub fn with_excluded_casts(mut self, groups: Vec<GroupId>) -> Self {
        self.excluded_casts = groups;
        self
    }

    pub fn seat(&self) -> usize {
        self.seat
    }

    pub fn view(&self) -> &SeatView {
        match self.view {
            Some(view) => view,
            None => self
                .lazy_view
                .get_or_init(|| self.game.seat_view(self.seat)),
        }
    }

    pub fn request(&self) -> &DecisionRequest {
        self.request
    }

    pub fn rng(&mut self) -> &mut Rng {
        self.rng
    }

    pub fn candidate_decisions(&self) -> &[Decision] {
        match self.candidates {
            Some(candidates) => candidates,
            None => self.lazy_candidates.get_or_init(|| {
                let mut list = candidate_decisions(self.game);
                if !self.excluded_casts.is_empty() {
                    let kept: Vec<Decision> = list
                        .iter()
                        .filter(|d| {
                            !matches!(d, Decision::CastSpell { group_id }
                                if self.excluded_casts.contains(group_id))
                        })
                        .cloned()
                        .collect();
                    if !kept.is_empty() {
                        list = kept;
                    }
                }
                list
            }),
        }
    }

    pub fn all_legal_decisions(&self) -> impl Iterator<Item = Decision> + '_ {
        all_legal_decisions(self.game)
    }

    pub fn is_legal(&self, decision: &Decision) -> bool {
        is_legal(self.game, decision)
    }

    /// The declaration of attackers or blockers with only the creatures that must attack or
    /// block, see [`Game::required_combat_decision`].
    pub fn required_combat_decision(&self) -> Decision {
        self.game
            .required_combat_decision()
            .unwrap_or(Decision::PassPriority)
    }

    /// The largest X the seat can pay for while a cast asks for X, see
    /// [`Game::max_affordable_x`].
    pub fn max_affordable_x(&self) -> Option<u32> {
        self.game.max_affordable_x()
    }

    pub fn sample_world(&mut self) -> Game {
        self.game.determinize(self.seat, self.rng)
    }

    pub fn catalog(&self) -> &Arc<dyn CardCatalog> {
        &self.game.catalog
    }
}

/// A bot that chooses uniformly at random from legal candidate decisions.
pub struct RandomBot {
    name: String,
}

impl RandomBot {
    pub fn new() -> Self {
        Self {
            name: "random".to_string(),
        }
    }

    pub fn with_name(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

impl Default for RandomBot {
    fn default() -> Self {
        Self::new()
    }
}

impl Bot for RandomBot {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn decide(&mut self, ctx: &mut BotContext<'_>) -> Decision {
        let len = ctx.candidate_decisions().len();
        if len == 0 {
            return Decision::PassPriority;
        }
        let idx = ctx.rng().next_bounded(len as u64) as usize;
        ctx.candidate_decisions()[idx].clone()
    }
}

/// Checks whether a decision is legal in the current game state by submitting it to a clone.
pub fn is_legal(game: &Game, decision: &Decision) -> bool {
    let mut clone = game.clone();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        clone.submit(decision.clone()).is_ok()
    }))
    .unwrap_or(false)
}

/// Generates a bounded subset of legal candidate decisions for bots.
///
/// Every returned candidate is verified legal, and the returned list is never empty
/// while a decision request is pending.
pub fn candidate_decisions(game: &Game) -> Vec<Decision> {
    let Some(req) = &game.pending_request else {
        return Vec::new();
    };

    let mut raw = Vec::new();

    match req {
        DecisionRequest::Mulligan {
            exile_and_draw_cards,
            ..
        } => {
            raw.push(Decision::Keep);
            raw.push(Decision::Mulligan);
            if let Some(cards) = exile_and_draw_cards {
                for &card_id in cards {
                    raw.push(Decision::MulliganExileAndDraw { card_id });
                }
            }
        }
        DecisionRequest::OpeningHandActions { cards, .. } => {
            for &card_id in cards {
                raw.push(Decision::OpeningHandAction {
                    card_id: Some(card_id),
                });
            }
            raw.push(Decision::OpeningHandAction { card_id: None });
        }
        DecisionRequest::LondonMulliganBottom { seat, cards, count } => {
            if *count == 0 {
                raw.push(Decision::LondonMulliganBottom {
                    card_ids: Vec::new(),
                });
            } else {
                let mut expanded = Vec::new();
                if let Some(player) = game.players.get(*seat) {
                    for g in &player.hand.groups {
                        let q = g.qty.to_usize().unwrap_or(1);
                        for _ in 0..q {
                            expanded.push(g.id);
                        }
                    }
                }
                if expanded.len() < *count {
                    for &cid in cards {
                        while expanded.len() < *count {
                            expanded.push(cid);
                        }
                    }
                }
                if expanded.len() >= *count {
                    raw.push(Decision::LondonMulliganBottom {
                        card_ids: expanded.iter().take(*count).copied().collect(),
                    });
                    if expanded.len() > *count {
                        raw.push(Decision::LondonMulliganBottom {
                            card_ids: expanded.iter().rev().take(*count).copied().collect(),
                        });
                    }
                }
            }
        }
        DecisionRequest::Priority { actions, .. } => {
            raw.push(Decision::PassPriority);
            for a in actions {
                match a {
                    PriorityAction::PlayLand { group_id } => {
                        raw.push(Decision::PlayLand {
                            group_id: *group_id,
                        });
                    }
                    PriorityAction::CastSpell { group_id } => {
                        raw.push(Decision::CastSpell {
                            group_id: *group_id,
                        });
                    }
                    // Bots never use special actions: discarding or ignoring a rule helps nobody
                    // without a plan.
                    PriorityAction::Special {
                        action: SpecialActionKind::UseAbility { .. } | SpecialActionKind::EndEffect,
                        ..
                    } => {}
                    PriorityAction::TakeCompanion { group_id } => {
                        raw.push(Decision::TakeCompanion {
                            group_id: *group_id,
                        });
                    }
                    PriorityAction::Special { group_id, action } => {
                        raw.push(Decision::Special {
                            group_id: *group_id,
                            special: *action,
                        });
                    }
                    PriorityAction::ActivateAbility {
                        group_id,
                        ability_index,
                        qty,
                        ..
                    } => {
                        raw.push(Decision::ActivateAbility {
                            group_id: *group_id,
                            ability_index: *ability_index,
                            qty: Qty::ONE,
                            color_choices: None,
                        });
                        if qty > &Qty::ONE {
                            raw.push(Decision::ActivateAbility {
                                group_id: *group_id,
                                ability_index: *ability_index,
                                qty: qty.clone(),
                                color_choices: None,
                            });
                        }
                    }
                }
            }
        }
        DecisionRequest::DiscardToHandSize { seat, cards, count } => {
            if *count == 0 {
                raw.push(Decision::Discard {
                    card_ids: Vec::new(),
                });
            } else {
                let mut expanded = Vec::new();
                if let Some(player) = game.players.get(*seat) {
                    for g in &player.hand.groups {
                        let q = g.qty.to_usize().unwrap_or(1);
                        for _ in 0..q {
                            expanded.push(g.id);
                        }
                    }
                }
                if expanded.len() < *count {
                    for &cid in cards {
                        while expanded.len() < *count {
                            expanded.push(cid);
                        }
                    }
                }
                if expanded.len() >= *count {
                    raw.push(Decision::Discard {
                        card_ids: expanded.iter().take(*count).copied().collect(),
                    });
                    if expanded.len() > *count {
                        raw.push(Decision::Discard {
                            card_ids: expanded.iter().rev().take(*count).copied().collect(),
                        });
                    }
                }
            }
        }
        DecisionRequest::ChooseTargets {
            targets,
            legal_choices,
            cancellable,
            ..
        } => {
            if *cancellable {
                raw.push(Decision::CancelCast);
            }
            if targets.is_empty() || targets.iter().all(|t| t.count == 0) {
                raw.push(Decision::ChooseTargets {
                    targets: Vec::new(),
                });
            } else if targets.len() == legal_choices.len() {
                // Forward pick of distinct choices
                let mut chosen = Vec::new();
                for (i, spec) in targets.iter().enumerate() {
                    if spec.count == 0 {
                        continue;
                    }
                    let fresh: Vec<_> = legal_choices[i]
                        .iter()
                        .filter(|c| !chosen.contains(*c))
                        .copied()
                        .collect();
                    let pool = if fresh.is_empty() {
                        &legal_choices[i]
                    } else {
                        &fresh
                    };
                    if let Some(&first) = pool.first() {
                        chosen.push(first);
                    }
                }
                if chosen.len() == targets.iter().filter(|t| t.count > 0).count() {
                    raw.push(Decision::ChooseTargets { targets: chosen });
                }

                // Reverse pick of distinct choices
                let mut rev_chosen = Vec::new();
                for (i, spec) in targets.iter().enumerate() {
                    if spec.count == 0 {
                        continue;
                    }
                    let fresh: Vec<_> = legal_choices[i]
                        .iter()
                        .filter(|c| !rev_chosen.contains(*c))
                        .copied()
                        .collect();
                    let pool = if fresh.is_empty() {
                        &legal_choices[i]
                    } else {
                        &fresh
                    };
                    if let Some(&last) = pool.last() {
                        rev_chosen.push(last);
                    }
                }
                if rev_chosen.len() == targets.iter().filter(|t| t.count > 0).count() {
                    raw.push(Decision::ChooseTargets {
                        targets: rev_chosen,
                    });
                }
            }
        }
        DecisionRequest::PayMana {
            can_auto_pay,
            mana_abilities,
            cancellable,
            ..
        } => {
            if *can_auto_pay {
                raw.push(Decision::PayMana { auto: true });
            } else {
                raw.extend(game.next_mana_decision());
            }
            for a in mana_abilities {
                if let PriorityAction::ActivateAbility {
                    group_id,
                    ability_index,
                    ..
                } = a
                {
                    raw.push(Decision::ActivateAbility {
                        group_id: *group_id,
                        ability_index: *ability_index,
                        qty: Qty::ONE,
                        color_choices: None,
                    });
                }
            }
            if *cancellable {
                raw.push(Decision::CancelCast);
            }
        }
        DecisionRequest::ChooseColorChoice {
            options, amount, ..
        } => {
            for color in options {
                raw.push(Decision::ChooseColorChoice {
                    choices: vec![(*color, amount.clone())],
                });
            }
        }
        DecisionRequest::DeclareAttackers {
            legal_attackers,
            defenders,
            ..
        } => {
            raw.extend(game.required_combat_decision());
            for def in defenders {
                // All out attack
                if !legal_attackers.is_empty() {
                    raw.push(Decision::DeclareAttackers {
                        attacks: legal_attackers
                            .iter()
                            .map(|&id| (id, Qty::ONE, *def))
                            .collect(),
                    });
                }
                // Single attacker
                for &id in legal_attackers {
                    raw.push(Decision::DeclareAttackers {
                        attacks: vec![(id, Qty::ONE, *def)],
                    });
                }
            }
        }
        DecisionRequest::DeclareBlockers {
            legal_blockers,
            attackers,
            ..
        } => {
            raw.extend(game.required_combat_decision());
            for &blk in legal_blockers {
                for &att in attackers {
                    raw.push(Decision::DeclareBlockers {
                        blocks: vec![BlockAssignment {
                            blocker: blk,
                            blockers: Qty::ONE,
                            attacker: att,
                            attackers: Qty::ONE,
                            with_block: None,
                        }],
                    });
                }
            }
        }
        DecisionRequest::AssignCombatDamage { choices, .. } => {
            raw.push(Decision::AssignCombatDamage {
                assignments: choices.iter().map(|c| c.suggested.clone()).collect(),
            });
        }
        DecisionRequest::OrderTriggers { groups, .. } => {
            raw.push(Decision::OrderTriggers {
                order: (0..groups.len()).collect(),
            });
            if groups.len() > 1 {
                raw.push(Decision::OrderTriggers {
                    order: (0..groups.len()).rev().collect(),
                });
            }
        }
        DecisionRequest::ChooseReplacement { options, .. } => {
            for i in 0..options.len() {
                raw.push(Decision::ChooseReplacement { option_index: i });
            }
        }
        DecisionRequest::ChooseModes {
            legal_modes,
            min_modes,
            max_modes,
            cancellable,
            allow_repeat,
            ..
        } => {
            if *cancellable {
                raw.push(Decision::CancelCast);
            }
            let mut tries: Vec<Vec<usize>> = Vec::new();
            // A spell that may choose a mode more than once can choose more modes than are
            // legal (rule 700.2d), so it cycles through them.
            let most = if *allow_repeat {
                *max_modes
            } else {
                (*max_modes).min(legal_modes.len())
            };
            for len in [*min_modes, most] {
                tries.push(legal_modes.iter().cycle().take(len).copied().collect());
            }
            // A mode with pawprints may push a long choice over the budget, so try one mode too.
            tries.push(legal_modes.iter().take(1).copied().collect());
            for chosen in tries {
                if req.allows_modes(&chosen) {
                    let d = Decision::ChooseModes { modes: chosen };
                    if !raw.contains(&d) {
                        raw.push(d);
                    }
                }
            }
        }
        DecisionRequest::ChooseX {
            min,
            max,
            cancellable,
            ..
        } => {
            let min_i64 = min.to_i64().unwrap_or(0);
            // The largest X the seat can pay for, within the bounds of the request.
            let mut best = i64::from(game.max_affordable_x().unwrap_or(0)).max(min_i64);
            if let Some(max_i64) = max.as_ref().and_then(|m| m.to_i64()) {
                best = best.min(max_i64);
            }
            let upper = max.as_ref().and_then(|m| m.to_i64());
            for x in [min_i64, min_i64 + 1, best] {
                if upper.is_none_or(|u| x <= u) {
                    raw.push(Decision::ChooseX {
                        x_value: Qty::from(x),
                    });
                }
            }
            if *cancellable {
                raw.push(Decision::CancelCast);
            }
        }
        DecisionRequest::ChooseDivision {
            total,
            targets,
            cancellable,
            ..
        } => {
            if let Some(parts) = mtg_core::casting_division::even_division(*total, targets.len()) {
                raw.push(Decision::ChooseDivision { parts });
            }
            if *cancellable {
                raw.push(Decision::CancelCast);
            }
        }
        DecisionRequest::ChooseSacrifice {
            count,
            options,
            cancellable,
            ..
        } => {
            if *cancellable {
                raw.push(Decision::CancelCast);
            }
            let needed = count.to_i64().unwrap_or(1);
            let mut choices = Vec::new();
            let mut so_far = 0i64;
            for (gid, qty) in options {
                if so_far >= needed {
                    break;
                }
                let q = qty.to_i64().unwrap_or(1);
                let take = (needed - so_far).min(q);
                choices.push((*gid, Qty::from(take)));
                so_far += take;
            }
            if so_far >= needed {
                raw.push(Decision::ChooseSacrifice { choices });
            }
        }
        DecisionRequest::ChooseCrew {
            power,
            options,
            cancellable,
            ..
        } => {
            if *cancellable {
                raw.push(Decision::CancelCast);
            }
            let mut choices = Vec::new();
            let mut total = 0i64;
            for (gid, qty, p) in options {
                if total >= i64::from(*power) {
                    break;
                }
                let per = i64::from(*p).max(1);
                let have = qty.to_i64().unwrap_or(1);
                let need = (i64::from(*power) - total + per - 1) / per;
                let take = need.min(have);
                choices.push((*gid, Qty::from(take)));
                total += take * i64::from(*p);
            }
            if total >= i64::from(*power) {
                raw.push(Decision::ChooseCrew { choices });
            }
        }
        DecisionRequest::ChooseOptional { .. } => {
            raw.push(Decision::ChooseOptional { accept: true });
            raw.push(Decision::ChooseOptional { accept: false });
        }
        DecisionRequest::RevealDrawnCard { .. } => {
            raw.push(Decision::RevealDrawnCard { reveal: true });
            raw.push(Decision::RevealDrawnCard { reveal: false });
        }
        DecisionRequest::ChooseSticker { options, .. } => {
            for o in options.iter().filter(|o| o.affordable) {
                raw.push(Decision::ChooseSticker {
                    sticker: o.sticker.id,
                });
            }
        }
        DecisionRequest::ChooseStickerTarget { candidates, .. } => {
            for &target in candidates {
                raw.push(Decision::ChooseStickerTarget { target });
            }
        }
        DecisionRequest::ChooseStickerPosition { names, .. } => {
            for position in 0..names.len() {
                raw.push(Decision::ChooseStickerPosition { position });
            }
        }
        DecisionRequest::ChooseFace {
            options,
            cancellable,
            ..
        } => {
            if *cancellable {
                raw.push(Decision::CancelCast);
            }
            for i in 0..options.len() {
                raw.push(Decision::ChooseFace { choice_index: i });
            }
        }
        DecisionRequest::ChooseOutsideGameCard { cards, .. } => {
            for i in 0..cards.len() {
                raw.push(Decision::ChooseOutsideGameCard { choice_index: i });
            }
        }
        DecisionRequest::PayWard { .. } => {
            raw.push(Decision::PayWard { pay: true });
            raw.push(Decision::PayWard { pay: false });
        }
        DecisionRequest::PayUnless { .. } => {
            raw.push(Decision::PayUnless { pay: true });
            raw.push(Decision::PayUnless { pay: false });
        }
        DecisionRequest::ChooseNamed { options, .. } => {
            for choice in 0..options.len() {
                raw.push(Decision::ChooseNamed { choice, name: None });
            }
        }
        DecisionRequest::ChooseCopy {
            candidates,
            optional,
            ..
        } => {
            if *optional || candidates.is_empty() {
                raw.push(Decision::ChooseCopy { choice: None });
            }
            for &c in candidates {
                raw.push(Decision::ChooseCopy { choice: Some(c) });
            }
        }
        DecisionRequest::ChooseGraveyardCards { options, max, .. } => {
            raw.push(Decision::ChooseGraveyardCards {
                choices: Vec::new(),
            });
            raw.push(Decision::ChooseGraveyardCards {
                choices: most_cards(options, *max),
            });
        }
        DecisionRequest::ChooseDamageSource { options, .. } => {
            for &source in options {
                raw.push(Decision::ChooseDamageSource { source });
            }
        }
        DecisionRequest::ChooseLegend { options, .. } => {
            for &keep in options {
                raw.push(Decision::ChooseLegend { keep });
            }
        }
        DecisionRequest::ChooseAttachment {
            options, optional, ..
        } => {
            for &target in options {
                raw.push(Decision::ChooseAttachment {
                    target: Some(target),
                });
            }
            if *optional {
                raw.push(Decision::ChooseAttachment { target: None });
            }
        }
        DecisionRequest::ChooseAttackTarget { options, .. } => {
            for &target in options {
                raw.push(Decision::ChooseAttackTarget { target });
            }
        }
        DecisionRequest::OrderLibraryCards { cards, .. } => {
            raw.push(Decision::OrderLibraryCards {
                order: cards.clone(),
            });
        }
        DecisionRequest::ChooseDungeon { options, .. } => {
            for card_id in options {
                raw.push(Decision::ChooseDungeon {
                    card_id: card_id.clone(),
                });
            }
        }
        DecisionRequest::ChooseRoom { options, .. } => {
            for &room in options {
                raw.push(Decision::ChooseRoom { room });
            }
        }
        DecisionRequest::ShortcutProposal { .. } => raw.push(Decision::AcceptShortcut),
        DecisionRequest::ChooseCommandZone { .. } => {
            raw.push(Decision::ChooseCommandZone { move_it: true });
            raw.push(Decision::ChooseCommandZone { move_it: false });
        }
        DecisionRequest::SeparatePiles { cards, .. } => {
            for first_pile in pile_splits(cards.len()) {
                raw.push(Decision::SeparatePiles { first_pile });
            }
        }
        DecisionRequest::ChooseSector { creatures, .. } => {
            for sector in 0..3u8 {
                raw.push(Decision::ChooseSector {
                    sectors: creatures
                        .iter()
                        .map(|(g, n)| (*g, vec![sector; *n]))
                        .collect(),
                });
            }
        }
        DecisionRequest::ChooseParty { options, .. } => {
            raw.push(Decision::ChooseParty {
                creatures: Vec::new(),
            });
            for &one in options {
                raw.push(Decision::ChooseParty {
                    creatures: vec![one],
                });
            }
        }
        DecisionRequest::ChoosePile { .. } => {
            raw.push(Decision::ChoosePile { pile: 0 });
            raw.push(Decision::ChoosePile { pile: 1 });
        }
        DecisionRequest::ChooseDoor { doors, .. } => {
            for door in doors {
                raw.push(Decision::ChooseDoor { door: *door });
            }
        }
        DecisionRequest::CallCoinFlip { .. } => {
            raw.push(Decision::CallCoinFlip {
                side: mtg_ir::CoinSide::Heads,
            });
            raw.push(Decision::CallCoinFlip {
                side: mtg_ir::CoinSide::Tails,
            });
        }
        DecisionRequest::ModifyDieRoll { options, rolls, .. } => {
            raw.push(Decision::ModifyDieRoll {
                option_index: None,
                die_index: 0,
            });
            for (oi, opt) in options.iter().enumerate() {
                if opt.can_pay {
                    for di in 0..rolls.len() {
                        raw.push(Decision::ModifyDieRoll {
                            option_index: Some(oi),
                            die_index: di,
                        });
                    }
                }
            }
        }
        DecisionRequest::IgnoreDieRoll { tied_indices, .. } => {
            for &die_index in tied_indices {
                raw.push(Decision::IgnoreDieRoll { die_index });
            }
        }
        DecisionRequest::ChooseStoredDieRolls { rolls, .. } => {
            raw.push(Decision::ChooseStoredDieRolls {
                indices: Vec::new(),
            });
            if !rolls.is_empty() {
                raw.push(Decision::ChooseStoredDieRolls {
                    indices: (0..rolls.len()).collect(),
                });
            }
        }
        DecisionRequest::GameOver(_) => {
            return Vec::new();
        }
    }

    // Candidates built from the engine's own list of choices are legal by construction.
    // The others are checked by submitting them to a clone of the game.
    let legal_by_construction = matches!(
        req,
        DecisionRequest::Priority { .. }
            | DecisionRequest::ChooseOptional { .. }
            | DecisionRequest::RevealDrawnCard { .. }
            | DecisionRequest::ChooseReplacement { .. }
            | DecisionRequest::OrderTriggers { .. }
            | DecisionRequest::ChooseLegend { .. }
            | DecisionRequest::ChooseAttachment { .. }
            | DecisionRequest::ChooseAttackTarget { .. }
            | DecisionRequest::OrderLibraryCards { .. }
            | DecisionRequest::ChooseDungeon { .. }
            | DecisionRequest::ChooseRoom { .. }
            | DecisionRequest::ChooseCommandZone { .. }
            | DecisionRequest::ChooseCopy { .. }
            | DecisionRequest::ChooseNamed { .. }
            | DecisionRequest::ChooseGraveyardCards { .. }
            | DecisionRequest::ChooseDamageSource { .. }
            | DecisionRequest::SeparatePiles { .. }
            | DecisionRequest::ChoosePile { .. }
            | DecisionRequest::ChooseDoor { .. }
    );
    let mut verified: Vec<Decision> = if legal_by_construction {
        raw
    } else {
        raw.into_iter().filter(|d| is_legal(game, d)).collect()
    };

    // Deduplicate
    let mut deduped = Vec::with_capacity(verified.len());
    for d in verified.drain(..) {
        if !deduped.contains(&d) {
            deduped.push(d);
        }
    }

    // Cancelling a cast comes last, so a bot that takes the first candidate never undoes its cast.
    deduped.sort_by_key(|d| matches!(d, Decision::CancelCast));

    // Ensure candidate list is never empty while a request is pending
    if deduped.is_empty() {
        let mut fallback_rng = Rng::seed_from_u64(1337);
        if let Some(legal) = generate_legal_decision(game, &mut fallback_rng)
            && is_legal(game, &legal)
        {
            deduped.push(legal);
        }
        if deduped.is_empty() {
            // Absolute last resort fallback
            if is_legal(game, &Decision::PassPriority) {
                deduped.push(Decision::PassPriority);
            } else if is_legal(game, &Decision::Keep) {
                deduped.push(Decision::Keep);
            }
        }
    }

    deduped
}

/// Generates a lazy iterator over legal decisions for the pending request.
pub fn all_legal_decisions(game: &Game) -> impl Iterator<Item = Decision> + '_ {
    // Cancelling a cast comes last: it undoes work, so it is never the first thing to try.
    let mut raw_iter = generate_raw_decisions(game).peekable();
    let leading_cancel = raw_iter.next_if_eq(&Decision::CancelCast);
    raw_iter
        .chain(leading_cancel)
        .filter(move |d| is_legal(game, d))
}

fn generate_raw_decisions(game: &Game) -> Box<dyn Iterator<Item = Decision> + '_> {
    let Some(req) = &game.pending_request else {
        return Box::new(std::iter::empty());
    };

    match req {
        DecisionRequest::Mulligan {
            exile_and_draw_cards,
            ..
        } => {
            let mut list = vec![Decision::Keep, Decision::Mulligan];
            if let Some(cards) = exile_and_draw_cards {
                for &card_id in cards {
                    list.push(Decision::MulliganExileAndDraw { card_id });
                }
            }
            Box::new(list.into_iter())
        }
        DecisionRequest::OpeningHandActions { cards, .. } => {
            let mut list: Vec<Decision> = cards
                .iter()
                .map(|&card_id| Decision::OpeningHandAction {
                    card_id: Some(card_id),
                })
                .collect();
            list.push(Decision::OpeningHandAction { card_id: None });
            Box::new(list.into_iter())
        }
        DecisionRequest::LondonMulliganBottom { seat, cards, count } => {
            let count = *count;
            if count == 0 {
                Box::new(std::iter::once(Decision::LondonMulliganBottom {
                    card_ids: Vec::new(),
                }))
            } else {
                let mut expanded = Vec::new();
                if let Some(player) = game.players.get(*seat) {
                    for g in &player.hand.groups {
                        let q = g.qty.to_usize().unwrap_or(1);
                        for _ in 0..q {
                            expanded.push(g.id);
                        }
                    }
                }
                if expanded.len() < count {
                    for &cid in cards {
                        while expanded.len() < count {
                            expanded.push(cid);
                        }
                    }
                }
                let mut combs = combinations(&expanded, count);
                let mut deduped = Vec::with_capacity(combs.len());
                for mut c in combs.drain(..) {
                    c.sort();
                    if !deduped.contains(&c) {
                        deduped.push(c);
                    }
                }
                Box::new(
                    deduped
                        .into_iter()
                        .map(|card_ids| Decision::LondonMulliganBottom { card_ids }),
                )
            }
        }
        DecisionRequest::Priority { actions, .. } => {
            let mut direct = vec![Decision::PassPriority];
            let mut qty_abilities = Vec::new();

            for a in actions {
                match a {
                    PriorityAction::PlayLand { group_id } => {
                        direct.push(Decision::PlayLand {
                            group_id: *group_id,
                        });
                    }
                    PriorityAction::CastSpell { group_id } => {
                        direct.push(Decision::CastSpell {
                            group_id: *group_id,
                        });
                    }
                    // Bots never use special actions: discarding or ignoring a rule helps nobody
                    // without a plan.
                    PriorityAction::Special {
                        action: SpecialActionKind::UseAbility { .. } | SpecialActionKind::EndEffect,
                        ..
                    } => {}
                    PriorityAction::TakeCompanion { group_id } => {
                        direct.push(Decision::TakeCompanion {
                            group_id: *group_id,
                        });
                    }
                    PriorityAction::Special { group_id, action } => {
                        direct.push(Decision::Special {
                            group_id: *group_id,
                            special: *action,
                        });
                    }
                    PriorityAction::ActivateAbility {
                        group_id,
                        ability_index,
                        qty,
                        ..
                    } => {
                        let max_q = qty.to_i64().unwrap_or(1).clamp(1, 1000);
                        qty_abilities.push((*group_id, *ability_index, max_q));
                    }
                }
            }

            let qty_iter = qty_abilities.into_iter().flat_map(|(gid, idx, max_q)| {
                (1..=max_q).map(move |q| Decision::ActivateAbility {
                    group_id: gid,
                    ability_index: idx,
                    qty: Qty::from(q),
                    color_choices: None,
                })
            });

            Box::new(direct.into_iter().chain(qty_iter))
        }
        DecisionRequest::DiscardToHandSize { seat, cards, count } => {
            let count = *count;
            if count == 0 {
                Box::new(std::iter::once(Decision::Discard {
                    card_ids: Vec::new(),
                }))
            } else {
                let mut expanded = Vec::new();
                if let Some(player) = game.players.get(*seat) {
                    for g in &player.hand.groups {
                        let q = g.qty.to_usize().unwrap_or(1);
                        for _ in 0..q {
                            expanded.push(g.id);
                        }
                    }
                }
                if expanded.len() < count {
                    for &cid in cards {
                        while expanded.len() < count {
                            expanded.push(cid);
                        }
                    }
                }
                let mut combs = combinations(&expanded, count);
                let mut deduped = Vec::with_capacity(combs.len());
                for mut c in combs.drain(..) {
                    c.sort();
                    if !deduped.contains(&c) {
                        deduped.push(c);
                    }
                }
                Box::new(
                    deduped
                        .into_iter()
                        .map(|card_ids| Decision::Discard { card_ids }),
                )
            }
        }
        DecisionRequest::ChooseTargets {
            targets,
            legal_choices,
            cancellable,
            ..
        } => {
            let mut list = Vec::new();
            if *cancellable {
                list.push(Decision::CancelCast);
            }
            if targets.is_empty() || targets.iter().all(|t| t.count == 0) {
                list.push(Decision::ChooseTargets {
                    targets: Vec::new(),
                });
            } else {
                let active_slots: Vec<usize> = targets
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| t.count > 0)
                    .map(|(i, _)| i)
                    .collect();
                let mut per_slot = Vec::new();
                for &slot in &active_slots {
                    if slot < legal_choices.len() {
                        per_slot.push(legal_choices[slot].clone());
                    } else {
                        per_slot.push(Vec::new());
                    }
                }
                // Generate cartesian product
                let assignments = cartesian_product(&per_slot);
                for assign in assignments {
                    list.push(Decision::ChooseTargets { targets: assign });
                }
            }
            Box::new(list.into_iter())
        }
        DecisionRequest::PayMana {
            can_auto_pay,
            mana_abilities,
            cancellable,
            ..
        } => {
            let mut list = Vec::new();
            if *can_auto_pay {
                list.push(Decision::PayMana { auto: true });
            } else {
                list.extend(game.next_mana_decision());
            }
            for a in mana_abilities {
                if let PriorityAction::ActivateAbility {
                    group_id,
                    ability_index,
                    ..
                } = a
                {
                    list.push(Decision::ActivateAbility {
                        group_id: *group_id,
                        ability_index: *ability_index,
                        qty: Qty::ONE,
                        color_choices: None,
                    });
                }
            }
            if *cancellable {
                list.push(Decision::CancelCast);
            }
            Box::new(list.into_iter())
        }
        DecisionRequest::ChooseColorChoice {
            options, amount, ..
        } => {
            let list: Vec<Decision> = options
                .iter()
                .map(|color| Decision::ChooseColorChoice {
                    choices: vec![(*color, amount.clone())],
                })
                .collect();
            Box::new(list.into_iter())
        }
        DecisionRequest::DeclareAttackers {
            legal_attackers,
            defenders,
            ..
        } => {
            // Lazy combinations of attackers
            let mut list: Vec<Decision> = game.required_combat_decision().into_iter().collect();
            for def in defenders {
                for &id in legal_attackers {
                    list.push(Decision::DeclareAttackers {
                        attacks: vec![(id, Qty::ONE, *def)],
                    });
                }
                if legal_attackers.len() > 1 {
                    list.push(Decision::DeclareAttackers {
                        attacks: legal_attackers
                            .iter()
                            .map(|&id| (id, Qty::ONE, *def))
                            .collect(),
                    });
                }
            }
            Box::new(list.into_iter())
        }
        DecisionRequest::DeclareBlockers {
            legal_blockers,
            attackers,
            ..
        } => {
            let mut list: Vec<Decision> = game.required_combat_decision().into_iter().collect();
            for &blk in legal_blockers {
                for &att in attackers {
                    list.push(Decision::DeclareBlockers {
                        blocks: vec![BlockAssignment {
                            blocker: blk,
                            blockers: Qty::ONE,
                            attacker: att,
                            attackers: Qty::ONE,
                            with_block: None,
                        }],
                    });
                }
            }
            Box::new(list.into_iter())
        }
        DecisionRequest::AssignCombatDamage { choices, .. } => {
            Box::new(std::iter::once(Decision::AssignCombatDamage {
                assignments: choices.iter().map(|c| c.suggested.clone()).collect(),
            }))
        }
        DecisionRequest::OrderTriggers { groups, .. } => {
            let mut list = vec![Decision::OrderTriggers {
                order: (0..groups.len()).collect(),
            }];
            if groups.len() > 1 {
                list.push(Decision::OrderTriggers {
                    order: (0..groups.len()).rev().collect(),
                });
            }
            Box::new(list.into_iter())
        }
        DecisionRequest::ChooseReplacement { options, .. } => {
            let list: Vec<Decision> = (0..options.len())
                .map(|i| Decision::ChooseReplacement { option_index: i })
                .collect();
            Box::new(list.into_iter())
        }
        DecisionRequest::ChooseModes {
            legal_modes,
            min_modes,
            max_modes,
            cancellable,
            allow_repeat,
            ..
        } => {
            let mut list = Vec::new();
            if *cancellable {
                list.push(Decision::CancelCast);
            }
            // A mode may be chosen more than once when the spell allows it (rule 700.2d).
            let most = if *allow_repeat {
                *max_modes
            } else {
                (*max_modes).min(legal_modes.len())
            };
            for k in *min_modes..=most {
                let choices = if *allow_repeat {
                    multisets(legal_modes, k)
                } else {
                    combinations(legal_modes, k)
                };
                for comb in choices {
                    if req.allows_modes(&comb) {
                        list.push(Decision::ChooseModes { modes: comb });
                    }
                }
            }
            Box::new(list.into_iter())
        }
        DecisionRequest::ChooseX {
            min,
            max,
            cancellable,
            ..
        } => {
            let mut list = Vec::new();
            if *cancellable {
                list.push(Decision::CancelCast);
            }
            let min_i64 = min.to_i64().unwrap_or(0);
            let max_i64 = max
                .as_ref()
                .and_then(|m| m.to_i64())
                .unwrap_or(min_i64 + 10);
            for x in min_i64..=max_i64 {
                list.push(Decision::ChooseX {
                    x_value: Qty::from(x),
                });
            }
            Box::new(list.into_iter())
        }
        DecisionRequest::ChooseDivision {
            total,
            targets,
            cancellable,
            ..
        } => {
            let mut list = Vec::new();
            if let Some(parts) = mtg_core::casting_division::even_division(*total, targets.len()) {
                list.push(Decision::ChooseDivision { parts });
            }
            if *cancellable {
                list.push(Decision::CancelCast);
            }
            Box::new(list.into_iter())
        }
        DecisionRequest::ChooseSacrifice {
            count,
            options,
            cancellable,
            ..
        } => {
            let mut list = Vec::new();
            if *cancellable {
                list.push(Decision::CancelCast);
            }
            let needed = count.to_i64().unwrap_or(1);
            let mut choices = Vec::new();
            let mut so_far = 0i64;
            for (gid, qty) in options {
                if so_far >= needed {
                    break;
                }
                let q = qty.to_i64().unwrap_or(1);
                let take = (needed - so_far).min(q);
                choices.push((*gid, Qty::from(take)));
                so_far += take;
            }
            if so_far >= needed {
                list.push(Decision::ChooseSacrifice { choices });
            }
            Box::new(list.into_iter())
        }
        DecisionRequest::ChooseCrew {
            power,
            options,
            cancellable,
            ..
        } => {
            let mut list = Vec::new();
            if *cancellable {
                list.push(Decision::CancelCast);
            }
            let mut choices = Vec::new();
            let mut total = 0i64;
            for (gid, qty, p) in options {
                if total >= i64::from(*power) {
                    break;
                }
                let per = i64::from(*p).max(1);
                let have = qty.to_i64().unwrap_or(1);
                let need = (i64::from(*power) - total + per - 1) / per;
                let take = need.min(have);
                choices.push((*gid, Qty::from(take)));
                total += take * i64::from(*p);
            }
            if total >= i64::from(*power) {
                list.push(Decision::ChooseCrew { choices });
            }
            Box::new(list.into_iter())
        }
        DecisionRequest::ChooseOptional { .. } => Box::new(
            vec![
                Decision::ChooseOptional { accept: true },
                Decision::ChooseOptional { accept: false },
            ]
            .into_iter(),
        ),
        DecisionRequest::RevealDrawnCard { .. } => Box::new(
            vec![
                Decision::RevealDrawnCard { reveal: true },
                Decision::RevealDrawnCard { reveal: false },
            ]
            .into_iter(),
        ),
        DecisionRequest::ChooseSticker { options, .. } => Box::new(
            options
                .iter()
                .filter(|o| o.affordable)
                .map(|o| Decision::ChooseSticker {
                    sticker: o.sticker.id,
                })
                .collect::<Vec<_>>()
                .into_iter(),
        ),
        DecisionRequest::ChooseStickerTarget { candidates, .. } => Box::new(
            candidates
                .iter()
                .map(|&target| Decision::ChooseStickerTarget { target })
                .collect::<Vec<_>>()
                .into_iter(),
        ),
        DecisionRequest::ChooseStickerPosition { names, .. } => Box::new(
            (0..names.len())
                .map(|position| Decision::ChooseStickerPosition { position })
                .collect::<Vec<_>>()
                .into_iter(),
        ),
        DecisionRequest::ChooseFace {
            options,
            cancellable,
            ..
        } => {
            let mut list = Vec::new();
            if *cancellable {
                list.push(Decision::CancelCast);
            }
            for i in 0..options.len() {
                list.push(Decision::ChooseFace { choice_index: i });
            }
            Box::new(list.into_iter())
        }
        DecisionRequest::ChooseOutsideGameCard { cards, .. } => {
            Box::new((0..cards.len()).map(|i| Decision::ChooseOutsideGameCard { choice_index: i }))
        }
        DecisionRequest::PayWard { .. } => Box::new(
            vec![
                Decision::PayWard { pay: true },
                Decision::PayWard { pay: false },
            ]
            .into_iter(),
        ),
        DecisionRequest::PayUnless { .. } => Box::new(
            vec![
                Decision::PayUnless { pay: true },
                Decision::PayUnless { pay: false },
            ]
            .into_iter(),
        ),
        DecisionRequest::ChooseNamed { options, .. } => Box::new(
            (0..options.len())
                .map(|choice| Decision::ChooseNamed { choice, name: None })
                .collect::<Vec<_>>()
                .into_iter(),
        ),
        DecisionRequest::ChooseGraveyardCards { options, max, .. } => Box::new(
            vec![
                Decision::ChooseGraveyardCards {
                    choices: Vec::new(),
                },
                Decision::ChooseGraveyardCards {
                    choices: most_cards(options, *max),
                },
            ]
            .into_iter(),
        ),
        DecisionRequest::ChooseDamageSource { options, .. } => Box::new(
            options
                .iter()
                .map(|&source| Decision::ChooseDamageSource { source })
                .collect::<Vec<_>>()
                .into_iter(),
        ),
        DecisionRequest::ChooseCopy {
            candidates,
            optional,
            ..
        } => {
            let mut list = if *optional || candidates.is_empty() {
                vec![Decision::ChooseCopy { choice: None }]
            } else {
                Vec::new()
            };
            for &c in candidates {
                list.push(Decision::ChooseCopy { choice: Some(c) });
            }
            Box::new(list.into_iter())
        }
        DecisionRequest::ChooseLegend { options, .. } => {
            let list: Vec<Decision> = options
                .iter()
                .map(|&keep| Decision::ChooseLegend { keep })
                .collect();
            Box::new(list.into_iter())
        }
        DecisionRequest::OrderLibraryCards { cards, .. } => {
            Box::new(std::iter::once(Decision::OrderLibraryCards {
                order: cards.clone(),
            }))
        }
        DecisionRequest::ChooseAttachment {
            options, optional, ..
        } => {
            let list: Vec<Decision> = options
                .iter()
                .map(|&target| Some(target))
                .chain(optional.then_some(None))
                .map(|target| Decision::ChooseAttachment { target })
                .collect();
            Box::new(list.into_iter())
        }
        DecisionRequest::ChooseAttackTarget { options, .. } => {
            let list: Vec<Decision> = options
                .iter()
                .map(|&target| Decision::ChooseAttackTarget { target })
                .collect();
            Box::new(list.into_iter())
        }
        DecisionRequest::ChooseDungeon { options, .. } => {
            let list: Vec<Decision> = options
                .iter()
                .map(|card_id| Decision::ChooseDungeon {
                    card_id: card_id.clone(),
                })
                .collect();
            Box::new(list.into_iter())
        }
        DecisionRequest::ChooseRoom { options, .. } => {
            let list: Vec<Decision> = options
                .iter()
                .map(|&room| Decision::ChooseRoom { room })
                .collect();
            Box::new(list.into_iter())
        }
        DecisionRequest::ShortcutProposal { .. } => {
            Box::new([Decision::AcceptShortcut].into_iter())
        }
        DecisionRequest::ChooseCommandZone { .. } => Box::new(
            [
                Decision::ChooseCommandZone { move_it: true },
                Decision::ChooseCommandZone { move_it: false },
            ]
            .into_iter(),
        ),
        DecisionRequest::SeparatePiles { cards, .. } => Box::new(
            pile_splits(cards.len())
                .into_iter()
                .map(|first_pile| Decision::SeparatePiles { first_pile }),
        ),
        DecisionRequest::ChooseSector { creatures, .. } => Box::new((0..3u8).map(move |sector| {
            Decision::ChooseSector {
                sectors: creatures
                    .iter()
                    .map(|(g, n)| (*g, vec![sector; *n]))
                    .collect(),
            }
        })),
        DecisionRequest::ChooseParty { options, .. } => Box::new(
            std::iter::once(Decision::ChooseParty {
                creatures: Vec::new(),
            })
            .chain(options.iter().map(|&one| Decision::ChooseParty {
                creatures: vec![one],
            })),
        ),
        DecisionRequest::ChoosePile { .. } => Box::new(
            [
                Decision::ChoosePile { pile: 0 },
                Decision::ChoosePile { pile: 1 },
            ]
            .into_iter(),
        ),
        DecisionRequest::ChooseDoor { doors, .. } => {
            Box::new(doors.iter().map(|d| Decision::ChooseDoor { door: *d }))
        }
        DecisionRequest::CallCoinFlip { .. } => Box::new(
            [
                Decision::CallCoinFlip {
                    side: mtg_ir::CoinSide::Heads,
                },
                Decision::CallCoinFlip {
                    side: mtg_ir::CoinSide::Tails,
                },
            ]
            .into_iter(),
        ),
        DecisionRequest::ModifyDieRoll { .. } => {
            Box::new(std::iter::once(Decision::ModifyDieRoll {
                option_index: None,
                die_index: 0,
            }))
        }
        DecisionRequest::IgnoreDieRoll { tied_indices, .. } => Box::new(
            tied_indices
                .iter()
                .map(|&die_index| Decision::IgnoreDieRoll { die_index }),
        ),
        DecisionRequest::ChooseStoredDieRolls { .. } => {
            Box::new(std::iter::once(Decision::ChooseStoredDieRolls {
                indices: Vec::new(),
            }))
        }
        DecisionRequest::GameOver(_) => Box::new(std::iter::empty()),
    }
}

/// Every way to put `count` cards into a first pile, or a few of them when there are many.
fn pile_splits(count: usize) -> Vec<Vec<usize>> {
    if count > 8 {
        return vec![Vec::new(), (0..count).collect(), (0..count / 2).collect()];
    }
    (0..1usize << count)
        .map(|mask| (0..count).filter(|i| mask & (1 << i) != 0).collect())
        .collect()
}

/// Every choice of `k` items where an item may be chosen more than once, each in the order of
/// `items`.
fn multisets<T: Clone>(items: &[T], k: usize) -> Vec<Vec<T>> {
    if k == 0 {
        return vec![Vec::new()];
    }
    let mut res = Vec::new();
    for (i, item) in items.iter().enumerate() {
        for mut rest in multisets(&items[i..], k - 1) {
            rest.insert(0, item.clone());
            res.push(rest);
        }
    }
    res
}

fn combinations<T: Clone>(items: &[T], k: usize) -> Vec<Vec<T>> {
    if k == 0 {
        return vec![Vec::new()];
    }
    if items.len() < k {
        return Vec::new();
    }
    let mut res = Vec::new();
    fn recurse<T: Clone>(
        items: &[T],
        k: usize,
        start: usize,
        current: &mut Vec<T>,
        res: &mut Vec<Vec<T>>,
    ) {
        if current.len() == k {
            res.push(current.clone());
            return;
        }
        for i in start..items.len() {
            current.push(items[i].clone());
            recurse(items, k, i + 1, current, res);
            current.pop();
        }
    }
    recurse(items, k, 0, &mut Vec::new(), &mut res);
    res
}

fn cartesian_product<T: Clone>(pools: &[Vec<T>]) -> Vec<Vec<T>> {
    if pools.is_empty() {
        return vec![Vec::new()];
    }
    let mut result = vec![Vec::new()];
    for pool in pools {
        if pool.is_empty() {
            return Vec::new();
        }
        let mut next = Vec::new();
        for item in pool {
            for existing in &result {
                let mut extended = existing.clone();
                extended.push(item.clone());
                next.push(extended);
            }
        }
        result = next;
    }
    result
}

/// As many of the offered graveyard cards as the request allows.
fn most_cards(options: &[GroupId], max: Option<u32>) -> Vec<GroupId> {
    let max = max.map_or(options.len(), |max| max as usize);
    options.iter().copied().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::{combinations, multisets};

    #[test]
    fn multisets_choose_an_item_more_than_once() {
        assert_eq!(
            multisets(&[0, 1], 3),
            vec![vec![0, 0, 0], vec![0, 0, 1], vec![0, 1, 1], vec![1, 1, 1]]
        );
        assert_eq!(multisets::<usize>(&[], 2), Vec::<Vec<usize>>::new());
        assert_eq!(multisets(&[4], 0), vec![Vec::<i32>::new()]);
    }

    #[test]
    fn combinations_never_repeat_an_item() {
        assert_eq!(
            combinations(&[0, 1, 2], 2),
            vec![vec![0, 1], vec![0, 2], vec![1, 2]]
        );
        assert!(combinations(&[0, 1], 3).is_empty());
    }
}
