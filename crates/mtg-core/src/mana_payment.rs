//! Plans how to pay a mana cost from a mana pool and untapped mana sources (rules 106, 601.2g-h).
//!
//! Every mana symbol of the cost is a pip that accepts a set of colors.
//! Every mana in the pool, and every mana that an untapped source can add, is a unit.
//! A payment is a matching that gives each pip its own unit, found with augmenting paths.
//! The search tries units in order of preference: mana already in the pool, then sources that
//! make the fewest colors, then sources that the caller wants to keep untapped.
//! Counted groups add at most as many units as the cost has pips, so a pile of a million lands
//! costs no more than a pile of ten.

use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::*;
use crate::mana_pool::ManaPool;
use crate::object::GroupId;
use crate::qty::Qty;
use mtg_ir::mana::{ManaColor, ManaCost};
use mtg_ir::mana_production::ManaRestriction;

/// The permanent that a mana ability came from, and how it was used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManaSourceTap {
    pub source: GroupId,
    /// How many permanents of the pile were tapped for mana.
    pub tapped: Qty,
    /// The source is snow, so its mana is snow mana (rule 107.4h).
    pub snow: bool,
}

/// The six kinds of mana, with colorless last.
const ALL_KINDS: [ManaColor; 6] = [
    ManaColor::White,
    ManaColor::Blue,
    ManaColor::Black,
    ManaColor::Red,
    ManaColor::Green,
    ManaColor::Colorless,
];

/// What one activation of a mana source adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceMana {
    /// Fixed symbols, such as {G} or {C}{C}.
    Fixed(ManaCost),
    /// `amount` mana, each of a color the player chooses from `options`.
    Choice {
        amount: u32,
        options: Vec<ManaColor>,
    },
}

/// A group of identical untapped mana sources.
#[derive(Clone, Debug)]
pub struct ManaSource {
    pub group: GroupId,
    pub qty: Qty,
    pub mana: SourceMana,
    /// The colors that this source makes only as mana with a spending limit (rule 106.6).
    pub limits: Vec<(ManaColor, ManaRestriction)>,
    /// Tap this source only when nothing else can pay, for example because a spell targets it.
    pub keep_untapped: bool,
    /// The source is a snow permanent, so its mana is snow mana (rule 107.4h).
    pub snow: bool,
}

/// One activation of one object of a source group, with the mana it adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tap {
    pub group: GroupId,
    /// Each mana with the spending limit that it may have.
    pub mana: Vec<(ManaColor, Option<ManaRestriction>)>,
}

/// How to pay a cost: mana spent from the pool, and sources to activate first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaymentPlan {
    /// Mana of each kind taken from the pool, in the order of `ALL_KINDS`.
    pub from_pool: [u32; 6],
    pub taps: Vec<Tap>,
    /// Life paid for Phyrexian symbols that mana does not pay (rule 107.4f).
    pub life: u32,
    /// Snow mana taken from the pool for {S} symbols.
    pub snow_from_pool: u32,
}

impl PaymentPlan {
    /// The mana taken from the pool, as pairs of a kind and an amount.
    pub fn pool_spend(&self) -> impl Iterator<Item = (ManaColor, u32)> + '_ {
        ALL_KINDS
            .iter()
            .zip(self.from_pool)
            .filter(|(_, n)| *n > 0)
            .map(|(c, n)| (*c, n))
    }
}

/// Where a unit of mana comes from.
#[derive(Clone, Copy, Debug)]
enum UnitOrigin {
    Pool,
    /// The object with this index among all activations, and the unit's place in its mana.
    Activation(usize, usize),
}

#[derive(Clone, Debug)]
struct Unit {
    kinds: Vec<ManaColor>,
    origin: UnitOrigin,
    snow: bool,
}

/// Life paid for each Phyrexian symbol that is not paid with mana (rule 107.4f).
pub(crate) const PHYREXIAN_LIFE: u32 = 2;

