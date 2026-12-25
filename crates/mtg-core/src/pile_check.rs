use crate::combat::{AttackDeclaration, BlockerDamage, BlockerShare, CopyDamage, DamageAssignment};
use crate::continuous::ComputedAbility;
use crate::decision::{BlockAssignment, Decision, DecisionRequest, PriorityAction};
use crate::game::Game;
use crate::object::{Group, GroupId, TargetChoice};
use crate::qty::Qty;
use crate::zone::{OrderedZone, UnorderedZone};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::panic::{AssertUnwindSafe, catch_unwind};

const MAX_PILE: usize = 16;
const SPLIT_BASE: u64 = 1 << 48;

fn member_id(pile: GroupId, index: usize) -> GroupId {
    if index == 0 {
        pile
    } else {
        GroupId(SPLIT_BASE + pile.0 * MAX_PILE as u64 + index as u64)
    }
}

fn pile_of(member: GroupId) -> GroupId {
    member
        .0
        .checked_sub(SPLIT_BASE)
        .map_or(member, |index| GroupId(index / MAX_PILE as u64))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PileMismatch {
    pub section: String,
    pub merged: String,
    pub split: String,
}

impl std::fmt::Display for PileMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} differs\n  merged: {}\n  split:  {}",
            self.section, self.merged, self.split
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PileCheck {
    Matched,
    Skipped(&'static str),
    Mismatch(PileMismatch),
}

pub fn check_decision(game: &Game, decision: &Decision) -> PileCheck {
    let mut merged = game.clone();
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        merged.submit(decision.clone())?;
        merged.advance();
        Ok::<(), crate::DecisionError>(())
    }));
    if !matches!(outcome, Ok(Ok(()))) {
        return PileCheck::Skipped("the merged game rejected the decision");
    }
    check_step(game, decision, &merged)
}

pub fn check_step(before: &Game, decision: &Decision, after: &Game) -> PileCheck {
    if matches!(decision, Decision::ActivateAbility { qty, .. } if *qty != Qty::ONE)
        && !matches!(
            after.pending_request,
            Some(DecisionRequest::Priority { .. })
        )
    {
        return PileCheck::Skipped("one answer stands for several activations");
    }
    if matches!(decision, Decision::CancelCast) && before.library_moved_at.is_some() {
        return PileCheck::Skipped("the mana abilities that stay name objects of the merged game");
    }
    let mut split = match split_game(before) {
        Ok(game) => game,
        Err(reason) => return PileCheck::Skipped(reason),
    };
    let piles = pile_sizes(before);
    let source_in_use = source_in_use(before);
    let named_after = match decision {
        Decision::ChooseTargets { .. } => named_in_costs(before),
        Decision::ChooseSacrifice { .. } if source_in_use.is_none() => sources_on_the_stack(before),
        Decision::ActivateAbility { .. } => sources_on_the_stack(before),
        _ => HashMap::new(),
    };
    if names_a_whole_pile(decision, source_in_use, &named_after, &piles) {
        return PileCheck::Skipped("the source, the costs and the target use up one pile");
    }
    let decisions = match translate(decision, &piles, source_in_use, named_after) {
        Ok(decisions) => decisions,
        Err(reason) => return PileCheck::Skipped(reason),
    };
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        for decision in decisions {
            split.submit(decision)?;
            split.advance();
        }
        answer_choices_between_equal_objects(&mut split, after)?;
        if matches!(decision, Decision::PassPriority) {
            resolve_rest_of_pile(before, after, &mut split)?;
        }
        Ok::<(), crate::DecisionError>(())
    }));
    match outcome {
        Err(_) => return mismatch("step", "completed", "panicked"),
        Ok(Err(error)) => {
            return mismatch("step", "accepted", &format!("rejected with {error}"));
        }
        Ok(Ok(())) => {}
    }
    if after.rng != split.rng {
        return PileCheck::Skipped("the random numbers drawn differ");
    }
    let merged_form = canonical_form(after);
    let split_form = canonical_form(&split);
    for ((section, merged_text), (_, split_text)) in
        merged_form.sections.iter().zip(&split_form.sections)
    {
        if merged_text != split_text {
            return PileCheck::Mismatch(PileMismatch {
                section: section.clone(),
                merged: describe_difference(
                    merged_text,
                    &merged_form.texts,
                    split_text,
                    &split_form.texts,
                ),
                split: describe_difference(
                    split_text,
                    &split_form.texts,
                    merged_text,
                    &merged_form.texts,
                ),
            });
        }
    }
    PileCheck::Matched
}

/// The permanent whose ability is being activated. The merged game treats the other members of its
/// pile as the ones a cost or a target names first.
fn source_in_use(before: &Game) -> Option<GroupId> {
    if let Some((Decision::ActivateAbility { group_id, .. }, _)) = &before.pending_activation {
        return Some(*group_id);
    }
    let cast = before.pending_cast.as_ref()?;
    Some(
        cast.activation
            .as_ref()
            .map_or(cast.spell_group_id, |act| act.source_group_id),
    )
}

/// How many members of each pile the chosen costs name. The merged game targets another member
/// when the pile has one.
fn named_in_costs(before: &Game) -> HashMap<GroupId, usize> {
    let mut named: HashMap<GroupId, usize> = HashMap::new();
    for id in &before.activation_keyword_cost.returns {
        *named.entry(*id).or_default() += 1;
    }
    for (id, qty) in before.activation_sacrifice.iter().flatten() {
        *named.entry(*id).or_default() += qty.to_usize().unwrap_or(0);
    }
    named
}

/// When no member is left for the target, either the source or a member that pays is the target.
fn names_a_whole_pile(
    decision: &Decision,
    source_in_use: Option<GroupId>,
    named_in_costs: &HashMap<GroupId, usize>,
    piles: &HashMap<GroupId, usize>,
) -> bool {
    let (Decision::ChooseTargets { targets }, Some(source)) = (decision, source_in_use) else {
        return false;
    };
    let named = named_in_costs.get(&source).copied().unwrap_or(0);
    named > 0
        && targets.contains(&TargetChoice::Object(source))
        && piles.get(&source).is_some_and(|size| named + 1 >= *size)
}

