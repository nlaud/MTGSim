use crate::combat::{AttackDeclaration, BlockerDamage, BlockerShare, CopyDamage, DamageAssignment};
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
    let mut split = match split_game(before) {
        Ok(game) => game,
        Err(reason) => return PileCheck::Skipped(reason),
    };
    let piles = pile_sizes(before);
    let decisions = match translate(decision, &piles) {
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
                Some(DecisionRequest::OrderTriggers { .. }),
                Some(DecisionRequest::OrderTriggers { .. }),
            ) => return Ok(()),
            (Some(DecisionRequest::OrderTriggers { groups, .. }), _) => Decision::OrderTriggers {
                order: (0..groups.len()).collect(),
            },
            (
                Some(DecisionRequest::ChooseHandCards { .. }),
                Some(DecisionRequest::ChooseHandCards { .. }),
            ) => return Ok(()),
            (Some(DecisionRequest::ChooseHandCards { .. }), _) => Decision::ChooseHandCards {
                choices: split.default_hand_cards(false),
            },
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
        described.push(differing.join(", "));
    }
    clip(described.join(
        "
",
    ))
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
            members_of(*id, piles)
                .take(count)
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
    explode_ordered(&mut game.stack)?;
    for player in &mut game.players {
        explode_unordered(&mut player.hand)?;
        explode_ordered(&mut player.library)?;
        explode_ordered(&mut player.graveyard)?;
    }
    Ok(())
}

struct Members<'a> {
    piles: &'a HashMap<GroupId, usize>,
    used: HashMap<GroupId, usize>,
}

impl Members<'_> {
    fn take(&mut self, pile: GroupId, count: usize) -> Result<Vec<GroupId>, &'static str> {
        let size = self.piles.get(&pile).copied().unwrap_or(1);
        let used = self.used.entry(pile).or_default();
        if *used + count > size {
            return Err("a decision names more objects than a pile holds");
        }
        let members = (*used..*used + count)
            .map(|index| member_id(pile, index))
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
) -> Result<Vec<Decision>, &'static str> {
    let mut members = Members {
        piles,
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
            format!(
                "{:?}",
                crate::ability_piles::as_one_of_equal_triggers(&object.group.state)
            )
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

    let mut zones: BTreeMap<String, Vec<(String, Qty)>> = BTreeMap::new();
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

    let mut computed: BTreeMap<String, Qty> = BTreeMap::new();
    for (object, signature) in objects.iter().zip(&signatures) {
        if object.zone != "battlefield" {
            continue;
        }
        let traits = erase_stamps(&erase_ids(
            &format!("{:?}", game.compute_characteristics(object.group)),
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
            "{source} ability {} controller {}",
            trigger.ability_index, trigger.controller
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
            } => format!(
                "activate {} {ability_index} mana {is_mana_ability}",
                label(group_id)
            ),
        })
        .collect();
    format!(
        "{name} seat {seat:?}\n{}",
        actions.into_iter().collect::<Vec<_>>().join("\n")
    )
}