/// Finds a way to pay `cost`, or `None` when the pool and the sources together cannot.
/// A Phyrexian symbol is paid with mana of its color when the rest of the cost still can be
/// paid, and with 2 life when it cannot (rule 107.4f).
pub fn plan_payment(
    pool: &ManaPool,
    sources: &[ManaSource],
    cost: &ManaCost,
) -> Option<PaymentPlan> {
    // Snow mana already in the pool pays {S} symbols first (rule 107.4h).
    if cost.snow > 0 && pool.snow.is_positive() {
        let used = pool
            .snow
            .to_usize()
            .unwrap_or(usize::MAX)
            .min(cost.snow as usize) as u32;
        let mut rest_pool = pool.clone();
        let mut taken = [0u32; 6];
        let mut left = used;
        for (slot, kind) in ALL_KINDS.iter().enumerate() {
            let have = pool_amount(&rest_pool, *kind).min(left as usize) as u32;
            taken[slot] = have;
            rest_pool.add_neg(*kind, have);
            left -= have;
        }
        rest_pool.snow = Qty::ZERO;
        let rest_cost = ManaCost {
            snow: cost.snow - used,
            ..cost.clone()
        };
        let mut plan = plan_payment(&rest_pool, sources, &rest_cost)?;
        for (slot, n) in taken.iter().enumerate() {
            plan.from_pool[slot] += n;
        }
        plan.snow_from_pool = used;
        return Some(plan);
    }
    if cost.phyrexian.is_empty() {
        return plan_payment_plain(pool, sources, cost);
    }
    let mut base = ManaCost {
        phyrexian: Vec::new(),
        ..cost.clone()
    };
    let mut life = 0;
    for color in &cost.phyrexian {
        let mut with_mana = base.clone();
        match color {
            ManaColor::White => with_mana.white += 1,
            ManaColor::Blue => with_mana.blue += 1,
            ManaColor::Black => with_mana.black += 1,
            ManaColor::Red => with_mana.red += 1,
            ManaColor::Green => with_mana.green += 1,
            ManaColor::Colorless => with_mana.colorless += 1,
        }
        if plan_payment_plain(pool, sources, &with_mana).is_some() {
            base = with_mana;
        } else {
            life += PHYREXIAN_LIFE;
        }
    }
    let mut plan = plan_payment_plain(pool, sources, &base)?;
    plan.life = life;
    Some(plan)
}

fn plan_payment_plain(
    pool: &ManaPool,
    sources: &[ManaSource],
    cost: &ManaCost,
) -> Option<PaymentPlan> {
    let pips = pips_of(cost);
    if pips.is_empty() {
        return Some(PaymentPlan::default());
    }
    let cap = pips.len();

    let mut units: Vec<Unit> = Vec::new();
    // Colorless pool mana first, so that generic costs spend it before colored mana.
    for kind in [ManaColor::Colorless].iter().chain(ManaColor::FIVE.iter()) {
        let have = pool_amount(pool, *kind).min(cap);
        for _ in 0..have {
            units.push(Unit {
                kinds: vec![*kind],
                origin: UnitOrigin::Pool,
                snow: false,
            });
        }
    }

    // Activations: mana with a spending limit first, then the most specific sources.
    let mut ordered: Vec<&ManaSource> = sources.iter().collect();
    ordered.sort_by_key(|s| (s.keep_untapped, s.limits.is_empty(), color_count(&s.mana)));
    let mut activations: Vec<(&ManaSource, Vec<Vec<ManaColor>>)> = Vec::new();
    for source in ordered {
        let objects = source.qty.to_usize().unwrap_or(usize::MAX).min(cap);
        let mana = activation_units(&source.mana);
        if mana.is_empty() {
            continue;
        }
        for _ in 0..objects {
            let index = activations.len();
            for (place, kinds) in mana.iter().enumerate() {
                units.push(Unit {
                    kinds: kinds.clone(),
                    origin: UnitOrigin::Activation(index, place),
                    snow: source.snow,
                });
            }
            activations.push((source, mana.clone()));
        }
    }

    let matching = match_pips(&pips, &units)?;

    let mut plan = PaymentPlan::default();
    let mut chosen: Vec<Option<Vec<Option<ManaColor>>>> = vec![None; activations.len()];
    for (pip, unit_index) in pips.iter().zip(&matching) {
        let unit = &units[*unit_index];
        let kind = pip.pick(&unit.kinds);
        match unit.origin {
            UnitOrigin::Pool => {
                let slot = ALL_KINDS.iter().position(|k| *k == kind).unwrap_or(5);
                plan.from_pool[slot] += 1;
            }
            UnitOrigin::Activation(index, place) => {
                let slots =
                    chosen[index].get_or_insert_with(|| vec![None; activations[index].1.len()]);
                slots[place] = Some(kind);
            }
        }
    }
    for (index, slots) in chosen.into_iter().enumerate() {
        if let Some(slots) = slots {
            let (source, mana) = &activations[index];
            let mana = slots
                .into_iter()
                .zip(mana)
                .map(|(picked, kinds)| {
                    let color = picked.unwrap_or(kinds[0]);
                    let limit = source.limits.iter().find(|(c, _)| *c == color);
                    (color, limit.map(|(_, r)| r.clone()))
                })
                .collect();
            plan.taps.push(Tap {
                group: source.group,
                mana,
            });
        }
    }
    Some(plan)
}