/// The merged game keeps the source of a waiting ability and acts with another member.
fn sources_on_the_stack(before: &Game) -> HashMap<GroupId, usize> {
    before
        .stack
        .iter_top_to_bottom()
        .filter_map(|run| match &run.state.kind {
            crate::object::ObjectKind::Ability(ability) => Some((ability.source_group_id, 1)),
            _ => None,
        })
        .collect()
}

fn resolve_rest_of_pile(
    before: &Game,
    after: &Game,
    split: &mut Game,
) -> Result<(), crate::DecisionError> {
    let Some(pile) = before.stack.top() else {
        return Ok(());
    };
    if after.stack.find(pile.id).is_some() {
        return Ok(());
    }
    let members: Vec<GroupId> = (0..pile.qty.to_usize().unwrap_or(1))
        .map(|index| member_id(pile.id, index))
        .collect();
    while split
        .stack
        .top()
        .is_some_and(|top| members.contains(&top.id))
        && matches!(
            split.pending_request,
            Some(DecisionRequest::Priority { .. })
        )
    {
        split.submit(Decision::PassPriority)?;
        split.advance();
    }
    Ok(())
}

fn answer_choices_between_equal_objects(
    split: &mut Game,
    after: &Game,
) -> Result<(), crate::DecisionError> {
    loop {
        let answer = match (&split.pending_request, &after.pending_request) {
            (
                Some(DecisionRequest::OrderLibraryCards { .. }),
                Some(DecisionRequest::OrderLibraryCards { .. }),
            ) => return Ok(()),
            (Some(DecisionRequest::OrderLibraryCards { cards, .. }), _) => {
                Decision::OrderLibraryCards {
                    order: cards.clone(),
                }
            }
            (
                Some(DecisionRequest::OrderTriggers { seat, .. }),
                Some(DecisionRequest::OrderTriggers {
                    seat: after_seat, ..
                }),
            ) if seat == after_seat => return Ok(()),
            (Some(DecisionRequest::OrderTriggers { groups, .. }), _) => Decision::OrderTriggers {
                order: (0..groups.len()).collect(),
            },
            (
                Some(DecisionRequest::ChooseHandCards { .. }),
                Some(DecisionRequest::ChooseHandCards { .. }),
            ) => return Ok(()),
            (Some(DecisionRequest::ChooseHandCards { .. }), _) => {
                let fewest = split.default_hand_cards(false);
                Decision::ChooseHandCards {
                    choices: if fewest.is_empty() {
                        split.default_hand_cards(true)
                    } else {
                        fewest
                    },
                }
            }
            (Some(DecisionRequest::ChooseTargets { legal_choices, .. }), asked)
                if (!matches!(asked, Some(DecisionRequest::ChooseTargets { .. }))
                    || split.stack.total_count() < after.stack.total_count())
                    && legal_choices.iter().all(|choices| !choices.is_empty()) =>
            {
                Decision::ChooseTargets {
                    targets: legal_choices.iter().map(|choices| choices[0]).collect(),
                }
            }
            (
                Some(DecisionRequest::ChoosePermanent { .. }),
                Some(DecisionRequest::ChoosePermanent { .. }),
            ) => return Ok(()),
            (Some(DecisionRequest::ChoosePermanent { options, .. }), _) if !options.is_empty() => {
                let mut used = sources_on_the_stack(split);
                used.extend(source_in_use(split).map(|source| (source, 1)));
                let other = options.iter().find(|option| !used.contains_key(option));
                Decision::ChoosePermanent {
                    choice: *other.unwrap_or(&options[0]),
                }
            }
            (Some(DecisionRequest::DiscardToHandSize { cards, count, .. }), asked)
                if !matches!(asked, Some(DecisionRequest::DiscardToHandSize { .. })) =>
            {
                Decision::Discard {
                    card_ids: cards[..*count].to_vec(),
                }
            }
            (Some(DecisionRequest::ChooseReplacement { .. }), asked)
                if !matches!(asked, Some(DecisionRequest::ChooseReplacement { .. })) =>
            {
                Decision::ChooseReplacement { option_index: 0 }
            }
            (Some(DecisionRequest::ChooseLegend { options, .. }), asked)
                if !matches!(asked, Some(DecisionRequest::ChooseLegend { .. }))
                    && !options.is_empty() =>
            {
                Decision::ChooseLegend { keep: options[0] }
            }
            _ => return Ok(()),
        };
        split.submit(answer)?;
        split.advance();
    }
}

fn mismatch(section: &str, merged: &str, split: &str) -> PileCheck {
    PileCheck::Mismatch(PileMismatch {
        section: section.to_string(),
        merged: merged.to_string(),
        split: split.to_string(),
    })
}

fn describe_difference(
    own: &str,
    own_texts: &HashMap<String, String>,
    other: &str,
    other_texts: &HashMap<String, String>,
) -> String {
    let readable = |line: &str, texts: &HashMap<String, String>| {
        line.split(' ')
            .map(|word| texts.get(word).map_or(word, String::as_str))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let only_here: Vec<String> = own
        .lines()
        .filter(|l| !other.lines().any(|o| o == *l))
        .map(|l| readable(l, own_texts))
        .collect();
    let only_there: Vec<String> = other
        .lines()
        .filter(|l| !own.lines().any(|o| o == *l))
        .map(|l| readable(l, other_texts))
        .collect();
    let clip = |text: String| text.chars().take(700).collect::<String>();
    let mut described = Vec::new();
    for mine in &only_here {
        let mine_tokens: Vec<&str> = mine.split(", ").collect();
        let nearest = only_there.iter().max_by_key(|theirs| {
            let theirs: BTreeSet<&str> = theirs.split(", ").collect();
            mine_tokens.iter().filter(|t| theirs.contains(*t)).count()
        });
        let against: BTreeSet<&str> = nearest.map_or(BTreeSet::new(), |n| n.split(", ").collect());
        let differing: Vec<&str> = mine_tokens
            .iter()
            .copied()
            .filter(|t| !against.contains(t))
            .collect();
        described.push(match nearest {
            Some(theirs) if differing.is_empty() => from_first_difference(mine, theirs),
            _ => differing.join(", "),
        });
    }
    clip(described.join(
        "
",
    ))
}

fn from_first_difference(own: &str, other: &str) -> String {
    const SHOWN_BEFORE: usize = 80;
    let same = own
        .chars()
        .zip(other.chars())
        .take_while(|(a, b)| a == b)
        .count();
    own.chars()
        .skip(same.saturating_sub(SHOWN_BEFORE))
        .collect()
}

pub fn split_game(game: &Game) -> Result<Game, &'static str> {
    let mut split = game.clone();
    split_into_singles(&mut split)?;
    if let Some(request) = split.pending_request.as_mut() {
        expand_request(request, &pile_sizes(game))?;
    }
    Ok(split)
}

