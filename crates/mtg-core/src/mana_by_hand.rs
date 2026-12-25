use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{Game, PaidAction, PendingCast};
use crate::mana_payment::{PHYREXIAN_LIFE, Pip, fixed_mana_units, pips_of};
use crate::mana_pool::ManaPool;
use crate::object::{Group, GroupId, ObjectState};
use crate::qty::Qty;
use mtg_ir::ability::{Ability, ActivationRestriction};
use mtg_ir::cost::Cost;
use mtg_ir::mana::{ManaColor, ManaCost};
use mtg_ir::mana_production::{ChoiceMode, ManaProduction};
use mtg_ir::obj_ref::{CounterKind, Value};

const MOST_COMBINATIONS_TRIED: usize = 600;

const MOST_USES_OF_A_FREE_UNTAPPED_ABILITY: usize = 4;

const MOST_USES_OF_A_TAKING_UNTAPPED_ABILITY: usize = 16;

#[derive(Clone, Debug)]
struct Made {
    kinds: Vec<ManaColor>,
    pays_cost: bool,
    pays_ability: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Want {
    Permanent(Vec<GroupId>),
    Cards(usize),
    Counters(CounterKind, Qty),
}

struct Stock {
    permanents: Vec<(GroupId, usize)>,
    cards: usize,
    counters: Vec<(CounterKind, Qty)>,
}

impl Stock {
    fn covers<'a>(&self, wants: impl Iterator<Item = &'a Want>) -> bool {
        fn place(
            index: usize,
            wanted: &[&Vec<GroupId>],
            taken: &mut [(GroupId, usize, Vec<usize>)],
            seen: &mut [bool],
        ) -> bool {
            for pile in 0..taken.len() {
                if seen[pile] || !wanted[index].contains(&taken[pile].0) {
                    continue;
                }
                seen[pile] = true;
                if taken[pile].2.len() < taken[pile].1 {
                    taken[pile].2.push(index);
                    return true;
                }
                for place_in_pile in 0..taken[pile].2.len() {
                    let other = taken[pile].2[place_in_pile];
                    if place(other, wanted, taken, seen) {
                        taken[pile].2[place_in_pile] = index;
                        return true;
                    }
                }
            }
            false
        }
        let mut wanted = Vec::new();
        let mut cards = 0;
        let mut counters = self.counters.clone();
        for want in wants {
            match want {
                Want::Permanent(piles) => wanted.push(piles),
                Want::Cards(count) => cards += count,
                Want::Counters(kind, count) => {
                    let Some((_, left)) = counters.iter_mut().find(|(k, _)| k == kind) else {
                        return false;
                    };
                    if *left < *count {
                        return false;
                    }
                    *left -= count;
                }
            }
        }
        if cards > self.cards {
            return false;
        }
        let mut taken: Vec<(GroupId, usize, Vec<usize>)> = self
            .permanents
            .iter()
            .map(|(id, qty)| (*id, *qty, Vec::new()))
            .collect();
        (0..wanted.len()).all(|index| {
            let mut seen = vec![false; taken.len()];
            place(index, &wanted, &mut taken, &mut seen)
        })
    }
}

#[derive(Clone, Debug)]
struct Way {
    input: Vec<Pip>,
    life: i64,
    wants: Vec<Want>,
    sacrificed: bool,
    made: Vec<Made>,
    abilities: Vec<(ManaColor, usize)>,
}

impl Way {
    fn is_free(&self) -> bool {
        self.input.is_empty() && self.life == 0 && self.wants.is_empty()
    }
}