/// The part of `cost` that the mana in `pool` cannot pay, as a cost of its own. Colored and
/// hybrid symbols take pool mana first, so leftover mana goes to the generic part.
pub fn unpaid_part(pool: &ManaPool, cost: &ManaCost) -> ManaCost {
    let pips = pips_of(cost);
    let mut units = Vec::new();
    for kind in [ManaColor::Colorless].iter().chain(ManaColor::FIVE.iter()) {
        for _ in 0..pool_amount(pool, *kind).min(pips.len()) {
            units.push(Unit {
                kinds: vec![*kind],
                origin: UnitOrigin::Pool,
                snow: false,
            });
        }
    }
    let mut owner: Vec<Option<usize>> = vec![None; units.len()];
    let mut unpaid = ManaCost::default();
    for (index, pip) in pips.iter().enumerate() {
        let mut visited = vec![false; units.len()];
        if !augment(index, &pips, &units, &mut owner, &mut visited) {
            match *pip {
                Pip::Exact(ManaColor::White) => unpaid.white += 1,
                Pip::Exact(ManaColor::Blue) => unpaid.blue += 1,
                Pip::Exact(ManaColor::Black) => unpaid.black += 1,
                Pip::Exact(ManaColor::Red) => unpaid.red += 1,
                Pip::Exact(ManaColor::Green) => unpaid.green += 1,
                Pip::Exact(ManaColor::Colorless) => unpaid.colorless += 1,
                Pip::Hybrid(a, b) => unpaid.hybrid.push((a, b)),
                Pip::Generic => unpaid.generic += 1,
                Pip::Snow => unpaid.snow += 1,
            }
        }
    }
    unpaid
}

/// One mana symbol of a cost.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Pip {
    Exact(ManaColor),
    Hybrid(ManaColor, ManaColor),
    Generic,
    /// A snow symbol: only mana of a snow source pays it.
    Snow,
}

impl Pip {
    pub(crate) fn accepts(self, kind: ManaColor) -> bool {
        match self {
            Pip::Exact(c) => c == kind,
            Pip::Hybrid(a, b) => a == kind || b == kind,
            Pip::Generic | Pip::Snow => true,
        }
    }

    /// The kind that a unit with these kinds pays this pip with.
    pub(crate) fn pick(self, kinds: &[ManaColor]) -> ManaColor {
        kinds
            .iter()
            .copied()
            .find(|k| self.accepts(*k))
            .unwrap_or(kinds[0])
    }
}