fn members_of(pile: GroupId, piles: &HashMap<GroupId, usize>) -> impl Iterator<Item = GroupId> {
    (0..piles.get(&pile).copied().unwrap_or(1)).map(move |index| member_id(pile, index))
}

fn expand_ids(ids: &mut Vec<GroupId>, piles: &HashMap<GroupId, usize>) {
    *ids = ids.iter().flat_map(|id| members_of(*id, piles)).collect();
}

fn expand_counted<T: Clone>(options: &mut Vec<(GroupId, Qty, T)>, piles: &HashMap<GroupId, usize>) {
    *options = options
        .iter()
        .flat_map(|(id, qty, extra)| {
            let count = qty.to_usize().unwrap_or(1);
            let kept_out = piles.get(id).map_or(0, |size| size.saturating_sub(count));
            members_of(*id, piles)
                .skip(kept_out)
                .map(|member| (member, Qty::ONE, extra.clone()))
                .collect::<Vec<_>>()
        })
        .collect();
}

fn expand_actions(actions: &mut Vec<PriorityAction>, piles: &HashMap<GroupId, usize>) {
    *actions = actions
        .iter()
        .flat_map(|action| {
            let pile = match action {
                PriorityAction::PlayLand { group_id }
                | PriorityAction::CastSpell { group_id }
                | PriorityAction::TakeCompanion { group_id }
                | PriorityAction::Special { group_id, .. }
                | PriorityAction::ActivateAbility { group_id, .. } => *group_id,
            };
            members_of(pile, piles)
                .map(|member| match action.clone() {
                    PriorityAction::PlayLand { .. } => {
                        PriorityAction::PlayLand { group_id: member }
                    }
                    PriorityAction::CastSpell { .. } => {
                        PriorityAction::CastSpell { group_id: member }
                    }
                    PriorityAction::TakeCompanion { .. } => {
                        PriorityAction::TakeCompanion { group_id: member }
                    }
                    PriorityAction::Special { action, .. } => PriorityAction::Special {
                        group_id: member,
                        action,
                    },
                    PriorityAction::ActivateAbility {
                        ability_index,
                        is_mana_ability,
                        ..
                    } => PriorityAction::ActivateAbility {
                        group_id: member,
                        ability_index,
                        qty: Qty::ONE,
                        is_mana_ability,
                    },
                })
                .collect::<Vec<_>>()
        })
        .collect();
}

fn expand_request(
    request: &mut DecisionRequest,
    piles: &HashMap<GroupId, usize>,
) -> Result<(), &'static str> {
    match request {
        DecisionRequest::LondonMulliganBottom { cards, .. }
        | DecisionRequest::OpeningHandActions { cards, .. }
        | DecisionRequest::DiscardToHandSize { cards, .. }
        | DecisionRequest::OrderLibraryCards { cards, .. } => expand_ids(cards, piles),
        DecisionRequest::DeclareAttackers {
            legal_attackers,
            band_rules,
            ..
        } => {
            expand_ids(legal_attackers, piles);
            for rule in band_rules {
                expand_ids(&mut rule.starters, piles);
                expand_ids(&mut rule.others, piles);
            }
        }
        DecisionRequest::DeclareBlockers {
            legal_blockers,
            attackers,
            ..
        } => {
            expand_ids(legal_blockers, piles);
            expand_ids(attackers, piles);
        }
        DecisionRequest::ChooseLegend { options, .. }
        | DecisionRequest::ChooseAttachment { options, .. }
        | DecisionRequest::ChooseDamageSource { options, .. }
        | DecisionRequest::ChooseGraveyardCards { options, .. }
        | DecisionRequest::ChooseHandCards { options, .. }
        | DecisionRequest::ChooseParty { options, .. } => expand_ids(options, piles),
        DecisionRequest::ChooseStickerTarget { candidates, .. }
        | DecisionRequest::ChooseCopy { candidates, .. } => expand_ids(candidates, piles),
        DecisionRequest::ChooseSacrifice { options, .. } => {
            let mut counted: Vec<(GroupId, Qty, ())> = options
                .iter()
                .map(|(id, qty)| (*id, qty.clone(), ()))
                .collect();
            expand_counted(&mut counted, piles);
            *options = counted.into_iter().map(|(id, qty, ())| (id, qty)).collect();
        }
        DecisionRequest::ChooseCrew { options, .. } => expand_counted(options, piles),
        DecisionRequest::ChooseTargets { legal_choices, .. } => {
            for choices in legal_choices {
                *choices = choices
                    .iter()
                    .flat_map(|choice| match choice {
                        TargetChoice::Object(id) => members_of(*id, piles)
                            .map(TargetChoice::Object)
                            .collect::<Vec<_>>(),
                        other => vec![*other],
                    })
                    .collect();
            }
        }
        DecisionRequest::AssignCombatDamage { choices, .. } => {
            *choices = choices
                .iter()
                .map(|choice| single_choice(choice, piles))
                .collect::<Result<_, _>>()?;
        }
        DecisionRequest::Priority { actions, .. } => expand_actions(actions, piles),
        DecisionRequest::PayMana {
            mana_abilities,
            convoke,
            ..
        } => {
            expand_actions(mana_abilities, piles);
            expand_ids(convoke, piles);
        }
        other => {
            let text = format!("{other:?}");
            if piles
                .keys()
                .any(|pile| text.contains(&format!("GroupId({})", pile.0)))
            {
                return Err("the request lists a pile");
            }
        }
    }
    Ok(())
}