#[derive(Clone, Debug)]
struct Source {
    group: GroupId,
    uses: usize,
    snow: bool,
    ways: Vec<Way>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Stage(usize);

impl Stage {
    const BEFORE_ANY_CHOSEN_ABILITY: Stage = Stage(0);
}

#[derive(Clone, Copy, Debug)]
enum DueFor {
    Cost,
    AbilityAt(Stage),
}

#[derive(Clone, Copy, Debug)]
struct Due {
    pip: Pip,
    due_for: DueFor,
}

#[derive(Clone, Debug)]
struct Unit {
    made: Made,
    snow: bool,
    made_at: Stage,
    from: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ManaStep {
    group: GroupId,
    ability_index: usize,
    colors: Vec<(ManaColor, Qty)>,
}

struct Search<'a> {
    sources: &'a [Source],
    stock: &'a Stock,
    pool: Vec<Unit>,
    cost: Vec<Pip>,
    life: i64,
    used: Vec<(usize, usize)>,
    free: usize,
    left: Vec<usize>,
    tries: usize,
}

impl Search<'_> {
    fn way(&self, (source, way): (usize, usize)) -> &Way {
        &self.sources[source].ways[way]
    }

    fn books(&self, with_cost: bool) -> (Vec<Due>, Vec<Unit>) {
        let mut units = self.pool.clone();
        let mut due = Vec::new();
        for (index, &used) in self.used.iter().enumerate() {
            let stage = Stage((index + 1).saturating_sub(self.free));
            let way = self.way(used);
            due.extend(way.input.iter().map(|&pip| Due {
                pip,
                due_for: DueFor::AbilityAt(stage),
            }));
            units.extend(way.made.iter().map(|made| Unit {
                made: made.clone(),
                snow: self.sources[used.0].snow,
                made_at: stage,
                from: Some(index),
            }));
        }
        if with_cost {
            due.extend(self.cost.iter().map(|&pip| Due {
                pip,
                due_for: DueFor::Cost,
            }));
        }
        (due, units)
    }

    fn run(&mut self, from: (usize, usize), converting: bool) -> bool {
        if self.tries == 0 {
            return false;
        }
        self.tries -= 1;
        let (due, units) = self.books(true);
        if match_due(&due, &units).is_some() {
            return true;
        }
        for source in 0..self.sources.len() {
            for way in 0..self.sources[source].ways.len() {
                let next = self.way((source, way));
                let (input, life) = (!next.input.is_empty(), next.life);
                if self.left[source] == 0 || (!input && (converting || (source, way) < from)) {
                    continue;
                }
                let spent: i64 = self.used.iter().map(|&u| self.way(u).life).sum();
                let used = self.used.iter().map(|&u| self.way(u));
                if spent + life > self.life
                    || (!next.wants.is_empty()
                        && !self
                            .stock
                            .covers(used.chain([next]).flat_map(|way| &way.wants)))
                {
                    continue;
                }
                self.used.push((source, way));
                self.left[source] -= 1;
                let payable = !input || {
                    let (due, units) = self.books(false);
                    match_due(&due, &units).is_some()
                };
                let next = if input { from } else { (source, way) };
                if payable && self.run(next, converting || input) {
                    return true;
                }
                self.left[source] += 1;
                self.used.pop();
            }
        }
        false
    }

    fn first_step(&self) -> Option<ManaStep> {
        let (due, units) = self.books(true);
        let matching = match_due(&due, &units)?;
        let step_of = |index: usize| {
            let used = self.used[index];
            let way = self.way(used);
            let mut colors: Vec<ManaColor> = Vec::new();
            for (unit_index, unit) in units.iter().enumerate() {
                if unit.from != Some(index) {
                    continue;
                }
                let kinds = &unit.made.kinds;
                let paid = matching.iter().position(|&u| u == unit_index);
                colors.push(paid.map_or(kinds[0], |d| due[d].pip.pick(kinds)));
            }
            let ability_index = colors
                .first()
                .and_then(|c| way.abilities.iter().find(|(color, _)| color == c))
                .map_or(0, |(_, ability)| *ability);
            let mut tally: Vec<(ManaColor, Qty)> = Vec::new();
            for color in colors {
                match tally.iter_mut().find(|(c, _)| *c == color) {
                    Some((_, qty)) => *qty += &Qty::ONE,
                    None => tally.push((color, Qty::ONE)),
                }
            }
            ManaStep {
                group: self.sources[used.0].group,
                ability_index,
                colors: tally,
            }
        };
        let mut order: Vec<usize> = (0..self.used.len()).collect();
        order.sort_by_key(|&index| !self.way(self.used[index]).is_free());
        order
            .into_iter()
            .find(|&index| {
                units
                    .iter()
                    .enumerate()
                    .any(|(u, unit)| unit.from == Some(index) && matching.contains(&u))
            })
            .map(step_of)
    }
}