/// The pips of a cost, most constrained first. X is paid as zero.
pub(crate) fn pips_of(cost: &ManaCost) -> Vec<Pip> {
    let mut pips = Vec::new();
    for kind in ALL_KINDS {
        for _ in 0..symbol_count(cost, kind) {
            pips.push(Pip::Exact(kind));
        }
    }
    for (a, b) in &cost.hybrid {
        pips.push(Pip::Hybrid(*a, *b));
    }
    for _ in 0..cost.generic {
        pips.push(Pip::Generic);
    }
    for _ in 0..cost.snow {
        pips.push(Pip::Snow);
    }
    pips
}

/// Kuhn's augmenting path matching from pips to units.
/// Returns the unit index for each pip, or `None` when some pip cannot be paid.
fn match_pips(pips: &[Pip], units: &[Unit]) -> Option<Vec<usize>> {
    let mut owner: Vec<Option<usize>> = vec![None; units.len()];
    for pip in 0..pips.len() {
        let mut visited = vec![false; units.len()];
        if !augment(pip, pips, units, &mut owner, &mut visited) {
            return None;
        }
    }
    let mut matching = vec![0; pips.len()];
    for (unit, pip) in owner.iter().enumerate() {
        if let Some(pip) = pip {
            matching[*pip] = unit;
        }
    }
    Some(matching)
}

fn augment(
    pip: usize,
    pips: &[Pip],
    units: &[Unit],
    owner: &mut [Option<usize>],
    visited: &mut [bool],
) -> bool {
    for (unit_index, unit) in units.iter().enumerate() {
        let snow_ok = !matches!(pips[pip], Pip::Snow) || unit.snow;
        if visited[unit_index] || !snow_ok || !unit.kinds.iter().any(|k| pips[pip].accepts(*k)) {
            continue;
        }
        visited[unit_index] = true;
        let free = match owner[unit_index] {
            None => true,
            Some(other) => augment(other, pips, units, owner, visited),
        };
        if free {
            owner[unit_index] = Some(pip);
            return true;
        }
    }
    false
}

/// The units of mana that fixed symbols such as {G} or {C}{C} add.
pub(crate) fn fixed_mana_units(mana: &ManaCost) -> Vec<Vec<ManaColor>> {
    let mut units = Vec::new();
    for kind in ALL_KINDS {
        let n = symbol_count(mana, kind)
            + if kind == ManaColor::Colorless {
                mana.generic
            } else {
                0
            };
        for _ in 0..n {
            units.push(vec![kind]);
        }
    }
    units
}

/// The units that one activation of a source adds, as the kinds each unit can be.
fn activation_units(mana: &SourceMana) -> Vec<Vec<ManaColor>> {
    match mana {
        SourceMana::Fixed(cost) => fixed_mana_units(cost),
        SourceMana::Choice { amount, options } => {
            if options.is_empty() {
                return Vec::new();
            }
            (0..*amount).map(|_| options.clone()).collect()
        }
    }
}

/// The kinds of mana that one activation of a source can add.
fn kinds_of(mana: &SourceMana) -> Vec<ManaColor> {
    match mana {
        SourceMana::Fixed(cost) => ALL_KINDS
            .into_iter()
            .filter(|kind| {
                symbol_count(cost, *kind) > 0 || (*kind == ManaColor::Colorless && cost.generic > 0)
            })
            .collect(),
        SourceMana::Choice { options, .. } => options.clone(),
    }
}

fn adds_one_mana(mana: &SourceMana) -> bool {
    match mana {
        SourceMana::Fixed(cost) => {
            let colors: u32 = ALL_KINDS.iter().map(|k| symbol_count(cost, *k)).sum();
            colors + cost.generic == 1
        }
        SourceMana::Choice { amount, .. } => *amount == 1,
    }
}