fn spread_targets(targets: &mut [TargetChoice], piles: &HashMap<GroupId, usize>) {
    let mut seen: HashMap<GroupId, usize> = HashMap::new();
    for target in targets {
        if let TargetChoice::Object(id) = target
            && let Some(size) = piles.get(id)
        {
            let used = seen.entry(*id).or_default();
            if *used < *size {
                *target = TargetChoice::Object(member_id(*id, *used));
            }
            *used += 1;
        }
    }
}

fn explode(groups: Vec<Group>) -> Result<Vec<Group>, &'static str> {
    let mut singles = Vec::new();
    for group in groups {
        let count = group
            .qty
            .to_usize()
            .filter(|n| (1..=MAX_PILE).contains(n))
            .ok_or("a pile is too large to split")?;
        for index in 0..count {
            let mut single = group.clone();
            single.qty = Qty::ONE;
            single.id = member_id(group.id, index);
            singles.push(single);
        }
    }
    Ok(singles)
}

fn explode_unordered(zone: &mut UnorderedZone) -> Result<(), &'static str> {
    zone.keep_apart = true;
    zone.groups = explode(std::mem::take(&mut zone.groups))?;
    Ok(())
}

fn explode_ordered(zone: &mut OrderedZone) -> Result<(), &'static str> {
    zone.keep_apart = true;
    for single in explode(zone.drain_top_to_bottom())?.into_iter().rev() {
        zone.push_top_unmerged(single);
    }
    Ok(())
}

fn explode_stack(
    stack: &mut OrderedZone,
    sizes: &HashMap<GroupId, usize>,
) -> Result<(), &'static str> {
    let runs: HashMap<GroupId, usize> = stack
        .iter_top_to_bottom()
        .filter_map(|run| Some((run.id, run.qty.to_usize()?)))
        .collect();
    explode_ordered(stack)?;
    let mut taken: HashMap<GroupId, usize> = HashMap::new();
    for single in stack.iter_top_to_bottom_mut() {
        let run = pile_of(single.id);
        let Some(count) = runs.get(&run) else {
            continue;
        };
        let index = taken.entry(run).or_default();
        crate::ability_piles::spread_over_members(&mut single.state, |pile| {
            let size = sizes.get(&pile).filter(|size| count % **size == 0)?;
            Some(member_id(pile, *index * size / count))
        });
        *index += 1;
    }
    Ok(())
}

fn pile_sizes(game: &Game) -> HashMap<GroupId, usize> {
    let mut sizes = HashMap::new();
    let mut note = |group: &Group| {
        if let Some(n) = group.qty.to_usize().filter(|n| *n > 1) {
            sizes.insert(group.id, n);
        }
    };
    for group in game
        .battlefield
        .groups
        .iter()
        .chain(game.phased_out.iter().map(|p| &p.group))
        .chain(&game.exile.groups)
        .chain(&game.command.groups)
        .chain(&game.outside_game.groups)
        .chain(game.stack.iter_top_to_bottom())
    {
        note(group);
    }
    for player in &game.players {
        for group in player
            .hand
            .groups
            .iter()
            .chain(player.library.iter_top_to_bottom())
            .chain(player.graveyard.iter_top_to_bottom())
        {
            note(group);
        }
    }
    sizes
}

fn one_item_for_each_member(
    item: crate::resolution::StepResultItem,
    sizes: &HashMap<GroupId, usize>,
) -> Vec<crate::resolution::StepResultItem> {
    match sizes.get(&item.group_id) {
        Some(size) if item.qty.to_usize() == Some(*size) => members_of(item.group_id, sizes)
            .map(|member| crate::resolution::StepResultItem {
                group_id: member,
                qty: Qty::ONE,
                snapshot: item.snapshot.clone(),
            })
            .collect(),
        _ => vec![item],
    }
}

