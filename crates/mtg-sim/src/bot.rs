use mtg_core::AttackTarget;
use mtg_core::catalog::CardCatalog;
use mtg_core::decision::{
    BlockAssignment, Decision, DecisionRequest, PermanentPickPurpose, PriorityAction,
    SpecialActionKind,
};
use mtg_core::game::Game;
use mtg_core::keywords::crew::fewest_to_tap;
use mtg_core::object::{GroupId, TargetChoice};
use mtg_core::qty::Qty;
use mtg_core::rng::Rng;
use mtg_core::view::SeatView;
use std::cell::OnceCell;
use std::sync::Arc;

pub use crate::bots::heuristic::HeuristicBot;
pub use crate::bots::search::SearchBot;

pub trait Bot: Send {
    fn name(&self) -> String;
    fn decide(&mut self, ctx: &mut BotContext<'_>) -> Option<Decision>;
}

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

    pub fn required_combat_decision(&self) -> Decision {
        self.game
            .required_combat_decision()
            .unwrap_or(Decision::PassPriority)
    }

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

    fn decide(&mut self, ctx: &mut BotContext<'_>) -> Option<Decision> {
        let len = ctx.candidate_decisions().len();
        if len == 0 {
            return None;
        }
        let idx = ctx.rng().next_bounded(len as u64) as usize;
        Some(ctx.candidate_decisions()[idx].clone())
    }
}

fn attacks_with_all(
    attackers: &[GroupId],
    target: AttackTarget,
    band_rules: &[mtg_core::keywords::BandRule],
) -> Vec<Decision> {
    let attacks: Vec<(GroupId, Qty, AttackTarget)> =
        attackers.iter().map(|&id| (id, Qty::ONE, target)).collect();
    let bands = band_rules
        .iter()
        .filter_map(|rule| rule.largest_band(&attacks, target))
        .map(|band| vec![band]);
    std::iter::once(Vec::new())
        .chain(bands)
        .map(|bands| Decision::DeclareAttackers {
            attacks: attacks.clone(),
            bands,
        })
        .collect()
}