/// What a permanent adds when it is tapped for mana once, from its mana abilities and their
/// limits. Abilities that each add one mana become one choice between all their colors, and else
/// the first ability counts. The second value has the colors that only limited mana has.
pub(crate) fn combine_mana_abilities(
    mut abilities: Vec<(SourceMana, Option<ManaRestriction>)>,
) -> Option<(SourceMana, Vec<(ManaColor, ManaRestriction)>)> {
    // Most sources have one mana ability without a limit.
    if let [(_, None)] = abilities.as_slice() {
        return abilities.pop().map(|(mana, _)| (mana, Vec::new()));
    }
    if !abilities.iter().all(|(mana, _)| adds_one_mana(mana)) {
        abilities.truncate(1);
    }
    let mut options: Vec<ManaColor> = Vec::new();
    let mut limits = Vec::new();
    // Mana without a limit first: a color that it has needs no limited mana.
    abilities.sort_by_key(|(_, restriction)| restriction.is_some());
    for (mana, restriction) in &abilities {
        for color in kinds_of(mana) {
            if !options.contains(&color) {
                options.push(color);
                limits.extend(restriction.clone().map(|r| (color, r)));
            }
        }
    }
    if abilities.len() > 1 {
        return Some((SourceMana::Choice { amount: 1, options }, limits));
    }
    abilities.pop().map(|(mana, _)| (mana, limits))
}

fn color_count(mana: &SourceMana) -> usize {
    match mana {
        SourceMana::Fixed(_) => 1,
        SourceMana::Choice { options, .. } => options.len(),
    }
}

fn symbol_count(cost: &ManaCost, kind: ManaColor) -> u32 {
    match kind {
        ManaColor::White => cost.white,
        ManaColor::Blue => cost.blue,
        ManaColor::Black => cost.black,
        ManaColor::Red => cost.red,
        ManaColor::Green => cost.green,
        ManaColor::Colorless => cost.colorless,
    }
}

fn pool_amount(pool: &ManaPool, kind: ManaColor) -> usize {
    pool.get(kind).to_usize().unwrap_or(usize::MAX)
}

impl Game {
    /// Adds the mana that a mana ability makes. It goes through the effects that change how
    /// much mana is made, and abilities that look for a permanent tapped for mana see it
    /// (rules 106.12a and 106.12b). Those effects only multiply, so their order never matters
    /// and nobody is asked for it.
    pub(crate) fn produce_mana(
        &mut self,
        seat: usize,
        tap: &ManaSourceTap,
        mana: Vec<crate::replacement::ProducedMana>,
        snow: Qty,
    ) {
        if mana.is_empty() {
            return;
        }
        let event = crate::replacement::apply_replacement_chain_in_order(
            self,
            crate::replacement::PendingEvent::ManaProduced {
                seat,
                source: tap.source,
                tapped: tap.tapped.clone(),
                mana,
                snow,
            },
        );
        self.execute_final_event(event);
    }

    /// Whether a permanent is a snow permanent, so that its mana is snow mana (rule 107.4h).
    pub(crate) fn is_snow_permanent(&self, group: &crate::object::Group) -> bool {
        self.with_characteristics(group, |chars| {
            chars
                .supertypes
                .contains(&mtg_ir::card_type::SuperType::Snow)
        })
    }

    pub(crate) fn group_is_snow(&self, id: GroupId) -> bool {
        self.battlefield
            .find(id)
            .is_some_and(|g| self.is_snow_permanent(g))
    }