fn split_into_singles(game: &mut Game) -> Result<(), &'static str> {
    if let Some(checkpoint) = game.cast_checkpoint.as_mut() {
        split_into_singles(checkpoint)?;
    }
    if game.pending_triggers.iter().any(|t| t.qty != Qty::ONE)
        || game
            .pending_trigger
            .iter()
            .chain(&game.pending_modal_trigger)
            .any(|t| t.qty != Qty::ONE)
        || game.game_events.iter().any(|e| e.qty != Qty::ONE)
        || game
            .activation_sacrifice
            .iter()
            .chain(&game.activation_crew)
            .chain(&game.activation_keyword_cost.taps)
            .flatten()
            .any(|(_, qty)| *qty != Qty::ONE)
        || game
            .legend_moves_left
            .iter()
            .any(|(_, qty)| *qty != Qty::ONE)
    {
        return Err("a pile waits in the middle of an effect");
    }
    let sizes = pile_sizes(game);
    if let Some(source) = source_in_use(game).filter(|id| sizes.contains_key(id)) {
        let other = member_id(source, 1);
        let answers = &mut game.activation_keyword_cost;
        let counted = game
            .activation_sacrifice
            .iter_mut()
            .chain(&mut game.activation_crew)
            .chain(&mut answers.taps)
            .chain(&mut answers.sacrifices)
            .flatten()
            .map(|(id, _)| id);
        for id in counted.chain(&mut answers.permanent) {
            if *id == source {
                *id = other;
            }
        }
    }
    let mut taken: HashMap<GroupId, usize> =
        source_in_use(game).map(|id| (id, 1)).into_iter().collect();
    for id in &mut game.activation_keyword_cost.returns {
        if let Some(size) = sizes.get(id) {
            let index = taken.entry(*id).or_default();
            *id = member_id(*id, *index % size);
            *index += 1;
        }
    }
    if let Some(resolution) = &mut game.pending_resolution {
        for step in &mut resolution.context.steps {
            step.objects = std::mem::take(&mut step.objects)
                .into_iter()
                .flat_map(|item| one_item_for_each_member(item, &sizes))
                .collect();
        }
    }
    let attacks = std::mem::take(&mut game.attacks);
    for attack in attacks {
        let count = attack
            .qty
            .to_usize()
            .ok_or("an attack is too large to split")?;
        if sizes
            .get(&attack.attacker_group)
            .is_some_and(|n| *n != count)
        {
            return Err("an attack takes part of a pile");
        }
        for index in 0..count {
            game.attacks.push(AttackDeclaration {
                attacker_group: member_id(attack.attacker_group, index),
                qty: Qty::ONE,
                target: attack.target,
                defender_seat: attack.defender_seat,
            });
        }
    }
    let blocks = std::mem::take(&mut game.blocks);
    for block in blocks {
        if sizes.contains_key(&block.attacker_group) {
            return Err("a pile of attackers is blocked");
        }
        let count = block
            .qty
            .to_usize()
            .ok_or("a block is too large to split")?;
        for index in 0..count {
            game.blocks.push(crate::combat::BlockDeclaration {
                blocker_group: member_id(block.blocker_group, index),
                qty: Qty::ONE,
                attacker_group: block.attacker_group,
            });
        }
    }
    for run in game.stack.iter_top_to_bottom_mut() {
        spread_targets(&mut run.state.targets, &sizes);
        if let crate::object::ObjectKind::Ability(ability) = &mut run.state.kind {
            spread_targets(&mut ability.targets, &sizes);
        }
    }
    explode_unordered(&mut game.battlefield)?;
    explode_unordered(&mut game.exile)?;
    explode_unordered(&mut game.command)?;
    explode_unordered(&mut game.outside_game)?;
    explode_stack(&mut game.stack, &sizes)?;
    for player in &mut game.players {
        explode_unordered(&mut player.hand)?;
        explode_ordered(&mut player.library)?;
        explode_ordered(&mut player.graveyard)?;
    }
    Ok(())
}

struct Members<'a> {
    piles: &'a HashMap<GroupId, usize>,
    named_last: Option<GroupId>,
    named_after: HashMap<GroupId, usize>,
    used: HashMap<GroupId, usize>,
}

impl Members<'_> {
    fn take(&mut self, pile: GroupId, count: usize) -> Result<Vec<GroupId>, &'static str> {
        let size = self.piles.get(&pile).copied().unwrap_or(1);
        let used = self.used.entry(pile).or_default();
        if *used + count > size {
            return Err("a decision names more objects than a pile holds");
        }
        let first = usize::from(self.named_last == Some(pile))
            + self.named_after.get(&pile).copied().unwrap_or(0);
        let members = (*used..*used + count)
            .map(|index| member_id(pile, (index + first) % size))
            .collect();
        *used += count;
        Ok(members)
    }

    fn one(&mut self, pile: GroupId) -> Result<GroupId, &'static str> {
        Ok(self.take(pile, 1)?[0])
    }

    fn counted(&mut self, pile: GroupId, qty: &Qty) -> Result<Vec<GroupId>, &'static str> {
        let count = qty.to_usize().ok_or("a decision counts too many objects")?;
        self.take(pile, count)
    }
}