fn match_due(due: &[Due], units: &[Unit]) -> Option<Vec<usize>> {
    fn fits(due: Due, unit: &Unit) -> bool {
        let usable = match due.due_for {
            DueFor::AbilityAt(stage) => unit.made_at < stage && unit.made.pays_ability,
            DueFor::Cost => unit.made.pays_cost,
        };
        usable
            && (unit.snow || !matches!(due.pip, Pip::Snow))
            && unit.made.kinds.iter().any(|k| due.pip.accepts(*k))
    }
    fn place(
        index: usize,
        due: &[Due],
        units: &[Unit],
        owner: &mut [Option<usize>],
        seen: &mut [bool],
    ) -> bool {
        for (u, unit) in units.iter().enumerate() {
            if seen[u] || !fits(due[index], unit) {
                continue;
            }
            seen[u] = true;
            if owner[u].is_none_or(|other| place(other, due, units, owner, seen)) {
                owner[u] = Some(index);
                return true;
            }
        }
        false
    }
    if due.len() > units.len() {
        return None;
    }
    let mut owner = vec![None; units.len()];
    for index in 0..due.len() {
        if !place(index, due, units, &mut owner, &mut vec![false; units.len()]) {
            return None;
        }
    }
    let mut matching = vec![0; due.len()];
    for (unit, index) in owner.iter().enumerate() {
        if let Some(index) = index {
            matching[*index] = unit;
        }
    }
    Some(matching)
}

#[derive(Clone, Copy)]
pub(crate) struct SpellToPay<'a> {
    pub(crate) card: GroupId,
    pub(crate) state: &'a ObjectState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Payment {
    Paid,
    ByHand,
}

impl Game {
    pub(crate) fn payable_by_hand(
        &self,
        seat: usize,
        cost: &ManaCost,
        spell: Option<SpellToPay>,
        without: Option<GroupId>,
    ) -> bool {
        self.search_by_hand(seat, cost, spell, without, |_| ())
            .is_some()
    }

    pub fn next_mana_decision(&self) -> Option<Decision> {
        let Some(step) = self.next_mana_step() else {
            return self.next_convoke_decision();
        };
        Some(Decision::ActivateAbility {
            group_id: step.group,
            ability_index: step.ability_index,
            qty: Qty::ONE,
            color_choices: Some(step.colors),
        })
    }

    fn next_mana_step(&self) -> Option<ManaStep> {
        let Some(DecisionRequest::PayMana { seat, cost, .. }) = &self.pending_request else {
            return None;
        };
        let pending = self.pending_cast.as_ref();
        let state = pending.and_then(|pending| self.pending_cast_spell_state(pending));
        let spell = pending
            .zip(state.as_ref())
            .map(|(pending, state)| SpellToPay {
                card: pending.spell_group_id,
                state,
            });
        self.search_by_hand(*seat, cost, spell, None, |found| found.first_step())
            .flatten()
    }

