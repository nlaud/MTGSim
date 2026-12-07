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
    /// Tap this source only when nothing else can pay, for example because a spell targets it.
    pub keep_untapped: bool,
}

/// One activation of one object of a source group, with the mana it adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tap {
    pub group: GroupId,
    pub mana: Vec<ManaColor>,
}

/// How to pay a cost: mana spent from the pool, and sources to activate first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaymentPlan {
    /// Mana of each kind taken from the pool, in the order of `ALL_KINDS`.
    pub from_pool: [u32; 6],
    pub taps: Vec<Tap>,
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
}

/// Finds a way to pay `cost`, or `None` when the pool and the sources together cannot.
pub fn plan_payment(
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
            });
        }
    }

    // Activations, most specific sources first.
    let mut ordered: Vec<&ManaSource> = sources.iter().collect();
    ordered.sort_by_key(|s| (s.keep_untapped, color_count(&s.mana)));
    let mut activations: Vec<(GroupId, Vec<Vec<ManaColor>>)> = Vec::new();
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
                });
            }
            activations.push((source.group, mana.clone()));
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
            let (group, mana) = &activations[index];
            let mana = slots
                .into_iter()
                .zip(mana)
                .map(|(picked, kinds)| picked.unwrap_or(kinds[0]))
                .collect();
            plan.taps.push(Tap {
                group: *group,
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
            }
        }
    }
    unpaid
}

/// One mana symbol of a cost.
#[derive(Clone, Copy, Debug)]
enum Pip {
    Exact(ManaColor),
    Hybrid(ManaColor, ManaColor),
    Generic,
}

impl Pip {
    fn accepts(self, kind: ManaColor) -> bool {
        match self {
            Pip::Exact(c) => c == kind,
            Pip::Hybrid(a, b) => a == kind || b == kind,
            Pip::Generic => true,
        }
    }

    /// The kind that a unit with these kinds pays this pip with.
    fn pick(self, kinds: &[ManaColor]) -> ManaColor {
        kinds
            .iter()
            .copied()
            .find(|k| self.accepts(*k))
            .unwrap_or(kinds[0])
    }
}

/// The pips of a cost, most constrained first. X is paid as zero.
fn pips_of(cost: &ManaCost) -> Vec<Pip> {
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
        if visited[unit_index] || !unit.kinds.iter().any(|k| pips[pip].accepts(*k)) {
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

/// The units that one activation of a source adds, as the kinds each unit can be.
fn activation_units(mana: &SourceMana) -> Vec<Vec<ManaColor>> {
    match mana {
        SourceMana::Fixed(cost) => {
            let mut units = Vec::new();
            for kind in ALL_KINDS {
                let n = symbol_count(cost, kind)
                    + if kind == ManaColor::Colorless {
                        cost.generic
                    } else {
                        0
                    };
                for _ in 0..n {
                    units.push(vec![kind]);
                }
            }
            units
        }
        SourceMana::Choice { amount, options } => {
            if options.is_empty() {
                return Vec::new();
            }
            (0..*amount).map(|_| options.clone()).collect()
        }
    }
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

        let spent = if auto {
            self.auto_pay_mana_counted(seat, &cost, &pending.chosen_targets)?
        } else {
            let before = self.players[seat].mana_pool.total();
            if !self.players[seat].mana_pool.pay(&cost) {
                return Err(DecisionError::InvalidDecision(
                    "Insufficient mana in pool".to_string(),
                ));
            }
            (&before - &self.players[seat].mana_pool.total())
                .to_i64()
                .unwrap_or(0)
                .max(0) as u64
        };
        if pending.activation.is_none() {
            self.note_spell_mana_spent(seat, spent);
        }

        self.decision_log.push(Decision::PayMana { auto });
        if let Some(activation) = pending.activation {
            self.put_ability_on_stack(seat, activation, pending.chosen_targets)?;
        } else {
            self.put_spell_on_stack(seat, pending.spell_group_id, pending.chosen_targets)?;
        }
        self.pending_cast = None;
        self.pending_request = None;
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
        for (color, q) in &choices {
            self.players[seat].mana_pool.add(*color, q);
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
            keep_untapped: false,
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
            mana: vec![ManaColor::Green],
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
            keep_untapped: false,
        };
        let plan = plan_payment(&ManaPool::new(), &[dual], &red).expect("payable");
        assert_eq!(plan.taps[0].mana, vec![ManaColor::Red]);
    }
}