fn translate(
    decision: &Decision,
    piles: &HashMap<GroupId, usize>,
    source_in_use: Option<GroupId>,
    named_after: HashMap<GroupId, usize>,
) -> Result<Vec<Decision>, &'static str> {
    let mut members = Members {
        piles,
        named_last: source_in_use,
        named_after,
        used: HashMap::new(),
    };
    let single = |decision: Decision| Ok(vec![decision]);
    match decision {
        Decision::LondonMulliganBottom { card_ids } => single(Decision::LondonMulliganBottom {
            card_ids: card_ids
                .iter()
                .map(|id| members.one(*id))
                .collect::<Result<_, _>>()?,
        }),
        Decision::Discard { card_ids } => single(Decision::Discard {
            card_ids: card_ids
                .iter()
                .map(|id| members.one(*id))
                .collect::<Result<_, _>>()?,
        }),
        Decision::PlayLand { group_id } => single(Decision::PlayLand {
            group_id: members.one(*group_id)?,
        }),
        Decision::CastSpell { group_id } => single(Decision::CastSpell {
            group_id: members.one(*group_id)?,
        }),
        Decision::TakeCompanion { group_id } => single(Decision::TakeCompanion {
            group_id: members.one(*group_id)?,
        }),
        Decision::Special { group_id, special } => single(Decision::Special {
            group_id: members.one(*group_id)?,
            special: *special,
        }),
        Decision::ActivateAbility {
            group_id,
            ability_index,
            qty,
            color_choices,
        } => {
            let objects = members.counted(*group_id, qty)?;
            if objects.len() > 1 && color_choices.is_some() {
                return Err("a color choice spans several permanents");
            }
            Ok(objects
                .into_iter()
                .map(|group_id| Decision::ActivateAbility {
                    group_id,
                    ability_index: *ability_index,
                    qty: Qty::ONE,
                    color_choices: color_choices.clone(),
                })
                .collect())
        }
        Decision::ChooseTargets { targets } => single(Decision::ChooseTargets {
            targets: targets
                .iter()
                .map(|target| match target {
                    TargetChoice::Object(id) => Ok(TargetChoice::Object(members.one(*id)?)),
                    other => Ok(*other),
                })
                .collect::<Result<_, &'static str>>()?,
        }),
        Decision::DeclareAttackers { attacks, bands } => {
            let mut singles = Vec::new();
            let mut places: Vec<Vec<usize>> = Vec::new();
            for (group, qty, target) in attacks {
                let start = singles.len();
                for id in members.counted(*group, qty)? {
                    singles.push((id, Qty::ONE, *target));
                }
                places.push((start..singles.len()).collect());
            }
            single(Decision::DeclareAttackers {
                attacks: singles,
                bands: bands
                    .iter()
                    .map(|band| band.iter().flat_map(|i| places[*i].clone()).collect())
                    .collect(),
            })
        }
        Decision::DeclareBlockers { blocks } => {
            let mut singles = Vec::new();
            for block in blocks {
                if block.attackers != Qty::ONE || block.with_block.is_some() {
                    return Err("a block covers several attackers");
                }
                let attacker = if piles.contains_key(&block.attacker) {
                    members.one(block.attacker)?
                } else {
                    block.attacker
                };
                for blocker in members.counted(block.blocker, &block.blockers)? {
                    singles.push(BlockAssignment {
                        blocker,
                        blockers: Qty::ONE,
                        attacker,
                        attackers: Qty::ONE,
                        with_block: None,
                    });
                }
            }
            single(Decision::DeclareBlockers { blocks: singles })
        }
        Decision::ChooseSacrifice { choices } => single(Decision::ChooseSacrifice {
            choices: counted_choices(&mut members, choices)?,
        }),
        Decision::ChooseCrew { choices } => single(Decision::ChooseCrew {
            choices: counted_choices(&mut members, choices)?,
        }),
        Decision::ChooseCopy { choice } => single(Decision::ChooseCopy {
            choice: choice.map(|id| members.one(id)).transpose()?,
        }),
        Decision::ChooseDamageSource { source } => single(Decision::ChooseDamageSource {
            source: members.one(*source)?,
        }),
        Decision::ChooseGraveyardCards { choices } => single(Decision::ChooseGraveyardCards {
            choices: choices
                .iter()
                .map(|id| members.one(*id))
                .collect::<Result<_, _>>()?,
        }),
        Decision::ChooseHandCards { choices } => single(Decision::ChooseHandCards {
            choices: choices
                .iter()
                .map(|id| members.one(*id))
                .collect::<Result<_, _>>()?,
        }),
        Decision::ChooseLegend { keep } => single(Decision::ChooseLegend {
            keep: members.one(*keep)?,
        }),
        Decision::ChooseAttachment { target } => single(Decision::ChooseAttachment {
            target: target.map(|id| members.one(id)).transpose()?,
        }),
        Decision::OrderLibraryCards { order } => single(Decision::OrderLibraryCards {
            order: order.iter().flat_map(|id| members_of(*id, piles)).collect(),
        }),
        Decision::ChooseStickerTarget { target } => single(Decision::ChooseStickerTarget {
            target: members.one(*target)?,
        }),
        Decision::MulliganExileAndDraw { card_id } => single(Decision::MulliganExileAndDraw {
            card_id: members.one(*card_id)?,
        }),
        Decision::OpeningHandAction { card_id } => single(Decision::OpeningHandAction {
            card_id: card_id.map(|id| members.one(id)).transpose()?,
        }),
        Decision::ChooseParty { creatures } => single(Decision::ChooseParty {
            creatures: creatures
                .iter()
                .map(|id| members.one(*id))
                .collect::<Result<_, _>>()?,
        }),
        Decision::AssignCombatDamage { assignments } => {
            let mut singles = Vec::new();
            for assignment in assignments {
                singles.push(single_damage(assignment, &mut members)?);
            }
            single(Decision::AssignCombatDamage {
                assignments: singles,
            })
        }
        Decision::ChooseSector { .. } | Decision::MoveObjects { .. } => {
            Err("a decision this check does not translate")
        }
        other => single(other.clone()),
    }
}

fn single_damage(
    assignment: &DamageAssignment,
    members: &mut Members,
) -> Result<DamageAssignment, &'static str> {
    if members.piles.contains_key(&assignment.attacker) {
        return Err("a pile of attackers assigns damage");
    }
    let mut blockers = Vec::new();
    for blocker in &assignment.blockers {
        for copy in &blocker.split {
            for member in members.counted(blocker.blocker, &copy.copies)? {
                blockers.push(BlockerDamage {
                    blocker: member,
                    split: vec![CopyDamage {
                        copies: Qty::ONE,
                        each: copy.each,
                    }],
                });
            }
        }
    }
    Ok(DamageAssignment {
        attacker: assignment.attacker,
        blockers,
        player: assignment.player,
    })
}

fn single_choice(
    choice: &crate::combat::DamageChoice,
    piles: &HashMap<GroupId, usize>,
) -> Result<crate::combat::DamageChoice, &'static str> {
    let mut members = Members {
        piles,
        named_last: None,
        named_after: HashMap::new(),
        used: HashMap::new(),
    };
    let mut shares = Vec::new();
    for share in &choice.blockers {
        for member in members.counted(share.blocker, &share.copies)? {
            shares.push(BlockerShare {
                blocker: member,
                copies: Qty::ONE,
                lethal: share.lethal,
            });
        }
    }
    let mut suggested_members = Members {
        piles,
        named_last: None,
        named_after: HashMap::new(),
        used: HashMap::new(),
    };
    Ok(crate::combat::DamageChoice {
        blockers: shares,
        suggested: single_damage(&choice.suggested, &mut suggested_members)?,
        ..choice.clone()
    })
}

fn counted_choices(
    members: &mut Members,
    choices: &[(GroupId, Qty)],
) -> Result<Vec<(GroupId, Qty)>, &'static str> {
    let mut singles = Vec::new();
    for (group, qty) in choices {
        for id in members.counted(*group, qty)? {
            singles.push((id, Qty::ONE));
        }
    }
    Ok(singles)
}

struct Placed<'a> {
    zone: String,
    group: &'a Group,
}

fn digest(text: &str, texts: &mut HashMap<String, String>) -> String {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    let key = format!("{:016x}", hasher.finish());
    texts.entry(key.clone()).or_insert_with(|| text.to_string());
    key
}

pub struct CanonicalForm {
    pub sections: Vec<(String, String)>,
    texts: HashMap<String, String>,
}