pub fn is_legal(game: &Game, decision: &Decision) -> bool {
    let mut clone = game.clone();
    clone.submit(decision.clone()).is_ok()
}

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
                    let pool = if fresh.is_empty() && !spec.up_to {
                        &legal_choices[i]
                    } else {
                        &fresh
                    };
                    match pool.first() {
                        Some(&first) => chosen.push(first),
                        None if spec.up_to => chosen.push(TargetChoice::Skipped),
                        None => {}
                    }
                }
                if chosen.len() == targets.iter().filter(|t| t.count > 0).count() {
                    raw.push(Decision::ChooseTargets { targets: chosen });
                }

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
                    let pool = if fresh.is_empty() && !spec.up_to {
                        &legal_choices[i]
                    } else {
                        &fresh
                    };
                    match pool.last() {
                        Some(&last) => rev_chosen.push(last),
                        None if spec.up_to => rev_chosen.push(TargetChoice::Skipped),
                        None => {}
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
            convoke,
            payable_with_life,
            cancellable,
            ..
        } => {
            if *can_auto_pay {
                raw.push(Decision::PayMana { auto: true });
            } else {
                raw.extend(game.next_mana_decision());
            }
            raw.extend(
                convoke
                    .iter()
                    .map(|&group_id| Decision::ConvokeWith { group_id }),
            );
            raw.extend(
                payable_with_life
                    .iter()
                    .map(|&color| Decision::PaySymbolWithLife { color }),
            );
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
            band_rules,
            ..
        } => {
            raw.extend(game.required_combat_decision());
            for def in defenders {
                if !legal_attackers.is_empty() {
                    raw.extend(attacks_with_all(legal_attackers, *def, band_rules));
                }
                for &id in legal_attackers {
                    raw.push(Decision::DeclareAttackers {
                        attacks: vec![(id, Qty::ONE, *def)],
                        bands: Vec::new(),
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
            let most = if *allow_repeat {
                *max_modes
            } else {
                (*max_modes).min(legal_modes.len())
            };
            for len in [*min_modes, most] {
                tries.push(legal_modes.iter().cycle().take(len).copied().collect());
            }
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
            assists: Some(_),
            max,
            ..
        } => {
            raw.push(Decision::ChooseX { x_value: Qty::ZERO });
            raw.extend(max.clone().map(|x_value| Decision::ChooseX { x_value }));
        }
        DecisionRequest::ChooseX {
            min,
            max,
            cancellable,
            ..
        } => {
            let min_i64 = min.to_i64().unwrap_or(0);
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
            options,
            up_to: true,
            materials_at_least,
            ..
        } => raw.extend(any_number_sacrificed(options, *materials_at_least)),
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
            keyword,
            power,
            options,
            cancellable,
            ..
        } => {
            if *cancellable {
                raw.push(Decision::CancelCast);
            }
            if let Some(choices) = fewest_to_tap(*keyword, *power, options) {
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
        DecisionRequest::ChooseSticker {
            options,
            may_decline,
            ..
        } => {
            for o in options.iter().filter(|o| o.affordable) {
                raw.push(Decision::ChooseSticker {
                    sticker: Some(o.sticker.id),
                });
            }
            if *may_decline {
                raw.push(Decision::ChooseSticker { sticker: None });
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
        DecisionRequest::ChooseNamed { .. } => raw.extend(req.named_choices()),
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
        DecisionRequest::ChooseGraveyardCards { .. } => raw.extend(graveyard_choices(game, req)),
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
        DecisionRequest::ArrangeLibraryTop {
            cards,
            arrange_kind,
            ..
        } => {
            let ids: Vec<_> = cards.iter().map(|c| c.group_id).collect();
            raw.push(Decision::ArrangeLibraryTop {
                top: ids.clone(),
                other: Vec::new(),
            });
            if !arrange_kind.keeps_cards_together() {
                raw.push(Decision::ArrangeLibraryTop {
                    top: Vec::new(),
                    other: ids,
                });
            }
        }
        DecisionRequest::ChooseLibraryCards {
            cards, min, max, ..
        } => {
            let selectable: Vec<_> = cards
                .iter()
                .filter(|c| c.selectable)
                .map(|c| c.group_id)
                .collect();
            let take_max = (*max).min(selectable.len());
            raw.push(Decision::ChooseLibraryCards {
                chosen: selectable.iter().take(take_max).copied().collect(),
            });
            if *min == 0 && take_max > 0 {
                raw.push(Decision::ChooseLibraryCards { chosen: Vec::new() });
            }
        }
        DecisionRequest::ChooseHandCards { .. } => {
            raw.extend(
                [true, false]
                    .map(|most| game.default_hand_cards(most))
                    .map(|choices| Decision::ChooseHandCards { choices }),
            );
        }
        DecisionRequest::ChooseBehold { options, .. } => {
            raw.extend(
                options
                    .iter()
                    .map(|id| Decision::ChooseBehold { choice: Some(*id) }),
            );
            raw.push(Decision::ChooseBehold { choice: None });
        }
        DecisionRequest::ChooseProliferate {
            permanent_options,
            player_options,
            ..
        } => {
            raw.push(Decision::ChooseProliferate {
                permanents: permanent_options.clone(),
                players: player_options.clone(),
            });
            raw.push(Decision::ChooseProliferate {
                permanents: Vec::new(),
                players: Vec::new(),
            });
        }
        DecisionRequest::ChoosePermanent {
            options, purpose, ..
        } => raw.extend(permanent_choices(options, purpose)),
        DecisionRequest::ChooseExert { options, .. } => raw.extend(exert_choices(options)),
        DecisionRequest::ChoosePlayer { options, .. } => raw.extend(
            options
                .iter()
                .map(|&choice| Decision::ChoosePlayer { choice }),
        ),
        DecisionRequest::ChooseVote {
            options, optional, ..
        } => raw.extend(vote_choices(options.len(), *optional)),
        DecisionRequest::ChooseEffectOption { options, .. } => {
            raw.extend((0..options.len()).map(|choice| Decision::ChooseEffectOption { choice }));
        }
        DecisionRequest::ChooseTimeTravel { options, .. } => {
            raw.push(Decision::ChooseTimeTravel {
                choices: Vec::new(),
            });
            for &(gid, _) in options {
                raw.push(Decision::ChooseTimeTravel {
                    choices: vec![(gid, false)],
                });
                raw.push(Decision::ChooseTimeTravel {
                    choices: vec![(gid, true)],
                });
            }
        }
        DecisionRequest::ChooseOptionalCosts {
            options,
            one_only,
            may_decline,
            ..
        } => {
            raw.extend(optional_cost_choices(options, *one_only, *may_decline));
        }
        DecisionRequest::ChooseWaterbend { .. } => {
            raw.push(Decision::ChooseWaterbend {
                choices: Vec::new(),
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
            for sector in mtg_core::sectors::Sector::ALL {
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
            | DecisionRequest::ArrangeLibraryTop { .. }
            | DecisionRequest::ChooseLibraryCards { .. }
            | DecisionRequest::ChooseBehold { .. }
            | DecisionRequest::ChooseHandCards { .. }
            | DecisionRequest::ChooseProliferate { .. }
            | DecisionRequest::ChoosePermanent { .. }
            | DecisionRequest::ChooseExert { .. }
            | DecisionRequest::ChoosePlayer { .. }
            | DecisionRequest::ChooseVote { .. }
            | DecisionRequest::ChooseEffectOption { .. }
            | DecisionRequest::ChooseTimeTravel { .. }
            | DecisionRequest::ChooseWaterbend { .. }
            | DecisionRequest::ChooseDungeon { .. }
            | DecisionRequest::ChooseRoom { .. }
            | DecisionRequest::ChooseCommandZone { .. }
            | DecisionRequest::ChooseCopy { .. }
            | DecisionRequest::ChooseNamed { .. }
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

    let mut deduped = Vec::with_capacity(verified.len());
    for d in verified.drain(..) {
        if !deduped.contains(&d) {
            deduped.push(d);
        }
    }

    deduped.sort_by_key(|d| matches!(d, Decision::CancelCast));
    deduped
}

pub fn all_legal_decisions(game: &Game) -> impl Iterator<Item = Decision> + '_ {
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
            current,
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
                        let mut choices = legal_choices[slot].clone();
                        if targets[slot].up_to && current.is_empty() {
                            choices.push(TargetChoice::Skipped);
                        }
                        per_slot.push(choices);
                    } else {
                        per_slot.push(Vec::new());
                    }
                }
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
            convoke,
            payable_with_life,
            cancellable,
            ..
        } => {
            let mut list = Vec::new();
            if *can_auto_pay {
                list.push(Decision::PayMana { auto: true });
            } else {
                list.extend(game.next_mana_decision());
            }
            list.extend(
                convoke
                    .iter()
                    .map(|&group_id| Decision::ConvokeWith { group_id }),
            );
            list.extend(
                payable_with_life
                    .iter()
                    .map(|&color| Decision::PaySymbolWithLife { color }),
            );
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
            band_rules,
            ..
        } => {
            let mut list: Vec<Decision> = game.required_combat_decision().into_iter().collect();
            for def in defenders {
                for &id in legal_attackers {
                    list.push(Decision::DeclareAttackers {
                        attacks: vec![(id, Qty::ONE, *def)],
                        bands: Vec::new(),
                    });
                }
                if legal_attackers.len() > 1 {
                    list.extend(attacks_with_all(legal_attackers, *def, band_rules));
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
            options,
            up_to: true,
            materials_at_least,
            ..
        } => Box::new(any_number_sacrificed(options, *materials_at_least)),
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
            keyword,
            power,
            options,
            cancellable,
            ..
        } => {
            let mut list = Vec::new();
            if *cancellable {
                list.push(Decision::CancelCast);
            }
            if let Some(choices) = fewest_to_tap(*keyword, *power, options) {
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
                    sticker: Some(o.sticker.id),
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
        DecisionRequest::ChooseNamed { .. } => Box::new(req.named_choices().into_iter()),
        DecisionRequest::ChooseGraveyardCards { .. } => {
            Box::new(graveyard_choices(game, req).into_iter())
        }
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
        DecisionRequest::ArrangeLibraryTop {
            cards,
            arrange_kind,
            ..
        } => {
            let ids: Vec<_> = cards.iter().map(|c| c.group_id).collect();
            let mut list = vec![Decision::ArrangeLibraryTop {
                top: ids.clone(),
                other: Vec::new(),
            }];
            if !arrange_kind.keeps_cards_together() {
                list.push(Decision::ArrangeLibraryTop {
                    top: Vec::new(),
                    other: ids,
                });
            }
            Box::new(list.into_iter())
        }
        DecisionRequest::ChooseLibraryCards {
            cards, min, max, ..
        } => {
            let selectable: Vec<_> = cards
                .iter()
                .filter(|c| c.selectable)
                .map(|c| c.group_id)
                .collect();
            let take_max = (*max).min(selectable.len());
            let mut list = vec![Decision::ChooseLibraryCards {
                chosen: selectable.iter().take(take_max).copied().collect(),
            }];
            if *min == 0 && take_max > 0 {
                list.push(Decision::ChooseLibraryCards { chosen: Vec::new() });
            }
            Box::new(list.into_iter())
        }
        DecisionRequest::ChooseHandCards { .. } => Box::new(
            [true, false]
                .map(|most| Decision::ChooseHandCards {
                    choices: game.default_hand_cards(most),
                })
                .into_iter(),
        ),
        DecisionRequest::ChooseBehold { options, .. } => Box::new(
            options
                .iter()
                .map(|id| Decision::ChooseBehold { choice: Some(*id) })
                .chain(std::iter::once(Decision::ChooseBehold { choice: None })),
        ),
        DecisionRequest::ChooseProliferate {
            permanent_options,
            player_options,
            ..
        } => Box::new(
            [
                Decision::ChooseProliferate {
                    permanents: permanent_options.clone(),
                    players: player_options.clone(),
                },
                Decision::ChooseProliferate {
                    permanents: Vec::new(),
                    players: Vec::new(),
                },
            ]
            .into_iter(),
        ),
        DecisionRequest::ChoosePermanent {
            options, purpose, ..
        } => Box::new(permanent_choices(options, purpose)),
        DecisionRequest::ChooseExert { options, .. } => Box::new(exert_choices(options)),
        DecisionRequest::ChoosePlayer { options, .. } => Box::new(
            options
                .iter()
                .map(|&choice| Decision::ChoosePlayer { choice }),
        ),
        DecisionRequest::ChooseVote {
            options, optional, ..
        } => Box::new(vote_choices(options.len(), *optional)),
        DecisionRequest::ChooseEffectOption { options, .. } => {
            Box::new((0..options.len()).map(|choice| Decision::ChooseEffectOption { choice }))
        }
        DecisionRequest::ChooseTimeTravel { .. } => {
            Box::new(std::iter::once(Decision::ChooseTimeTravel {
                choices: Vec::new(),
            }))
        }
        DecisionRequest::ChooseOptionalCosts {
            options,
            one_only,
            may_decline,
            ..
        } => Box::new(optional_cost_choices(options, *one_only, *may_decline).into_iter()),
        DecisionRequest::ChooseWaterbend { .. } => {
            Box::new(std::iter::once(Decision::ChooseWaterbend {
                choices: Vec::new(),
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
        DecisionRequest::ChooseSector { creatures, .. } => Box::new(
            mtg_core::sectors::Sector::ALL
                .into_iter()
                .map(move |sector| Decision::ChooseSector {
                    sectors: creatures
                        .iter()
                        .map(|(g, n)| (*g, vec![sector; *n]))
                        .collect(),
                }),
        ),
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

fn pile_splits(count: usize) -> Vec<Vec<usize>> {
    if count > 8 {
        return vec![Vec::new(), (0..count).collect(), (0..count / 2).collect()];
    }
    (0..1usize << count)
        .map(|mask| (0..count).filter(|i| mask & (1 << i) != 0).collect())
        .collect()
}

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

fn graveyard_choices(game: &Game, request: &DecisionRequest) -> Vec<Decision> {
    let DecisionRequest::ChooseGraveyardCards {
        options,
        max,
        min_mana_value,
        min_cards,
        cancellable,
        ..
    } = request
    else {
        return Vec::new();
    };
    let mut choices = Vec::new();
    if *min_cards == 0 && *min_mana_value == 0 {
        choices.push(Vec::new());
    } else if *min_cards > 0 && *min_mana_value == 0 {
        choices.push(most_cards(game, options, Some(*min_cards)));
    }
    choices.push(most_cards(game, options, *max));
    let cancel = cancellable.then_some(Decision::CancelCast);
    choices
        .into_iter()
        .map(|choices| Decision::ChooseGraveyardCards { choices })
        .chain(cancel)
        .collect()
}

fn most_cards(game: &Game, options: &[GroupId], max: Option<u32>) -> Vec<GroupId> {
    let copies = |card: GroupId| {
        game.players
            .iter()
            .find_map(|player| player.graveyard.find(card))
            .and_then(|group| group.qty.to_usize())
            .unwrap_or(1)
    };
    let one_of_each = options.iter().copied();
    let others = options
        .iter()
        .flat_map(|card| std::iter::repeat_n(*card, copies(*card).saturating_sub(1)));
    one_of_each
        .chain(others)
        .take(max.map_or(options.len(), |max| max as usize))
        .collect()
}

pub(crate) fn first_of_the_piles(options: &[(GroupId, Qty)], count: Qty) -> Vec<(GroupId, Qty)> {
    let mut left = count;
    let mut taken = Vec::new();
    for (id, qty) in options {
        if !left.is_positive() {
            break;
        }
        let take = if *qty < left {
            qty.clone()
        } else {
            left.clone()
        };
        left = &left - &take;
        taken.push((*id, take));
    }
    taken
}

fn any_number_sacrificed(
    options: &[(GroupId, Qty)],
    at_least: Option<u32>,
) -> impl Iterator<Item = Decision> + use<> {
    let nothing = std::iter::once(Vec::new());
    let one = options
        .iter()
        .map(|(id, _)| vec![(*id, Qty::ONE)])
        .collect::<Vec<_>>();
    let everything = (options.len() > 1 || options.iter().any(|(_, qty)| *qty > Qty::ONE))
        .then(|| options.to_vec());
    let least = Qty::from(u64::from(at_least.unwrap_or(0)));
    let just_enough = at_least
        .is_some()
        .then(|| first_of_the_piles(options, least));
    just_enough
        .into_iter()
        .chain(nothing)
        .chain(one)
        .chain(everything)
        .map(|choices| Decision::ChooseSacrifice { choices })
}

fn exert_choices(options: &[mtg_core::object::GroupId]) -> impl Iterator<Item = Decision> + use<> {
    let all = options
        .iter()
        .map(|&gid| (gid, mtg_core::qty::Qty::ONE))
        .collect();
    [all, Vec::new()]
        .into_iter()
        .map(|chosen| Decision::ChooseExert { chosen })
}

fn permanent_choices(
    options: &[GroupId],
    purpose: &PermanentPickPurpose,
) -> impl Iterator<Item = Decision> + use<> {
    let decline = matches!(
        purpose,
        PermanentPickPurpose::Exploit
            | PermanentPickPurpose::Encode
            | PermanentPickPurpose::Enlist { .. }
            | PermanentPickPurpose::Harmonize { may_decline: true }
    )
    .then_some(Decision::CancelCast);
    let options = options.to_vec();
    options
        .into_iter()
        .map(|choice| Decision::ChoosePermanent { choice })
        .chain(decline)
}

fn vote_choices(options: usize, optional: bool) -> impl Iterator<Item = Decision> {
    (0..options)
        .map(Some)
        .chain(optional.then_some(None))
        .map(|choice| Decision::ChooseVote { choice })
}

fn optional_cost_choices(
    options: &[mtg_core::OptionalCost],
    one_only: bool,
    may_decline: bool,
) -> Vec<Decision> {
    let none = vec![0; options.len()];
    let mut choices: Vec<Vec<u32>> = options
        .iter()
        .enumerate()
        .filter(|(_, option)| option.max > 0)
        .map(|(index, option)| {
            let mut times = none.clone();
            times[index] = option.max;
            times
        })
        .collect();
    let all: Vec<u32> = options.iter().map(|option| option.max).collect();
    if choices.len() > 1 && !one_only {
        choices.insert(0, all);
    }
    if may_decline {
        choices.push(none);
    }
    choices
        .into_iter()
        .map(|times| Decision::ChooseOptionalCosts { times })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{combinations, multisets, optional_cost_choices};
    use mtg_core::{Decision, OptionalCost};
    use mtg_ir::{KeywordId, ManaCost};

    #[test]
    fn additional_costs_are_offered_only_in_payable_combinations() {
        let kicker = OptionalCost {
            keyword: KeywordId::Kicker,
            cost: Vec::new(),
            mana: ManaCost::default(),
            max: 1,
        };
        let options = [kicker.clone(), kicker];
        let times = |one_only, may_decline| -> Vec<Vec<u32>> {
            optional_cost_choices(&options, one_only, may_decline)
                .into_iter()
                .map(|decision| match decision {
                    Decision::ChooseOptionalCosts { times } => times,
                    other => panic!("{other:?}"),
                })
                .collect()
        };
        assert_eq!(times(true, false), vec![vec![1, 0], vec![0, 1]]);
        assert_eq!(
            times(false, true),
            vec![vec![1, 1], vec![1, 0], vec![0, 1], vec![0, 0]]
        );
    }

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