    fn search_by_hand<T>(
        &self,
        seat: usize,
        cost: &ManaCost,
        spell: Option<SpellToPay>,
        without: Option<GroupId>,
        found: impl Fn(&Search) -> T,
    ) -> Option<T> {
        let cost = self.payable_cost(seat, cost);
        let symbols = cost.phyrexian.len();
        let life = self.players[seat].life.to_i64().unwrap_or(i64::MAX);
        let state = spell.map(|spell| spell.state);
        let sources = self.sources_by_hand(seat, state, without);
        let stock = self.stock_by_hand(seat, &sources, spell.map(|spell| spell.card), without);
        let pool = self.pool_units(seat, state);
        let most: usize = sources
            .iter()
            .map(|s| {
                let best = s.ways.iter().map(|w| w.made.len()).max().unwrap_or(0);
                s.uses.saturating_mul(best)
            })
            .fold(pool.len(), usize::saturating_add);
        let mut choices: Vec<u32> = (0..1u32 << symbols.min(6)).collect();
        choices.sort_by_key(|with_life| with_life.count_ones());
        for with_life in choices {
            let mut rest = ManaCost {
                phyrexian: Vec::new(),
                ..cost.clone()
            };
            for (index, color) in cost.phyrexian.iter().enumerate() {
                if index >= 6 || with_life & (1 << index) == 0 {
                    rest = rest.add(&one_mana(*color));
                }
            }
            let life = life.saturating_sub(i64::from(with_life.count_ones() * PHYREXIAN_LIFE));
            let amount = [
                rest.white,
                rest.blue,
                rest.black,
                rest.red,
                rest.green,
                rest.colorless,
                rest.generic,
                rest.snow,
            ]
            .iter()
            .fold(rest.hybrid.len(), |sum, n| sum.saturating_add(*n as usize));
            if life < 0 || amount > most {
                continue;
            }
            let pips = pips_of(&rest);
            let mut used = Vec::new();
            let mut left: Vec<usize> = Vec::with_capacity(sources.len());
            for (index, source) in sources.iter().enumerate() {
                let uses = source.uses.min(pips.len() + 2 * sources.len());
                if source.ways.len() == 1 && source.ways[0].is_free() {
                    used.extend(std::iter::repeat_n((index, 0), uses));
                    left.push(0);
                } else {
                    left.push(uses);
                }
            }
            let mut search = Search {
                sources: &sources,
                stock: &stock,
                pool: pool.clone(),
                cost: pips,
                life,
                free: used.len(),
                used,
                left,
                tries: MOST_COMBINATIONS_TRIED,
            };
            if search.run((0, 0), false) {
                return Some(found(&search));
            }
        }
        None
    }

    fn pool_units(&self, seat: usize, spell: Option<&ObjectState>) -> Vec<Unit> {
        const KINDS: [ManaColor; 6] = [
            ManaColor::Colorless,
            ManaColor::White,
            ManaColor::Blue,
            ManaColor::Black,
            ManaColor::Red,
            ManaColor::Green,
        ];
        const MOST: usize = 64;
        let amount = |pool: &ManaPool, kind| pool.get(kind).to_usize().unwrap_or(MOST).min(MOST);
        let for_cost = self.spendable_pool(seat, spell);
        let for_ability = self.spendable_pool(seat, None);
        let mut snow = for_cost.snow.to_usize().unwrap_or(MOST);
        let mut units = Vec::new();
        for kind in KINDS {
            let (cost, ability) = (amount(&for_cost, kind), amount(&for_ability, kind));
            for index in 0..cost.max(ability) {
                units.push(Unit {
                    made: Made {
                        kinds: vec![kind],
                        pays_cost: index < cost,
                        pays_ability: index < ability,
                    },
                    snow: snow > 0,
                    made_at: Stage::BEFORE_ANY_CHOSEN_ABILITY,
                    from: None,
                });
                snow = snow.saturating_sub(1);
            }
        }
        units
    }

    fn stock_by_hand(
        &self,
        seat: usize,
        sources: &[Source],
        spell: Option<GroupId>,
        without: Option<GroupId>,
    ) -> Stock {
        let spell_in_hand = spell.is_some_and(|card| {
            self.players[seat].hand.find(card).is_some() && !self.is_being_cast(card)
        });
        let mut stock = Stock {
            permanents: Vec::new(),
            cards: self
                .hand_cards(seat)
                .len()
                .saturating_sub(usize::from(spell_in_hand)),
            counters: Vec::new(),
        };
        let ways = sources.iter().flat_map(|s| &s.ways);
        for want in ways.flat_map(|w| &w.wants) {
            match want {
                Want::Permanent(piles) => {
                    for id in piles {
                        if stock.permanents.iter().any(|(known, _)| known == id) {
                            continue;
                        }
                        let pile = self
                            .battlefield
                            .find(*id)
                            .map_or(0, |g| g.qty.to_usize().unwrap_or(usize::MAX));
                        let left = pile.saturating_sub(usize::from(without == Some(*id)));
                        stock.permanents.push((*id, left));
                    }
                }
                Want::Counters(kind, _) if stock.counters.iter().all(|(k, _)| k != kind) => {
                    stock
                        .counters
                        .push((*kind, self.player_counter_count(seat, *kind)));
                }
                _ => {}
            }
        }
        stock
    }