fn erase_stamps(text: &str) -> String {
    const MARK: &str = "timestamp: ";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(MARK) {
        out.push_str(&rest[..at + MARK.len()]);
        let after = &rest[at + MARK.len()..];
        out.push('_');
        rest = after.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    out.push_str(rest);
    out
}

fn rank_exile_piles(text: &str, ranks: &BTreeMap<u64, usize>) -> String {
    const MARK: &str = "exile_pile: Some(";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(MARK) {
        out.push_str(&rest[..at + MARK.len()]);
        let after = &rest[at + MARK.len()..];
        let digits = after.chars().take_while(char::is_ascii_digit).count();
        let rank = after[..digits]
            .parse::<u64>()
            .ok()
            .and_then(|n| ranks.get(&n));
        out.push_str(&rank.map_or("?".to_string(), usize::to_string));
        rest = &after[digits..];
    }
    out.push_str(rest);
    out
}

fn erase_ids(text: &str, labels: &HashMap<GroupId, String>) -> String {
    const MARK: &str = "GroupId(";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(MARK) {
        out.push_str(&rest[..at]);
        let after = &rest[at + MARK.len()..];
        let digits = after.chars().take_while(char::is_ascii_digit).count();
        let label = after[..digits]
            .parse::<u64>()
            .ok()
            .and_then(|id| labels.get(&GroupId(id)))
            .map_or("gone", String::as_str);
        out.push('#');
        out.push_str(label);
        rest = &after[digits..];
        if let Some(stripped) = rest.strip_prefix(')') {
            rest = stripped;
        }
    }
    out.push_str(rest);
    out
}

fn placed(game: &Game) -> (Vec<Placed<'_>>, BTreeSet<String>) {
    let mut out = Vec::new();
    let mut ordered = BTreeSet::new();
    fn extend<'a>(
        out: &mut Vec<Placed<'a>>,
        name: String,
        groups: impl Iterator<Item = &'a Group>,
    ) {
        for group in groups {
            out.push(Placed {
                zone: name.clone(),
                group,
            });
        }
    }
    extend(
        &mut out,
        "battlefield".into(),
        game.battlefield.groups.iter(),
    );
    extend(&mut out, "exile".into(), game.exile.groups.iter());
    extend(&mut out, "command".into(), game.command.groups.iter());
    extend(&mut out, "outside".into(), game.outside_game.groups.iter());
    for (seat, player) in game.players.iter().enumerate() {
        extend(&mut out, format!("hand{seat}"), player.hand.groups.iter());
    }
    ordered.insert("stack".to_string());
    extend(&mut out, "stack".into(), game.stack.iter_top_to_bottom());
    for (seat, player) in game.players.iter().enumerate() {
        ordered.insert(format!("library{seat}"));
        ordered.insert(format!("graveyard{seat}"));
        extend(
            &mut out,
            format!("library{seat}"),
            player.library.iter_top_to_bottom(),
        );
        extend(
            &mut out,
            format!("graveyard{seat}"),
            player.graveyard.iter_top_to_bottom(),
        );
    }
    (out, ordered)
}