    pub(crate) fn apply_pay_mana(&mut self, auto: bool) -> Result<(), DecisionError> {
        let (seat, cost) = match &self.pending_request {
            Some(DecisionRequest::PayMana { seat, cost, .. }) => (*seat, cost.clone()),
            _ => {
                return Err(DecisionError::InvalidDecision(
                    "Not paying mana".to_string(),
                ));
            }
        };
        let pending = self
            .pending_cast
            .clone()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;

        let spell = self.pending_cast_spell_state(&pending);
        let spent = if auto {
            self.auto_pay_mana_for(seat, &cost, &pending.chosen_targets, spell.as_ref())?
        } else {
            let before = self.players[seat].mana_pool.total();
            let life = self
                .pay_pool_for(seat, &cost, spell.as_ref())
                .filter(|l| self.players[seat].life >= Qty::from(i64::from(*l)))
                .ok_or_else(|| {
                    DecisionError::InvalidDecision("Insufficient mana in pool".to_string())
                })?;
            let spent = self.pool_spent_since(seat, &before);
            self.pay_life(seat, &Qty::from(i64::from(life)));
            spent
        };

        if let Some(paid) = pending.action {
            self.decision_log.push(Decision::PayMana { auto });
            return self.finish_paid_action(*paid);
        }

        // Life an additional cost of the spell asks for (rule 119.4).
        if pending.activation.is_none() {
            self.note_spell_mana_spent(seat, spent);
            if let Some(state) = &spell
                && let Some(def) = self.get_card_def(&state.kind)
            {
                let mut life = Qty::ZERO;
                for cost in &def.active_face(state).additional_costs {
                    if let mtg_ir::cost::Cost::PayLife(mtg_ir::obj_ref::Value::Fixed(q)) = cost {
                        life += q;
                    }
                }
                self.pay_life(seat, &life);
            }
        }

        self.decision_log.push(Decision::PayMana { auto });
        if let Some(activation) = pending.activation {
            self.put_ability_on_stack(seat, activation, pending.chosen_targets)?;
        } else {
            self.put_spell_on_stack(seat, pending.spell_group_id, pending.chosen_targets)?;
        }
        self.pending_cast = None;
        self.pending_request = None;
        self.reveal_pending_drawn_cards(seat);
        Ok(())
    }