    fn sources_by_hand(
        &self,
        seat: usize,
        spell: Option<&ObjectState>,
        without: Option<GroupId>,
    ) -> Vec<Source> {
        let mut sources = Vec::new();
        for group in &self.battlefield.groups {
            if self.effective_controller(group) != seat || !self.has_card_def(&group.state.kind) {
                continue;
            }
            let abilities = self.abilities_in_play(group);
            let makes_mana = |ability: &Ability| {
                matches!(
                    ability,
                    Ability::Activated {
                        is_mana_ability: true,
                        ..
                    }
                )
            };
            if !abilities.iter().any(makes_mana) || self.activation_prohibited(group, true) {
                continue;
            }
            let mut uses = group.qty.to_usize().unwrap_or(usize::MAX);
            if without == Some(group.id) {
                uses -= 1;
            }
            let mut ways: Vec<Way> = Vec::new();
            for (index, ability) in abilities.iter().enumerate() {
                let Ability::Activated {
                    costs,
                    effects,
                    restrictions,
                    is_mana_ability: true,
                    keyword,
                } = ability
                else {
                    continue;
                };
                if self
                    .restriction_blocker(seat, group, index, restrictions, *keyword)
                    .is_some()
                {
                    continue;
                }
                let costs = self.activation_costs(group, costs, true, None);
                let Some((input, life, wants)) = self.cost_by_hand(seat, group, &costs) else {
                    continue;
                };
                let Some((_, mana, restriction)) = effects.iter().find_map(|e| e.added_mana())
                else {
                    continue;
                };
                let restriction = restriction
                    .map(|r| r.with_chosen(self.ability_chosen(group.id, &group.state).as_ref()));
                let allows = |spell| {
                    restriction
                        .as_ref()
                        .is_none_or(|r| self.restriction_allows(seat, r, spell))
                };
                let (pays_cost, pays_ability) = (allows(spell), allows(None));
                if !pays_cost && !pays_ability {
                    continue;
                }
                let new: Vec<Way> = self
                    .mana_by_hand(seat, group, mana)
                    .into_iter()
                    .filter(|units| !units.is_empty())
                    .map(|units| {
                        let mut colors: Vec<(ManaColor, usize)> = Vec::new();
                        for kind in units.iter().flatten() {
                            if !colors.iter().any(|(c, _)| c == kind) {
                                colors.push((*kind, index));
                            }
                        }
                        Way {
                            input: pips_of(&input),
                            life,
                            wants: wants.clone(),
                            sacrificed: costs.contains(&Cost::SacrificeSelf),
                            made: units
                                .into_iter()
                                .map(|kinds| Made {
                                    kinds,
                                    pays_cost,
                                    pays_ability,
                                })
                                .collect(),
                            abilities: colors,
                        }
                    })
                    .collect();
                let once_each = restrictions.iter().any(|r| {
                    matches!(
                        r,
                        ActivationRestriction::OncePerTurn | ActivationRestriction::OnlyOnce
                    )
                });
                let uses_up = costs
                    .iter()
                    .any(|c| matches!(c, Cost::Tap | Cost::SacrificeSelf));
                if uses_up {
                    for way in new {
                        merge_way(&mut ways, way);
                    }
                } else if !new.is_empty() && uses > 0 {
                    sources.push(Source {
                        group: group.id,
                        uses: if once_each {
                            uses
                        } else if wants.is_empty() {
                            MOST_USES_OF_A_FREE_UNTAPPED_ABILITY
                        } else {
                            MOST_USES_OF_A_TAKING_UNTAPPED_ABILITY
                        },
                        snow: self.is_snow_permanent(group),
                        ways: new,
                    });
                }
            }
            if !ways.is_empty() && uses > 0 {
                ways.sort_by_key(|w| (w.wants.len(), w.life, w.input.len()));
                sources.push(Source {
                    group: group.id,
                    uses,
                    snow: self.is_snow_permanent(group),
                    ways,
                });
            }
        }
        let wanted: Vec<GroupId> = sources
            .iter()
            .flat_map(|s| &s.ways)
            .flat_map(|w| &w.wants)
            .filter_map(|want| match want {
                Want::Permanent(piles) => Some(piles),
                _ => None,
            })
            .flatten()
            .copied()
            .collect();
        for source in &mut sources {
            if wanted.contains(&source.group) {
                for way in source.ways.iter_mut().filter(|w| w.sacrificed) {
                    way.wants.push(Want::Permanent(vec![source.group]));
                }
            }
        }
        sources
    }