fn render_counts(counts: &BTreeMap<String, Qty>) -> String {
    counts
        .iter()
        .map(|(key, qty)| format!("{qty:?} x {key}"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn canonical_form(game: &Game) -> CanonicalForm {
    let mut texts = HashMap::new();
    let (objects, ordered) = placed(game);
    let mut labels: HashMap<GroupId, String> = HashMap::new();
    let mut references: HashMap<GroupId, String> = HashMap::new();
    let referable: HashSet<GroupId> = objects
        .iter()
        .filter(|o| o.zone == "battlefield" || o.zone == "stack")
        .map(|o| o.group.id)
        .collect();
    let states: Vec<String> = objects
        .iter()
        .map(|object| {
            let mut state = crate::ability_piles::as_one_of_equal_abilities(&object.group.state);
            state.applied_effects.clear();
            if let crate::object::ObjectKind::Ability(ability) = &mut state.kind {
                ability.ability_index = ability.ability_index.filter(|_| ability.ability.is_none());
                if let Some(snapshot) = &mut ability.source_snapshot {
                    snapshot.types = None;
                }
                let context = ability.trigger_context.as_mut();
                let objects = context
                    .into_iter()
                    .flat_map(|c| [&mut c.triggering_object, &mut c.damaged_object]);
                for types in objects.flatten().filter_map(|s| s.types.as_mut()) {
                    types.attachments.clear();
                    types.triggers.clear();
                }
            }
            let triggered: u32 = std::mem::take(&mut state.triggers_this_turn)
                .into_values()
                .sum();
            state.triggers_this_turn.insert(0, triggered);
            format!("{state:?}")
        })
        .collect();
    let mut signatures = vec![String::new(); objects.len()];
    let exile_piles: BTreeMap<u64, usize> = objects
        .iter()
        .filter_map(|object| object.group.state.exile_pile)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .enumerate()
        .map(|(rank, id)| (id, rank))
        .collect();
    for _ in 0..3 {
        let mut next = HashMap::new();
        for (index, object) in objects.iter().enumerate() {
            let state = erase_ids(&rank_exile_piles(&states[index], &exile_piles), &references);
            signatures[index] = digest(&format!("{}|{state}", object.zone), &mut texts);
            next.insert(object.group.id, signatures[index].clone());
        }
        references = next
            .iter()
            .filter(|(id, _)| referable.contains(id))
            .map(|(id, label)| (*id, label.clone()))
            .collect();
        labels = next;
    }
    let mut form = Vec::new();

    let mut zones: BTreeMap<String, Vec<(String, Qty)>> = ordered
        .iter()
        .map(|zone| (zone.clone(), Vec::new()))
        .collect();
    for zone in ["battlefield", "exile", "command", "outside"] {
        zones.insert(zone.to_string(), Vec::new());
    }
    for seat in 0..game.players.len() {
        zones.insert(format!("hand{seat}"), Vec::new());
    }
    for (object, signature) in objects.iter().zip(&signatures) {
        let runs = zones.entry(object.zone.clone()).or_default();
        if ordered.contains(&object.zone) {
            match runs.last_mut() {
                Some((last, qty)) if last == signature => *qty += &object.group.qty,
                _ => runs.push((signature.clone(), object.group.qty.clone())),
            }
        } else if let Some((_, qty)) = runs.iter_mut().find(|(sig, _)| sig == signature) {
            *qty += &object.group.qty;
        } else {
            runs.push((signature.clone(), object.group.qty.clone()));
        }
    }
    for (zone, mut runs) in zones {
        if !ordered.contains(&zone) {
            runs.sort_by(|a, b| a.0.cmp(&b.0));
        }
        let text = runs
            .iter()
            .map(|(signature, qty)| format!("{qty:?} x {signature}"))
            .collect::<Vec<_>>()
            .join("\n");
        form.push((zone, text));
    }

    let mut namesakes: HashMap<&str, GroupId> = HashMap::new();
    for (id, label) in &references {
        let first = namesakes.entry(label).or_insert(*id);
        *first = (*first).min(*id);
    }
    let mut computed: BTreeMap<String, Qty> = BTreeMap::new();
    for (object, signature) in objects.iter().zip(&signatures) {
        if object.zone != "battlefield" {
            continue;
        }
        let mut characteristics = (*game.compute_characteristics(object.group)).clone();
        characteristics.trace.clear();
        characteristics.abilities = one_of_each_ability(&characteristics.abilities, |granter| {
            let label = references.get(&granter);
            label
                .and_then(|label| namesakes.get(label.as_str()))
                .copied()
                .unwrap_or(granter)
        });
        let mut abilities: Vec<String> = std::mem::take(&mut characteristics.abilities)
            .iter()
            .map(|ability| erase_ids(&format!("{ability:?}"), &references))
            .collect();
        abilities.sort_unstable();
        let traits = erase_stamps(&erase_ids(
            &format!("{characteristics:?} {abilities:?}"),
            &references,
        ));
        *computed
            .entry(format!("{signature} {}", digest(&traits, &mut texts)))
            .or_insert(Qty::ZERO) += &object.group.qty;
    }
    form.push(("characteristics".into(), render_counts(&computed)));

    let mut triggers: BTreeMap<String, Qty> = BTreeMap::new();
    for trigger in game
        .pending_triggers
        .iter()
        .chain(&game.pending_trigger)
        .chain(&game.pending_modal_trigger)
    {
        let source = labels
            .get(&trigger.source_group_id)
            .map_or("gone", String::as_str);
        let key = format!(
            "{source} controller {} ability {}",
            trigger.controller,
            erase_ids(&format!("{:?}", trigger.ability), &labels)
        );
        *triggers.entry(key).or_insert(Qty::ZERO) += &trigger.qty;
    }
    form.push(("triggers waiting".into(), render_counts(&triggers)));

    let players = game
        .players
        .iter()
        .map(|p| {
            format!(
                "seat {} life {:?} pool {:?} lost {} spells {} drawn {} counters {:?} speed {:?}",
                p.seat,
                p.life,
                p.mana_pool,
                p.lost,
                p.spells_cast_this_turn,
                p.cards_drawn_this_turn,
                p.counters,
                p.speed
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    form.push(("players".into(), players));

    form.push((
        "turn".into(),
        format!(
            "turn {} {:?} {:?} active {} priority {:?} passes {} lands {} stage {:?} monarch {:?} initiative {:?}",
            game.turn_number,
            game.phase,
            game.step,
            game.active_player,
            game.priority_player,
            game.consecutive_passes,
            game.lands_played_this_turn,
            game.stage,
            game.monarch,
            game.initiative
        ),
    ));

    form.push(("request".into(), request_form(game, &labels)));
    CanonicalForm {
        sections: form,
        texts,
    }
}

fn one_of_each_ability(
    abilities: &[ComputedAbility],
    namesake: impl Fn(GroupId) -> GroupId,
) -> Vec<ComputedAbility> {
    let mut merged: Vec<ComputedAbility> = Vec::new();
    for ability in abilities {
        let ability = ComputedAbility {
            stamp: 0,
            granter: ability.granter.map(&namesake),
            ..ability.clone()
        };
        let same = merged.iter_mut().find(|other| {
            ComputedAbility {
                copies: ability.copies,
                ..(*other).clone()
            } == ability
        });
        match same {
            Some(_) if matches!(ability.ability, mtg_ir::Ability::Activated { .. }) => {}
            Some(other) => other.copies += ability.copies,
            None => merged.push(ability),
        }
    }
    merged
}

fn request_form(game: &Game, labels: &HashMap<GroupId, String>) -> String {
    let Some(request) = &game.pending_request else {
        return "none".into();
    };
    let name = format!("{request:?}");
    let name = name.split([' ', '{', '(']).next().unwrap_or_default();
    let label = |id: &GroupId| labels.get(id).map_or("gone", String::as_str).to_string();
    let seat = request.seat();
    let DecisionRequest::Priority { actions, .. } = request else {
        return format!("{name} seat {seat:?}");
    };
    let actions: BTreeSet<String> = actions
        .iter()
        .map(|action| match action {
            PriorityAction::PlayLand { group_id } => format!("land {}", label(group_id)),
            PriorityAction::CastSpell { group_id } => format!("cast {}", label(group_id)),
            PriorityAction::TakeCompanion { group_id } => format!("companion {}", label(group_id)),
            PriorityAction::Special { group_id, action } => {
                format!("special {} {action:?}", label(group_id))
            }
            PriorityAction::ActivateAbility {
                group_id,
                ability_index,
                is_mana_ability,
                ..
            } => {
                let ability = game
                    .battlefield
                    .find(*group_id)
                    .and_then(|group| {
                        let traits = game.compute_characteristics(group);
                        traits.abilities.get(*ability_index).cloned()
                    })
                    .map_or(ability_index.to_string(), |computed| {
                        erase_ids(&format!("{:?}", computed.ability), labels)
                    });
                format!(
                    "activate {} {ability} mana {is_mana_ability}",
                    label(group_id)
                )
            }
        })
        .collect();
    format!(
        "{name} seat {seat:?}\n{}",
        actions.into_iter().collect::<Vec<_>>().join("\n")
    )
}