    pub(crate) fn apply_choose_color_choice(
        &mut self,
        choices: Vec<(mtg_ir::mana::ManaColor, crate::qty::Qty)>,
    ) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let DecisionRequest::ChooseColorChoice {
            seat,
            options,
            amount,
            mode,
        } = req
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing colors".to_string(),
            ));
        };
        let seat = *seat;
        let (options, amount, mode) = (options.clone(), amount.clone(), *mode);
        validate_color_choices(&choices, &options, &amount, mode)?;
        let restriction = self.color_choice_restriction.take();
        match self.color_choice_source.take() {
            // The colors of a mana ability: the mana it makes is an event (rule 106.12b).
            Some(tap) => {
                let mana = choices
                    .iter()
                    .map(|(color, qty)| crate::replacement::ProducedMana {
                        color: *color,
                        qty: qty.clone(),
                        restriction: restriction.clone(),
                    })
                    .collect();
                let snow = if tap.snow { amount } else { Qty::ZERO };
                self.produce_mana(seat, &tap, mana, snow);
                self.resolve_mana_triggers();
                if let Some((eff_seat, mut eff_ctx, effs)) = self.pending_mana_effects.take() {
                    for eff in &effs {
                        self.execute_effect(eff, eff_seat, &mut eff_ctx);
                    }
                }
            }
            None => {
                for (color, q) in &choices {
                    self.players[seat]
                        .mana_pool
                        .add_limited(*color, q, restriction.as_ref());
                }
            }
        }
        self.decision_log
            .push(Decision::ChooseColorChoice { choices });
        self.pending_request = self.pending_after_color.take().map(|r| *r);
        if self.pending_request.is_some() {
            // Restored PayUnless / PayWard after choosing mana colors (rule 608.2g).
        } else if self.pending_cast.is_some() {
            self.continue_payment()?;
        } else if let Some(ref res) = self.pending_resolution {
            if res.context.pending_die_roll.is_some() {
                self.resume_die_roll_after_mana();
            } else {
                // The spell that asked goes on with its next effect.
                self.continue_resolution();
                self.release_pins();
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn land(id: u64, qty: u64, color: ManaColor) -> ManaSource {
        let mut mana = ManaCost::default();
        match color {
            ManaColor::White => mana.white = 1,
            ManaColor::Blue => mana.blue = 1,
            ManaColor::Black => mana.black = 1,
            ManaColor::Red => mana.red = 1,
            ManaColor::Green => mana.green = 1,
            ManaColor::Colorless => mana.colorless = 1,
        }
        ManaSource {
            group: GroupId(id),
            qty: Qty::from(qty),
            mana: SourceMana::Fixed(mana),
            limits: Vec::new(),
            keep_untapped: false,
            snow: false,
        }
    }

    #[test]
    fn hybrid_needs_a_matching_color() {
        let hybrid = ManaCost {
            generic: 1,
            hybrid: vec![(ManaColor::Red, ManaColor::Green)],
            ..Default::default()
        };
        let swamps = [land(1, 2, ManaColor::Black)];
        assert_eq!(plan_payment(&ManaPool::new(), &swamps, &hybrid), None);

        let with_forest = [land(1, 2, ManaColor::Black), land(2, 1, ManaColor::Green)];
        let plan = plan_payment(&ManaPool::new(), &with_forest, &hybrid).expect("payable");
        assert_eq!(plan.taps.len(), 2);
        assert!(plan.taps.contains(&Tap {
            group: GroupId(2),
            mana: vec![(ManaColor::Green, None)],
        }));
    }

    #[test]
    fn colored_pips_take_the_land_of_their_color() {
        let black = ManaCost {
            generic: 1,
            black: 1,
            ..Default::default()
        };
        let sources = [land(1, 1, ManaColor::Red), land(2, 1, ManaColor::Black)];
        let plan = plan_payment(&ManaPool::new(), &sources, &black).expect("payable");
        assert_eq!(plan.taps.len(), 2);
    }

    #[test]
    fn augmenting_paths_fix_a_greedy_choice() {
        // {W/U}{U}: a greedy match could spend the only blue on the hybrid pip.
        let tricky = ManaCost {
            blue: 1,
            hybrid: vec![(ManaColor::White, ManaColor::Blue)],
            ..Default::default()
        };
        let mut pool = ManaPool::new();
        pool.add(ManaColor::Blue, &Qty::ONE);
        pool.add(ManaColor::White, &Qty::ONE);
        let plan = plan_payment(&pool, &[], &tricky).expect("payable");
        assert_eq!(plan.from_pool, [1, 1, 0, 0, 0, 0]);
    }

    #[test]
    fn pool_mana_comes_first_and_colorless_pays_generic() {
        let generic = ManaCost {
            generic: 2,
            ..Default::default()
        };
        let mut pool = ManaPool::new();
        pool.add(ManaColor::Colorless, &Qty::ONE);
        pool.add(ManaColor::Red, &Qty::ONE);
        let plan = plan_payment(&pool, &[land(1, 5, ManaColor::Green)], &generic).expect("payable");
        assert!(plan.taps.is_empty());
        assert_eq!(plan.from_pool, [0, 0, 0, 1, 0, 1]);
    }

    #[test]
    fn a_huge_pile_adds_only_as_many_units_as_pips() {
        let three = ManaCost {
            green: 3,
            ..Default::default()
        };
        let pile = ManaSource {
            qty: "1000000000000000000000000".parse::<Qty>().expect("qty"),
            ..land(1, 1, ManaColor::Green)
        };
        let plan = plan_payment(&ManaPool::new(), &[pile], &three).expect("payable");
        assert_eq!(plan.taps.len(), 3);
    }

    #[test]
    fn kept_sources_are_tapped_last() {
        let one = ManaCost {
            generic: 1,
            ..Default::default()
        };
        let mut kept = land(1, 1, ManaColor::Green);
        kept.keep_untapped = true;
        let plan = plan_payment(
            &ManaPool::new(),
            &[kept, land(2, 1, ManaColor::Green)],
            &one,
        )
        .expect("payable");
        assert_eq!(plan.taps[0].group, GroupId(2));
    }

    #[test]
    fn choice_sources_pick_the_needed_color() {
        let red = ManaCost {
            red: 1,
            ..Default::default()
        };
        let dual = ManaSource {
            group: GroupId(1),
            qty: Qty::ONE,
            mana: SourceMana::Choice {
                amount: 1,
                options: vec![ManaColor::Red, ManaColor::Green],
            },
            limits: Vec::new(),
            keep_untapped: false,
            snow: false,
        };
        let plan = plan_payment(&ManaPool::new(), &[dual], &red).expect("payable");
        assert_eq!(plan.taps[0].mana, vec![(ManaColor::Red, None)]);
    }
}