    fn cost_by_hand(
        &self,
        seat: usize,
        group: &Group,
        costs: &[Cost],
    ) -> Option<(ManaCost, i64, Vec<Want>)> {
        let mut input = ManaCost::default();
        let mut life = 0i64;
        let mut wants = Vec::new();
        for cost in costs {
            match cost {
                Cost::Tap if self.can_pay_tap_cost(group) => {}
                Cost::SacrificeSelf => {}
                Cost::Mana(mana) if mana.x == 0 && mana.phyrexian.is_empty() => {
                    input = input.add(mana);
                }
                Cost::PayLife(Value::Fixed(amount)) if self.can_pay_life(seat, amount) => {
                    life = life.saturating_add(amount.to_i64()?);
                }
                Cost::Sacrifice { filter, count }
                    if self.can_pay_sacrifice(seat, group.id, filter, count) =>
                {
                    let piles: Vec<GroupId> = self
                        .sacrifice_options(seat, group.id, filter)
                        .into_iter()
                        .map(|(id, _)| id)
                        .collect();
                    let each = match count {
                        Value::Fixed(count) => count.to_usize()?,
                        _ => 1,
                    };
                    wants.extend(std::iter::repeat_n(Want::Permanent(piles), each));
                }
                Cost::DiscardCard(count) if self.can_pay_discard(seat, count) => {
                    wants.push(Want::Cards(Self::discard_cost_count(count)));
                }
                Cost::PayPlayerCounters {
                    kind,
                    count: Value::Fixed(count),
                } if self.player_counter_count(seat, *kind) >= *count => {
                    wants.push(Want::Counters(*kind, count.clone()));
                }
                _ => return None,
            }
        }
        Some((input, life, wants))
    }

    fn mana_by_hand(
        &self,
        seat: usize,
        group: &Group,
        mana: &ManaProduction,
    ) -> Vec<Vec<Vec<ManaColor>>> {
        let amount_of = |amount| {
            let context = self.ability_context(group.id, &group.state);
            self.eval_context_value(amount, &context)
                .to_usize()
                .unwrap_or(0)
                .min(64)
        };
        let (amount, options, mode) = match mana {
            ManaProduction::Fixed(cost) => return vec![fixed_mana_units(cost)],
            ManaProduction::ChosenColor { amount } => {
                match self.ability_chosen(group.id, &group.state) {
                    Some(mtg_ir::ChosenValue::Color { color }) => (
                        amount_of(amount),
                        color.to_mana_color().into_iter().collect(),
                        ChoiceMode::Same,
                    ),
                    _ => return Vec::new(),
                }
            }
            ManaProduction::CouldProduce { filter, any_type } => (
                1,
                self.mana_types_could_produce(seat, group.id, filter, *any_type),
                ChoiceMode::Same,
            ),
            ManaProduction::Circled => (1, self.circled_colors(group.id), ChoiceMode::Same),
            ManaProduction::Flexible {
                amount,
                options,
                mode,
            } => (amount_of(amount), options.iter().copied().collect(), *mode),
            ManaProduction::CommanderColorIdentity { amount, mode } => {
                (amount_of(amount), self.commander_mana_options(seat), *mode)
            }
        };
        if options.is_empty() || amount == 0 {
            Vec::new()
        } else if mode == ChoiceMode::Same && amount > 1 {
            options
                .into_iter()
                .map(|color| vec![vec![color]; amount])
                .collect()
        } else {
            vec![vec![options; amount]]
        }
    }

    pub(crate) fn pay_for_action(
        &mut self,
        seat: usize,
        cost: &ManaCost,
        action: Decision,
    ) -> Result<Payment, DecisionError> {
        if std::mem::take(&mut self.cost_prepaid) {
            return Ok(Payment::Paid);
        }
        if self.can_auto_pay(seat, cost, None) {
            self.auto_pay_mana(seat, cost, &[])?;
            return Ok(Payment::Paid);
        }
        if !self.can_afford(seat, cost) {
            return Err(DecisionError::InvalidDecision(
                "The cost cannot be paid".to_string(),
            ));
        }
        self.keep_cast_checkpoint();
        if let Some(checkpoint) = self.cast_checkpoint.as_mut() {
            checkpoint.declaring_attackers.clear();
        }
        self.pending_cast = Some(PendingCast {
            action: Some(Box::new(PaidAction {
                decision: action.clone(),
                request: self.pending_request.clone(),
            })),
            cost: cost.clone(),
            targets_chosen: true,
            ..PendingCast::new(seat, GroupId(0))
        });
        self.decision_log.push(action);
        let outcome = self.continue_payment()?;
        self.store_decision_outcome(outcome);
        Ok(Payment::ByHand)
    }

    pub(crate) fn finish_paid_action(
        &mut self,
        paid: PaidAction,
    ) -> Result<crate::game::DecisionOutcome, DecisionError> {
        self.paid_x = self.pending_cast.take().and_then(|cast| cast.x_value);
        self.pending_request.clone_from(&paid.request);
        self.cost_prepaid = true;
        let logged = self.decision_log.len();
        let result = self.apply_decision(paid.decision);
        self.cost_prepaid = false;
        self.decision_log.truncate(logged);
        match result {
            Err(_) => {
                self.restore_cast_checkpoint()?;
                Ok(crate::game::DecisionOutcome::Handled)
            }
            Ok(crate::game::DecisionOutcome::ClearAnsweredIfUnchanged) => {
                if self.pending_request == paid.request {
                    Ok(crate::game::DecisionOutcome::Clear)
                } else {
                    Ok(crate::game::DecisionOutcome::Handled)
                }
            }
            Ok(other) => Ok(other),
        }
    }
}

fn merge_way(ways: &mut Vec<Way>, new: Way) {
    let single = |way: &Way| way.is_free() && way.made.len() == 1;
    if single(&new)
        && let Some(old) = ways.iter_mut().find(|old| {
            single(old)
                && old.made[0].pays_cost == new.made[0].pays_cost
                && old.made[0].pays_ability == new.made[0].pays_ability
        })
    {
        for (color, ability) in new.abilities {
            if !old.abilities.iter().any(|(c, _)| *c == color) {
                old.abilities.push((color, ability));
                old.made[0].kinds.push(color);
            }
        }
        return;
    }
    ways.push(new);
}

fn one_mana(color: ManaColor) -> ManaCost {
    let mut cost = ManaCost::default();
    match color {
        ManaColor::White => cost.white = 1,
        ManaColor::Blue => cost.blue = 1,
        ManaColor::Black => cost.black = 1,
        ManaColor::Red => cost.red = 1,
        ManaColor::Green => cost.green = 1,
        ManaColor::Colorless => cost.colorless = 1,
    }
    cost
}
